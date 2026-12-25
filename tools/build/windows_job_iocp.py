"""Bounded private job completion-port reader; notifications are not process identity."""
import ctypes as C, json, threading, time

def need(ok,msg):
    if not ok:raise RuntimeError(msg)

class Reader:
    KEY=0x50495845;STOP_KEY=0x53544F50;STOP=0xffffffff;NEW_PROCESS=6;MAX_EVENTS=16384
    def __init__(self,v,job,log,capture):
        self.v=v;self.job=job;self.log=log;self.capture=capture;self.port=None;self.thread=None;self.ready=threading.Event();self.error=None;self.events=0;self.new_notices=0;self.bound=0;self.unbound=0;self.stop_seen=False;self.associated=False;self.closed=False
        api=v.api;H=v.HANDLE;D=v.DWORD;S=v.SIZE;P=v.VOID;B=v.BOOL
        self.create=api('CreateIoCompletionPort',[H,H,S,D],H);self.get=api('GetQueuedCompletionStatus',[H,C.POINTER(D),C.POINTER(S),C.POINTER(P),D],B);self.post=api('PostQueuedCompletionStatus',[H,D,S,P],B)
        class ASSOC(C.Structure):_fields_=[('CompletionKey',P),('CompletionPort',H)]
        self.ASSOC=ASSOC
        need(job.active()['active']==0 and not job.pids() and not log.exists(),'completion port must be private and associated while job empty')
        try:
            self.port=self.create(C.c_void_p(-1).value,None,0,1);v.win(self.port,'CreateIoCompletionPort private');flags=D();v.win(v.GetHandleFlags(self.port,C.byref(flags)),'private port handle flags');need(not (flags.value&1),'private port handle inheritable')
            info=ASSOC(self.KEY,self.port);v.win(v.SetJob(job.h,7,C.byref(info),C.sizeof(info)),'associate private completion port before creation');self.associated=True
            self.thread=threading.Thread(target=self._run,name='slrusted-job-iocp',daemon=True);self.thread.start();need(self.ready.wait(2),'private IOCP reader not ready');self.healthy()
        except BaseException:
            try:self.stop()
            except BaseException:pass
            raise
    def healthy(self):need(self.error is None and self.ready.is_set() and self.thread is not None and self.thread.is_alive(),'private IOCP reader unavailable: '+str(self.error))
    def _run(self):
        v=self.v
        try:
            with self.log.open('x',encoding='utf-8',newline='\n') as f:
                self.ready.set()
                while True:
                    msg=v.DWORD();key=v.SIZE();value=v.VOID();ok=self.get(self.port,C.byref(msg),C.byref(key),C.byref(value),50)
                    if not ok:
                        err=C.get_last_error()
                        if err==258 and not value.value:continue # WAIT_TIMEOUT, no packet; key/msg indeterminate
                        raise OSError(err,'private GetQueuedCompletionStatus failure')
                    if key.value==self.STOP_KEY and msg.value==self.STOP and not value.value:
                        self.stop_seen=True;f.write(json.dumps({'status':'PRIVATE_STOP_PACKET','time':time.time()})+'\n');f.flush();return
                    need(key.value==self.KEY,'foreign/unexpected completion key on private IOCP')
                    self.events+=1;need(self.events<=self.MAX_EVENTS,'private job event bound exceeded')
                    row={'time':time.time(),'sequence':self.events,'message':int(msg.value),'value':int(value.value or 0),'scope':'notification only; no PID/identity inference'}
                    if msg.value==self.NEW_PROCESS:
                        self.new_notices+=1;pid=int(value.value or 0);need(0<pid<=0xffffffff,'invalid NEW_PROCESS numeric PID')
                        # Capture immediately, prior to logging or other events.
                        result=self.capture(pid);need(result['status'] in ('BOUND_LIVE_HANDLE','ALREADY_BOUND_HANDLE','UNBOUND_NOTICE'),'unknown reader capture result')
                        row['capture']=result
                        if result['status']=='UNBOUND_NOTICE':self.unbound+=1
                        else:self.bound+=1
                    f.write(json.dumps(row,sort_keys=True)+'\n');f.flush()
                    if msg.value==self.NEW_PROCESS:need(not result.get('forbidden',False),'forbidden exact live captured tool: '+str(result.get('name')))
        except BaseException as ex:self.error=type(ex).__name__+': '+str(ex);self.ready.set()
    def stop(self):
        # Caller must first prove natural/forced job drain. Disassociate while
        # the private job handle is still valid, then enqueue our unique local
        # stop packet. Reader drains earlier queued packets before the sentinel.
        v=self.v
        if self.associated:
            info=self.ASSOC(0,None);v.win(v.SetJob(self.job.h,7,C.byref(info),C.sizeof(info)),'disassociate private completion port');self.associated=False
        if self.thread is not None and self.thread.is_alive():
            v.win(self.post(self.port,self.STOP,self.STOP_KEY,None),'private IOCP stop packet');self.thread.join(3)
            need(not self.thread.is_alive(),'private IOCP reader failed bounded join')
        if self.port:v.win(v.Close(self.port),'CloseHandle private completion port');self.port=None
        self.closed=True
        need(self.error is None and (self.thread is None or self.stop_seen),'private IOCP reader failed or stop packet missing: '+str(self.error))
    def receipt(self):return {'events':self.events,'new_notices':self.new_notices,'bound_notices':self.bound,'unbound_notices':self.unbound,'reader_error':self.error,'stop_seen':self.stop_seen,'closed':self.closed,'scope':'best-effort completion notifications; each bound capture separately exact live handle; unbound notices not ownership or full trace proof'}
