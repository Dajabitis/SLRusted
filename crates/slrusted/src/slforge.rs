//! Optional managed host lifecycle; all game state remains in Rust.
use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use sl_config::SlForgeSettings;
use sl_net::MirrorServer;
use slforge_bridge::{Bridge, SharedBridge};
use slforge_modules::{GameApp, register_builtin_modules};

const SERVICE_POLL_INTERVAL: Duration = Duration::from_millis(100);
const MAX_CALLS: usize = 32;

pub struct Runtime {
    bridge: SharedBridge,
    plugins: PathBuf,
    app: GameApp,
    pending_results: Vec<serde_json::Value>,
    pending_events: VecDeque<slforge_modules::ServiceEvent>,
    next_poll: Instant,
    last_call_id: u64,
}

impl Runtime {
    pub fn start(settings: &SlForgeSettings, server: &mut MirrorServer) -> Option<Self> {
        if !settings.enabled {
            return None;
        }
        let event_timeout = Duration::from_millis(settings.event_timeout_ms);
        let lifecycle_timeout = Duration::from_millis(settings.lifecycle_timeout_ms);
        let bridge = match Bridge::start(&settings.host, event_timeout, lifecycle_timeout) {
            Ok(bridge) => Arc::new(Mutex::new(bridge)),
            Err(error) => {
                crate::log(format!("SLForge disabled: {error}"));
                return None;
            }
        };
        if let Err(error) = slforge_bridge::attach(server.plugin_events(), &bridge) {
            crate::log(format!("SLForge disabled: {error}"));
            if let Ok(mut host) = bridge.lock() {
                host.shutdown();
            }
            return None;
        }
        let mut app = GameApp::default();
        if let Err(error) = register_builtin_modules(&mut app) {
            crate::log(format!(
                "SLForge native module registration failed: {error}"
            ));
        }
        let entries = match std::fs::read_dir(&settings.plugins) {
            Ok(entries) => entries,
            Err(error) => {
                crate::log(format!("SLForge plugin directory: {error}"));
                return Some(Self {
                    bridge,
                    plugins: settings.plugins.clone(),
                    app,
                    pending_results: Vec::new(),
                    pending_events: VecDeque::new(),
                    next_poll: Instant::now(),
                    last_call_id: 0,
                });
            }
        };
        let mut paths: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && path.join("plugin.json").is_file())
            .collect();
        paths.sort();
        for path in paths {
            let Ok(path) = path.canonicalize() else {
                continue;
            };
            let result = bridge
                .lock()
                .map_err(|e| e.to_string())
                .and_then(|mut host| host.lifecycle(json!({"command":"load", "directory":path})));
            match result {
                Ok(value) => crate::log(format!(
                    "SLForge loaded {}",
                    value["id"].as_str().unwrap_or("?")
                )),
                Err(error) => crate::log(format!(
                    "SLForge failed to load {}: {error}",
                    path.display()
                )),
            }
        }
        Some(Self {
            bridge,
            plugins: settings.plugins.clone(),
            app,
            pending_results: Vec::new(),
            pending_events: VecDeque::new(),
            next_poll: Instant::now(),
            last_call_id: 0,
        })
    }

    /// Executes exported Rust service calls on the game thread at a safe point.
    pub fn poll_services(&mut self) {
        let now = Instant::now();
        if now < self.next_poll {
            return;
        }
        self.next_poll = now + SERVICE_POLL_INTERVAL;
        let Ok(mut host) = self.bridge.try_lock() else {
            return;
        };
        if !host.is_active() {
            return;
        }
        let events: Vec<_> = self
            .pending_events
            .drain(..self.pending_events.len().min(16))
            .collect();
        let request = json!({"command":"serviceExchange", "results":std::mem::take(&mut self.pending_results), "events":events});
        let response = match host.service_exchange(request) {
            Ok(response) => response,
            Err(error) => {
                host.retire();
                crate::log(format!("SLForge service bridge: {error}"));
                return;
            }
        };
        let Some(calls) = response.get("calls").and_then(serde_json::Value::as_array) else {
            host.retire();
            crate::log("SLForge service bridge: invalid call list");
            return;
        };
        let mut last = self.last_call_id;
        let valid = calls.len() <= MAX_CALLS
            && calls.iter().all(|call| {
                let Some(id) = call.get("callId").and_then(serde_json::Value::as_u64) else {
                    return false;
                };
                if id <= last {
                    return false;
                }
                last = id;
                let text_ok = |field: &str, max: usize| {
                    call.get(field)
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|s| !s.is_empty() && s.len() <= max)
                };
                text_ok("owner", 128)
                    && text_ok("service", 128)
                    && text_ok("method", 80)
                    && call
                        .get("generation")
                        .and_then(serde_json::Value::as_u64)
                        .is_some_and(|n| n > 0)
                    && call
                        .get("version")
                        .and_then(serde_json::Value::as_u64)
                        .is_some_and(|n| n > 0 && u32::try_from(n).is_ok())
                    && call.get("arguments").is_some_and(|v| {
                        v.is_object()
                            && serde_json::to_vec(v).is_ok_and(|bytes| bytes.len() <= 1024)
                    })
            });
        if !valid {
            host.retire();
            crate::log("SLForge service bridge: invalid call batch");
            return;
        }
        self.last_call_id = last;
        for call in calls {
            // The entire batch was validated above.
            let Some(id) = call.get("callId").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let Some(service) = call.get("service").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(method) = call.get("method").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(version) = call
                .get("version")
                .and_then(serde_json::Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
            else {
                continue;
            };
            let result = self
                .app
                .call(service, version, method, call["arguments"].clone());
            self.pending_results.push(match result {
                Ok(value) if serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() <= 1024) => json!({"callId":id, "ok":true, "value":value}),
                Ok(_) => json!({"callId":id, "ok":false, "error":{"code":"response_too_large", "message":"service response exceeds limit"}}),
                Err(error) if error.code.len() <= 128 && serde_json::to_vec(&error).is_ok_and(|bytes| bytes.len() <= 1024) => json!({"callId":id, "ok":false, "error":error}),
                Err(_) => json!({"callId":id, "ok":false, "error":{"code":"service_error", "message":"service error exceeds limit"}}),
            });
        }
        let mut dropped = self.app.take_dropped_events();
        for event in self.app.drain_events() {
            if self.pending_events.len() < 256 {
                self.pending_events.push_back(event);
            } else {
                dropped += 1;
            }
        }
        dropped += self.app.take_dropped_events();
        if dropped != 0 {
            crate::log(format!(
                "SLForge dropped {dropped} invalid or excess service events"
            ));
        }
    }

    pub fn command(&self, command: &str) -> bool {
        let mut words = command.split_whitespace();
        if words.next() != Some("slforge") {
            return false;
        }
        let request = match (words.next(), words.next(), words.next()) {
            (Some("list"), None, None) => json!({"command":"list"}),
            (Some("reload"), Some(id), None) => json!({"command":"reload", "id":id}),
            (Some("unload"), Some(id), None) => json!({"command":"unload", "id":id}),
            (Some("load"), Some(name), None) => match plugin_directory(&self.plugins, name) {
                Ok(path) => json!({"command":"load", "directory":path}),
                Err(error) => {
                    crate::log(format!("SLForge: {error}"));
                    return true;
                }
            },
            _ => {
                crate::log(
                    "Usage: slforge list | slforge load <directory> | slforge reload <id> | slforge unload <id>",
                );
                return true;
            }
        };
        match self
            .bridge
            .lock()
            .map_err(|e| e.to_string())
            .and_then(|mut host| host.lifecycle(request))
        {
            Ok(response) => crate::log(format!("SLForge: {response}")),
            Err(error) => crate::log(format!("SLForge: {error}")),
        }
        true
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Ok(mut host) = self.bridge.lock() {
            host.shutdown();
        }
    }
}

fn plugin_directory(root: &Path, name: &str) -> Result<PathBuf, String> {
    let mut parts = Path::new(name).components();
    if !matches!(parts.next(), Some(Component::Normal(_))) || parts.next().is_some() {
        return Err("plugin directory must be a single name".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let path = root.join(name).canonicalize().map_err(|e| e.to_string())?;
    if path.parent() != Some(root.as_path()) || !path.join("plugin.json").is_file() {
        return Err("plugin directory must be a direct child with plugin.json".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_load_rejects_paths_instead_of_single_directory_names() {
        let root = Path::new(".");
        assert!(plugin_directory(root, "..").is_err());
        assert!(plugin_directory(root, "a/b").is_err());
        assert!(plugin_directory(root, "").is_err());
    }
}
