//! Bounded request state for the optional method-only managed bridge.
use crate::{ContractFingerprint, GameApp, ServiceBinding, ServiceError, abi};
use std::collections::BTreeMap;

const MAX_FRAME: usize = 1024 * 1024;
const MAX_PENDING: usize = 8;
const MAX_EPOCHS: usize = 256;
const MAX_BINDINGS: usize = 64;

#[derive(Default)]
pub struct NegotiatedServices {
    next: u64,
    epochs: BTreeMap<u64, BTreeMap<u64, Binding>>,
    pending_count: usize,
}

struct Binding {
    provider: ServiceBinding,
    last_request: u64,
    pending: Option<Pending>,
}

struct Pending {
    request: u64,
    input: Vec<u8>,
    reply: Reply,
}

#[derive(Debug)]
pub struct Reply {
    pub status: i32,
    pub bytes: Vec<u8>,
}

impl Reply {
    fn success(bytes: Vec<u8>) -> Self {
        Self { status: 0, bytes }
    }

    pub fn error(error: ServiceError) -> Self {
        let mut writer = abi::Writer::default();
        if error.code.len() + error.message.len() <= 2048 {
            let _ = writer.string(&error.code);
            let _ = writer.string(&error.message);
        } else {
            let _ = writer.string("native_error");
            let _ = writer.string("native service error exceeds maximum length");
        }
        Self {
            status: 1,
            bytes: writer.into_bytes(),
        }
    }
}

fn err(code: &str, message: &str) -> ServiceError {
    ServiceError::new(code, message)
}

impl NegotiatedServices {
    fn allocate(&mut self) -> Result<u64, ServiceError> {
        self.next = self
            .next
            .checked_add(1)
            .ok_or_else(|| err("scope_limit", "scope IDs exhausted"))?;
        Ok(self.next)
    }

    /// The managed host calls this for a real plugin generation, not user-supplied identity.
    pub fn open_epoch(&mut self) -> Result<u64, ServiceError> {
        if self.epochs.len() >= MAX_EPOCHS {
            return Err(err("scope_limit", "too many active plugin epochs"));
        }
        let epoch = self.allocate()?;
        self.epochs.insert(epoch, BTreeMap::new());
        Ok(epoch)
    }

    pub fn close_epoch(&mut self, epoch: u64) {
        if let Some(bindings) = self.epochs.remove(&epoch) {
            self.pending_count -= bindings
                .values()
                .filter(|binding| binding.pending.is_some())
                .count();
        }
    }

    pub fn close_binding(&mut self, epoch: u64, handle: u64) {
        if self
            .epochs
            .get_mut(&epoch)
            .and_then(|bindings| bindings.remove(&handle))
            .is_some_and(|binding| binding.pending.is_some())
        {
            self.pending_count -= 1;
        }
    }

    pub fn bind(&mut self, app: &GameApp, epoch: u64, input: &[u8]) -> Result<u64, ServiceError> {
        let bindings = self
            .epochs
            .get(&epoch)
            .ok_or_else(|| err("stale_epoch", "plugin epoch has retired"))?;
        if bindings.len() >= MAX_BINDINGS {
            return Err(err("scope_limit", "too many bindings for plugin epoch"));
        }
        let mut reader = abi::Reader::new(input);
        let id = reader.string()?;
        let version = reader.u32()?;
        let mut hash = [0; 32];
        for byte in &mut hash {
            *byte = reader.u8()?;
        }
        reader.finish()?;
        let provider = app.bind_service(&id, version, ContractFingerprint(hash))?;
        let handle = self.allocate()?;
        self.epochs.get_mut(&epoch).expect("live epoch").insert(
            handle,
            Binding {
                provider,
                last_request: 0,
                pending: None,
            },
        );
        Ok(handle)
    }

    /// Complete a matched request once. Status 3 announces only the exact required size.
    /// On retry, current epoch and provider are checked before using cached bytes.
    pub fn invoke(
        &mut self,
        app: &mut GameApp,
        epoch: u64,
        handle: u64,
        request: u64,
        input: &[u8],
        capacity: usize,
    ) -> Result<Reply, ServiceError> {
        if input.len() > MAX_FRAME {
            return Err(err(
                "invalid_argument",
                "input exceeds negotiated service frame limit",
            ));
        }
        let bindings = self
            .epochs
            .get_mut(&epoch)
            .ok_or_else(|| err("stale_epoch", "plugin epoch has retired"))?;
        let binding = bindings
            .get_mut(&handle)
            .ok_or_else(|| err("stale_binding", "binding unavailable in caller epoch"))?;
        if let Err(error) = app.check_binding(&binding.provider) {
            if binding.pending.take().is_some() {
                self.pending_count -= 1;
            }
            return Err(error);
        }
        if let Some(pending) = binding.pending.as_ref() {
            if pending.request == request && pending.input == input {
                if capacity < pending.reply.bytes.len() {
                    return Ok(required_size(pending.reply.bytes.len()));
                }
                self.pending_count -= 1;
                return Ok(binding
                    .pending
                    .take()
                    .expect("checked pending response")
                    .reply);
            }
            if request <= binding.last_request {
                return Err(err("stale_request", "pending retry request does not match"));
            }
            // A newer operation on this specific binding may abandon its own response.
            binding.pending = None;
            self.pending_count -= 1;
        } else if self.pending_count >= MAX_PENDING {
            return Err(err("scope_limit", "negotiated service reply queue is full"));
        }
        if request == 0 || request <= binding.last_request {
            return Err(err("stale_request", "request ID was already used"));
        }
        let mut reader = abi::Reader::new(input);
        let method = reader.string()?;
        let offset = input.len() - reader.remaining();
        binding.last_request = request;
        let reply = match app.call_bound(&binding.provider, &method, &input[offset..]) {
            Ok(bytes) if bytes.len() <= MAX_FRAME => Reply::success(bytes),
            Ok(_) => Reply::error(err(
                "response_too_large",
                "response exceeds negotiated service frame limit",
            )),
            Err(error) => Reply::error(error),
        };
        if capacity < reply.bytes.len() {
            let required = required_size(reply.bytes.len());
            self.pending_count += 1;
            binding.pending = Some(Pending {
                request,
                input: input.to_vec(),
                reply,
            });
            return Ok(required);
        }
        Ok(reply)
    }
}

fn required_size(size: usize) -> Reply {
    Reply {
        status: 3,
        bytes: (size as u32).to_le_bytes().to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CounterModule, CounterService, counter_contract};

    const COUNTER: &str = "slforge.example.counter";

    fn bind_frame(hash: ContractFingerprint) -> Vec<u8> {
        let mut writer = abi::Writer::default();
        writer.string(COUNTER).unwrap();
        writer.u32(1);
        writer.bytes_mut_extend(&hash.0);
        writer.into_bytes()
    }

    fn call_frame() -> Vec<u8> {
        let mut writer = abi::Writer::default();
        writer.string("increment").unwrap();
        writer.i64(1);
        writer.into_bytes()
    }

    #[test]
    fn mismatch_and_foreign_epoch_never_dispatch_then_retry_is_exactly_once() {
        let mut app = GameApp::default();
        app.register_module(&CounterModule).unwrap();
        let mut bridge = NegotiatedServices::default();
        let a = bridge.open_epoch().unwrap();
        let b = bridge.open_epoch().unwrap();
        assert_eq!(
            bridge
                .bind(&app, a, &bind_frame(ContractFingerprint([3; 32])))
                .unwrap_err()
                .code,
            "schema_mismatch"
        );
        let handle = bridge
            .bind(
                &app,
                a,
                &bind_frame(counter_contract().fingerprint().unwrap()),
            )
            .unwrap();
        assert_eq!(
            bridge
                .invoke(&mut app, b, handle, 1, &call_frame(), 8)
                .unwrap_err()
                .code,
            "stale_binding"
        );
        assert_eq!(
            app.service_mut::<CounterService>(COUNTER).unwrap().value(),
            0
        );
        assert_eq!(
            bridge
                .invoke(&mut app, a, handle, 1, &call_frame(), 0)
                .unwrap()
                .status,
            3
        );
        assert_eq!(
            bridge
                .invoke(&mut app, a, handle, 1, b"", 8)
                .unwrap_err()
                .code,
            "stale_request"
        );
        assert_eq!(
            bridge
                .invoke(&mut app, a, handle, 1, &call_frame(), 8)
                .unwrap()
                .bytes,
            1_i64.to_le_bytes()
        );
        assert_eq!(
            bridge
                .invoke(&mut app, a, handle, 1, &call_frame(), 8)
                .unwrap_err()
                .code,
            "stale_request"
        );
        assert_eq!(
            app.service_mut::<CounterService>(COUNTER).unwrap().value(),
            1
        );
    }

    #[test]
    fn epoch_or_provider_retirement_invalidates_pending_responses() {
        let mut app = GameApp::default();
        app.register_module(&CounterModule).unwrap();
        let mut bridge = NegotiatedServices::default();
        let a = bridge.open_epoch().unwrap();
        let b = bridge.open_epoch().unwrap();
        let schema = bind_frame(counter_contract().fingerprint().unwrap());
        let a1 = bridge.bind(&app, a, &schema).unwrap();
        let b1 = bridge.bind(&app, b, &schema).unwrap();
        assert_eq!(
            bridge
                .invoke(&mut app, a, a1, 1, &call_frame(), 0)
                .unwrap()
                .status,
            3
        );
        assert_eq!(
            bridge
                .invoke(&mut app, b, b1, 1, &call_frame(), 0)
                .unwrap()
                .status,
            3
        );
        bridge.close_epoch(a);
        assert_eq!(
            bridge
                .invoke(&mut app, a, a1, 1, &call_frame(), 8)
                .unwrap_err()
                .code,
            "stale_epoch"
        );
        assert_eq!(
            bridge
                .invoke(&mut app, b, b1, 1, &call_frame(), 8)
                .unwrap()
                .bytes,
            2_i64.to_le_bytes()
        );
        assert_eq!(
            bridge
                .invoke(&mut app, b, b1, 2, &call_frame(), 0)
                .unwrap()
                .status,
            3
        );
        assert!(app.unregister_module(COUNTER));
        app.register_module(&CounterModule).unwrap();
        assert_eq!(
            bridge
                .invoke(&mut app, b, b1, 2, &call_frame(), 8)
                .unwrap_err()
                .code,
            "stale_binding"
        );
        let b2 = bridge.bind(&app, b, &schema).unwrap();
        assert_eq!(
            bridge
                .invoke(&mut app, b, b2, 1, &call_frame(), 8)
                .unwrap()
                .bytes,
            1_i64.to_le_bytes()
        );
    }
    #[test]
    fn pending_budget_is_bounded_before_dispatch_and_recovered_on_owner_close() {
        let mut app = GameApp::default();
        app.register_module(&CounterModule).unwrap();
        let mut bridge = NegotiatedServices::default();
        let e = bridge.open_epoch().unwrap();
        let ready = bridge.open_epoch().unwrap();
        let schema = bind_frame(counter_contract().fingerprint().unwrap());
        for _ in 0..MAX_PENDING {
            let b = bridge.bind(&app, e, &schema).unwrap();
            assert_eq!(
                bridge
                    .invoke(&mut app, e, b, 1, &call_frame(), 0)
                    .unwrap()
                    .status,
                3
            );
        }
        let other = bridge.bind(&app, ready, &schema).unwrap();
        assert_eq!(
            bridge
                .invoke(&mut app, ready, other, 1, &call_frame(), 8)
                .unwrap_err()
                .code,
            "scope_limit"
        );
        assert_eq!(
            app.service_mut::<CounterService>(COUNTER).unwrap().value(),
            MAX_PENDING as i64
        );
        bridge.close_epoch(e);
        assert!(
            bridge
                .invoke(&mut app, ready, other, 1, &call_frame(), 8)
                .is_ok()
        );
    }
}
