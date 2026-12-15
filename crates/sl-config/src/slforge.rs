//! Filesystem setup for the optional SLForge runtime.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{ConfigError, SlForgeSettings};

const TEMPLATE: &[u8] = b"# Optional in-process SLForge runtime. Restart after changes.\n\
    # Relative paths in this file are relative to the SLForge directory.\n\
    # enabled = false\n\
    # mode = \"hybrid\" # core-only, rust-only, managed-only, hybrid; enabled=false overrides all\n\
    # host = \"runtime/SLForge.InProcess.dll\"\n\
    # nethost = \"runtime/nethost.dll\" # use runtime/libnethost.so on Linux\n\
    # plugins = \"plugins/experimental\" # replaces the global and port roots\n";

/// With no explicit mode, existing enabled installations keep linked modules + CoreCLR.
/// The independent enabled switch must be true before any extension is activated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    CoreOnly,
    RustOnly,
    ManagedOnly,
    #[default]
    Hybrid,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AppSettings {
    enabled: Option<bool>,
    mode: Option<Mode>,
    host: Option<PathBuf>,
    nethost: Option<PathBuf>,
    plugins: Option<PathBuf>,
}

pub struct Installation {
    pub settings: SlForgeSettings,
    pub scopes: Vec<ManagedScope>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedScope {
    pub plugins: PathBuf,
    pub dependencies: Vec<PathBuf>,
    pub configs: PathBuf,
    pub data: PathBuf,
}

impl Installation {
    /// Creates the platform-independent layout even while the managed host is disabled.
    /// Existing explicit legacy TOML values take precedence for migration.
    pub fn prepare(
        app_folder: &Path,
        port: u16,
        legacy: &SlForgeSettings,
        legacy_keys: &HashSet<String>,
    ) -> Result<Self, ConfigError> {
        let root = app_folder.join("SLForge");
        let port = port.to_string();
        let io = |error| ConfigError::Io(root.display().to_string(), error);
        for kind in ["plugins", "modules", "dependencies", "configs", "data"] {
            for scope in ["global", &port] {
                fs::create_dir_all(root.join(kind).join(scope)).map_err(io)?;
            }
        }
        fs::create_dir_all(root.join("logs").join(&port)).map_err(io)?;
        let config = root.join("slforge.toml");
        let filename = || config.display().to_string();
        sl_admin::fileio::create_file(&config, TEMPLATE)
            .map_err(|error| ConfigError::Io(filename(), error))?;
        let text =
            fs::read_to_string(&config).map_err(|error| ConfigError::Io(filename(), error))?;
        let app: AppSettings =
            toml::from_str(&text).map_err(|error| ConfigError::Parse(filename(), error))?;
        let mut settings = legacy.clone();
        if !legacy_keys.contains("slforge.enabled")
            && let Some(enabled) = app.enabled
        {
            settings.enabled = enabled;
        }
        if !legacy_keys.contains("slforge.mode")
            && let Some(mode) = app.mode
        {
            settings.mode = mode;
        }
        if !legacy_keys.contains("slforge.host")
            && let Some(host) = app.host
        {
            settings.host = root.join(host);
        }
        if !legacy_keys.contains("slforge.nethost")
            && let Some(nethost) = app.nethost
        {
            settings.nethost = root.join(nethost);
        }
        let scope = |name: &str, plugins: PathBuf| {
            let mut dependencies = vec![root.join("dependencies").join(name)];
            if name != "global" {
                dependencies.push(root.join("dependencies/global"));
            }
            ManagedScope {
                plugins,
                dependencies,
                configs: root.join("configs").join(name),
                data: root.join("data").join(name),
            }
        };
        let scopes = if legacy_keys.contains("slforge.plugins") {
            vec![scope(&port, legacy.plugins.clone())]
        } else if let Some(plugins) = app.plugins {
            vec![scope(&port, root.join(plugins))]
        } else {
            vec![
                scope("global", root.join("plugins/global")),
                scope(&port, root.join("plugins").join(&port)),
            ]
        };
        Ok(Self { settings, scopes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_runtime_modes_are_explicit_and_follow_startup_precedence() {
        let config = |s: &str| crate::Config::parse(s, "mode-test");
        let disabled = config("[slforge]\nmode='rust-only'").unwrap().slforge;
        assert!(!disabled.enabled);
        assert_eq!(disabled.mode, Mode::RustOnly);
        assert!(config("[slforge]\nmode='guess'").is_err());
        assert_eq!(
            config("[slforge]\nenabled=true").unwrap().slforge.mode,
            Mode::Hybrid
        );
        for (name, expected) in [
            ("rust-only", Mode::RustOnly),
            ("managed-only", Mode::ManagedOnly),
            ("core-only", Mode::CoreOnly),
            ("hybrid", Mode::Hybrid),
        ] {
            let text = format!("[slforge]\nenabled=true\nmode='{name}'");
            let cfg = config(&text).unwrap();
            assert_eq!(cfg.slforge.mode, expected);
        }

        let dir = std::env::temp_dir().join(format!("slforge-mode-{}", std::process::id()));
        fs::create_dir_all(dir.join("SLForge")).unwrap();
        let file = dir.join("SLForge/slforge.toml");
        fs::write(&file, "enabled=true\nmode='rust-only'\n").unwrap();
        let legacy = SlForgeSettings::default();
        let local = Installation::prepare(&dir, 7777, &legacy, &HashSet::new()).unwrap();
        assert!(local.settings.enabled);
        assert_eq!(local.settings.mode, Mode::RustOnly);
        let keys = HashSet::from(["slforge.mode".into(), "slforge.enabled".into()]);
        let locked = Installation::prepare(&dir, 7777, &legacy, &keys).unwrap();
        assert!(!locked.settings.enabled);
        assert_eq!(locked.settings.mode, Mode::Hybrid);
        fs::write(&file, "enabled=true\nmode='invalid'\n").unwrap();
        assert!(Installation::prepare(&dir, 7777, &legacy, &HashSet::new()).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn creates_both_scopes_preserves_settings_and_honors_legacy_paths() {
        let app = std::env::temp_dir().join(format!("slforge-installation-{}", std::process::id()));
        let settings = SlForgeSettings::default();
        let first = Installation::prepare(&app, 7777, &settings, &HashSet::new()).unwrap();
        let root = app.join("SLForge");
        assert_eq!(
            first
                .scopes
                .iter()
                .map(|scope| &scope.plugins)
                .collect::<Vec<_>>(),
            [&root.join("plugins/global"), &root.join("plugins/7777")]
        );
        assert!(!first.settings.enabled);
        let config = root.join("slforge.toml");
        let contents = "enabled = true\nhost = 'runtime/host.dll'\n";
        fs::write(&config, contents).unwrap();
        let legacy_keys = HashSet::from(["slforge.plugins".to_string()]);
        let second = Installation::prepare(&app, 7778, &settings, &legacy_keys).unwrap();
        assert_eq!(fs::read_to_string(config).unwrap(), contents);
        assert!(second.settings.enabled);
        assert_eq!(second.settings.host, root.join("runtime/host.dll"));
        assert_eq!(second.scopes[0].plugins, settings.plugins);
        assert_eq!(
            second.scopes[0].dependencies,
            [
                root.join("dependencies/7778"),
                root.join("dependencies/global")
            ]
        );
        for kind in ["plugins", "modules", "dependencies", "configs", "data"] {
            for scope in ["global", "7777", "7778"] {
                assert!(root.join(kind).join(scope).is_dir());
            }
        }
        assert!(root.join("logs/7777").is_dir());
        assert!(root.join("logs/7778").is_dir());
        assert!(!root.join("logs/global").exists());
        let _ = fs::remove_dir_all(app);
    }
}
