//! Bounded, opt-in communication with the separate managed plugin host.
#![forbid(unsafe_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sl_plugin_api::{
    BeforeDamage, Cancellable, EventBus, PlayerAdded, PlayerJoined, PlayerLeaving,
};

const PROTOCOL_VERSION: u64 = 1;
const MAX_FRAME: u64 = 64 * 1024;

struct Request {
    data: Value,
    response: mpsc::Sender<Result<Value, String>>,
}

/// Owns one host connection. A timed-out connection is retired and never reused.
pub struct Bridge {
    worker: Option<SyncSender<Request>>,
    next_id: u64,
    event_timeout: Duration,
    lifecycle_timeout: Duration,
}

impl Bridge {
    pub fn start(
        host: &Path,
        event_timeout: Duration,
        lifecycle_timeout: Duration,
    ) -> Result<Self, String> {
        let mut child = Command::new("dotnet")
            .arg(host)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("starting managed host: {e}"))?;
        let mut input = child.stdin.take().ok_or("host stdin unavailable")?;
        let output = child.stdout.take().ok_or("host stdout unavailable")?;
        let (tx, rx) = mpsc::sync_channel::<Request>(1);
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Ok(request) = rx.recv() {
                let shutdown =
                    request.data.get("command").and_then(Value::as_str) == Some("shutdown");
                let result = exchange(&mut input, &mut output, &request.data);
                let failed = result.is_err();
                let abandoned = request.response.send(result).is_err();
                if shutdown || failed || abandoned {
                    break;
                }
            }
            // EOF asks a healthy host to disable its plugins and exit. A stuck plugin cannot
            // block the server thread, and is never forcibly terminated without permission.
            drop(input);
            let _ = child.wait();
        });
        let mut bridge = Self {
            worker: Some(tx),
            next_id: 0,
            event_timeout,
            lifecycle_timeout,
        };
        let reply = bridge.request(json!({"command":"hello"}), lifecycle_timeout)?;
        if reply.get("protocol").and_then(Value::as_u64) != Some(PROTOCOL_VERSION) {
            return Err("managed host protocol mismatch".into());
        }
        Ok(bridge)
    }

    fn request(&mut self, mut data: Value, timeout: Duration) -> Result<Value, String> {
        if !data.is_object() {
            return Err("request must be an object".into());
        }
        self.next_id = self.next_id.checked_add(1).ok_or("request IDs exhausted")?;
        let id = self.next_id;
        data["version"] = json!(PROTOCOL_VERSION);
        data["requestId"] = json!(id);
        let (tx, rx) = mpsc::channel();
        let Some(worker) = &self.worker else {
            return Err("managed host unavailable".into());
        };
        if worker.try_send(Request { data, response: tx }).is_err() {
            self.worker.take();
            return Err("managed host queue unavailable".into());
        }
        let reply = match rx.recv_timeout(timeout) {
            Ok(Ok(reply)) => reply,
            Ok(Err(error)) => {
                self.worker.take();
                return Err(error);
            }
            Err(error) => {
                self.worker.take();
                return Err(format!("managed host response deadline: {error}"));
            }
        };
        if reply.get("version").and_then(Value::as_u64) != Some(PROTOCOL_VERSION)
            || reply.get("requestId").and_then(Value::as_u64) != Some(id)
            || reply.get("ok").and_then(Value::as_bool).is_none()
        {
            self.worker.take();
            return Err("invalid managed host response".into());
        }
        Ok(reply)
    }

    pub fn lifecycle(&mut self, request: Value) -> Result<Value, String> {
        let result = self.request(request, self.lifecycle_timeout)?;
        if result["ok"] != true {
            return Err(result["error"]
                .as_str()
                .unwrap_or("host rejected request")
                .into());
        }
        Ok(result)
    }

    fn event(&mut self, request: Value) -> Result<Value, String> {
        let result = self.request(request, self.event_timeout)?;
        if result["ok"] != true {
            return Err(result["error"]
                .as_str()
                .unwrap_or("host rejected event")
                .into());
        }
        Ok(result)
    }

    /// Exchange asynchronous service calls without allowing reentrant game-thread calls.
    pub fn service_exchange(&mut self, request: Value) -> Result<Value, String> {
        self.event(request)
    }

    /// Retire a malformed or failed managed connection without terminating its process.
    pub fn retire(&mut self) {
        self.worker.take();
    }

    pub fn is_active(&self) -> bool {
        self.worker.is_some()
    }

    pub fn shutdown(&mut self) {
        if self.worker.is_some() {
            if let Err(error) = self.lifecycle(json!({"command":"shutdown"})) {
                eprintln!("SLForge shutdown: {error}");
            }
            self.worker.take();
        }
    }
}

fn exchange(
    input: &mut impl Write,
    output: &mut impl BufRead,
    data: &Value,
) -> Result<Value, String> {
    let mut bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    if bytes.len() as u64 >= MAX_FRAME {
        return Err("request frame too large".into());
    }
    bytes.push(b'\n');
    input
        .write_all(&bytes)
        .and_then(|()| input.flush())
        .map_err(|e| e.to_string())?;
    let mut line = Vec::new();
    output
        .take(MAX_FRAME + 1)
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?;
    if line.len() as u64 > MAX_FRAME || !line.ends_with(b"\n") {
        return Err("invalid or oversized response frame".into());
    }
    serde_json::from_slice(&line).map_err(|e| format!("invalid response JSON: {e}"))
}

pub type SharedBridge = Arc<Mutex<Bridge>>;

/// Attach managed views to the existing server event bus. Failure is fail-open.
pub fn attach(
    bus: &mut EventBus,
    bridge: &SharedBridge,
) -> Result<(), sl_plugin_api::RegistrationExhausted> {
    let group = bus.new_group()?;
    let added = Arc::clone(bridge);
    bus.subscribe_with_priority::<PlayerAdded>(Some(group), 0, move |event| {
        send_event(&added, json!({"command":"playerAdded", "connectionId":event.connection_id, "netId":event.net_id, "playerId":event.player_id}));
    })?;
    let joined = Arc::clone(bridge);
    if let Err(error) = bus.subscribe_with_priority::<PlayerJoined>(Some(group), 0, move |event| {
        send_event(&joined, json!({"command":"playerJoined", "connectionId":event.connection_id, "netId":event.net_id, "playerId":event.player_id}));
    }) { bus.unsubscribe_group(group); return Err(error); }
    let leaving = Arc::clone(bridge);
    if let Err(error) = bus.subscribe_with_priority::<PlayerLeaving>(Some(group), 0, move |event| {
        send_event(&leaving, json!({"command":"playerLeaving", "connectionId":event.connection_id, "netId":event.net_id, "playerId":event.player_id}));
    }) { bus.unsubscribe_group(group); return Err(error); }
    let damage = Arc::clone(bridge);
    if let Err(error) = bus.subscribe_with_priority::<BeforeDamage>(Some(group), 0, move |event| {
        let request = json!({"command":"beforeDamage", "victim":event.victim(), "attacker":event.attacker(), "damage":event.damage(), "cancelled":event.is_cancelled()});
        if let Some(reply) = send_event(&damage, request) {
            let Some((replacement, cancelled)) = damage_reply(&reply, event.damage()) else {
                if let Ok(mut bridge) = damage.try_lock() { bridge.worker.take(); }
                eprintln!("SLForge event: invalid damage response");
                return;
            };
            if let Some(amount) = replacement { event.set_damage(amount); }
            if cancelled { event.cancel(); }
        }
    }) { bus.unsubscribe_group(group); return Err(error); }
    Ok(())
}

fn damage_reply(reply: &Value, original: f32) -> Option<(Option<f32>, bool)> {
    let cancelled = reply.get("cancelled")?.as_bool()?;
    let amount = reply.get("damage")?.as_f64()?;
    // An unchanged native instant-kill sentinel is valid, but a replacement must be bounded.
    if amount.is_finite() && amount as f32 == original {
        return Some((None, cancelled));
    }
    if !amount.is_finite() || !(0.0..=f64::from(sl_plugin_api::MAX_PLUGIN_DAMAGE)).contains(&amount)
    {
        return None;
    }
    Some((Some(amount as f32), cancelled))
}

fn send_event(bridge: &SharedBridge, request: Value) -> Option<Value> {
    // A concurrent lifecycle operation must never make a game event wait on this mutex.
    let mut bridge = bridge.try_lock().ok()?;
    bridge.worker.as_ref()?;
    match bridge.event(request) {
        Ok(response) => Some(response),
        Err(error) => {
            eprintln!("SLForge event: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn response_frame_must_be_complete_bounded_json() {
        let mut input = Vec::new();
        let mut good = Cursor::new(b"{\"ok\":true}\n".to_vec());
        assert_eq!(
            exchange(&mut input, &mut good, &json!({"command":"hello"})).unwrap()["ok"],
            true
        );
        assert!(input.ends_with(b"\n"));
        assert!(
            exchange(
                &mut Vec::new(),
                &mut Cursor::new(b"{}".to_vec()),
                &json!({})
            )
            .is_err()
        );
        assert!(
            exchange(
                &mut Vec::new(),
                &mut Cursor::new(b"nope\n".to_vec()),
                &json!({})
            )
            .is_err()
        );
        let oversized = vec![b'x'; MAX_FRAME as usize + 1];
        assert!(exchange(&mut Vec::new(), &mut Cursor::new(oversized), &json!({})).is_err());
    }

    #[test]
    fn damage_response_is_validated_before_applying_cancellation() {
        assert_eq!(
            damage_reply(&json!({"damage":-1, "cancelled":false}), -1.0),
            Some((None, false))
        );
        assert_eq!(
            damage_reply(&json!({"damage":5, "cancelled":true}), 10.0),
            Some((Some(5.0), true))
        );
        assert_eq!(
            damage_reply(&json!({"damage":0.1, "cancelled":false}), 0.1_f32),
            Some((None, false))
        );
        assert_eq!(
            damage_reply(&json!({"damage":-2, "cancelled":true}), 10.0),
            None
        );
        assert_eq!(
            damage_reply(&json!({"damage":1000001, "cancelled":true}), 10.0),
            None
        );
        assert_eq!(damage_reply(&json!({"damage":5}), 10.0), None);
    }
}
