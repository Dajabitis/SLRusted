import pathlib
import queue
import socket
import struct
import sys
import tempfile
import unittest
from local_admin import Decoder, ProtocolError, RestartBudget, command_frame, supervise_once, terminal_safe


class Capture:
    def __init__(self): self.lines=[]
    def write(self,text,color=None): self.lines.append((text,color))


class Tests(unittest.TestCase):
    def test_fragmented_and_coalesced(self):
        raw='Привет'.encode()
        stream=bytes([10])+struct.pack('<i',len(raw))+raw+bytes([23,16,20])
        decoder=Decoder()
        result=[]
        for byte in stream: result+=decoder.feed(bytes([byte]))
        self.assertEqual(result,[(10,'Привет'),(23,None),(16,None),(20,None)])
        self.assertEqual(Decoder().feed(stream),result)

    def test_bad_frames(self):
        for raw in [b'\xff',b'\x01'+struct.pack('<i',-1),b'\x01'+struct.pack('<i',1024*1024+1)]:
            with self.assertRaises(ProtocolError): Decoder().feed(raw)

    def test_commands(self):
        self.assertEqual(command_frame('help'),b'\x04\x00\x00\x00help')
        for command in ['', ' ', 'a\nb', 'a\0b', 'x'*24001]:
            with self.assertRaises(ValueError): command_frame(command)

    def test_restart_budget(self):
        budget=RestartBudget(2,10)
        self.assertTrue(budget.take(0));self.assertTrue(budget.take(1));self.assertFalse(budget.take(2))
        self.assertTrue(budget.take(10));self.assertFalse(RestartBudget(0,10).take(1))

    def test_terminal_sanitizing(self):
        self.assertNotIn('\x1b',terminal_safe('a\x1b[2J'))

    def test_real_loopback_child(self):
        # A controlled fake child speaks the existing LocalAdmin wire protocol. No real game launch.
        source='''import socket,struct,sys,time
port=int(next(x[8:] for x in sys.argv if x.startswith('-console')))
with socket.create_connection(('127.0.0.1',port)) as s:
    s.sendall(bytes([23,10])+struct.pack('<i',4)+b'ready'[:4])
    def read(n):
        b=b''
        while len(b)<n:
            c=s.recv(n-len(b))
            if not c: raise RuntimeError('EOF')
            b+=c
        return b
    n=struct.unpack('<i',read(4))[0]
    command=read(n)
    s.sendall(bytes([10])+struct.pack('<i',len(command))+command+bytes([20]))
'''
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'fake.py';p.write_text(source)
            commands=queue.Queue()
            class ConnectedCapture(Capture):
                def write(self,text,color=None):
                    super().write(text,color)
                    if text=='Server console connected': commands.put('help')
            output=ConnectedCapture()
            result=supervise_once([sys.executable,str(p)],pathlib.Path(d),commands,output,5,5)
            self.assertEqual(result,(0,False),output.lines)
            self.assertIn(('help',10),output.lines)

if __name__=='__main__': unittest.main()
