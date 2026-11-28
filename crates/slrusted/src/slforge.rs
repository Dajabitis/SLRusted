//! Optional managed host lifecycle; all game state remains in Rust.
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use sl_config::SlForgeSettings;
use sl_net::MirrorServer;
use slforge_bridge::{Bridge, SharedBridge};

pub struct Runtime {
    bridge: SharedBridge,
    plugins: PathBuf,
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
        let entries = match std::fs::read_dir(&settings.plugins) {
            Ok(entries) => entries,
            Err(error) => {
                crate::log(format!("SLForge plugin directory: {error}"));
                return Some(Self {
                    bridge,
                    plugins: settings.plugins.clone(),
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
        })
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
