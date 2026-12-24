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
    # host = \"runtime/SLForge.Host.Game.dll\"\n\
    # nethost = \"runtime/nethost.dll\" # use runtime/libnethost.so on Linux\n\
    # dotnet_root = \"dotnet\" # optional verified private runtime directory\n\
    # plugins = \"plugins/experimental\" # replaces the global and port roots\n\
    # embedded_root = \"D:/private/SLForgeEmbedded\" # separate opt-in managed scope\n";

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
    dotnet_root: Option<PathBuf>,
    plugins: Option<PathBuf>,
    embedded_root: Option<PathBuf>,
}

pub struct Installation {
    pub settings: SlForgeSettings,
    pub scopes: Vec<ManagedScope>,
    pub embedded_root_refusal: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedScope {
    pub plugins: PathBuf,
    pub dependencies: Vec<PathBuf>,
    pub configs: PathBuf,
    pub data: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedded_root: Option<PathBuf>,
}

// Compare missing legacy roots using their nearest existing canonical ancestor.
fn comparison_path(path: &Path) -> Result<PathBuf, String> {
    match path.canonicalize() {
        Ok(resolved) => Ok(resolved),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let name = path.file_name().ok_or_else(|| error.to_string())?;
            let parent = path.parent().ok_or_else(|| error.to_string())?;
            Ok(comparison_path(parent)?.join(name))
        }
        Err(error) => Err(error.to_string()),
    }
}

fn contains_path(parent: &Path, child: &Path) -> bool {
    #[cfg(windows)]
    {
        let mut tail = child.components();
        parent.components().all(|head| {
            tail.next().is_some_and(|part| {
                head.as_os_str().to_string_lossy().to_uppercase()
                    == part.as_os_str().to_string_lossy().to_uppercase()
            })
        })
    }
    #[cfg(not(windows))]
    {
        child.starts_with(parent)
    }
}

fn validate_embedded_root(
    path: PathBuf,
    app_root: &Path,
    scopes: &[ManagedScope],
) -> Result<PathBuf, String> {
    use std::path::Component;
    if !path.is_absolute()
        || path.parent().is_none()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(
            "embedded_root must be an explicit absolute, non-root path without traversal".into(),
        );
    }
    #[cfg(windows)]
    if !matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))
    ) {
        return Err(
            "embedded_root must use explicit local-drive syntax, not UNC/device syntax".into(),
        );
    }
    for ancestor in path.ancestors() {
        let meta = fs::symlink_metadata(ancestor)
            .map_err(|error| format!("embedded_root directory unavailable: {error}"))?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err("embedded_root and every ancestor must be ordinary directories".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err("embedded_root or ancestor is a reparse point".into());
            }
        }
    }
    let canonical = path.canonicalize().map_err(|error| error.to_string())?;
    let modules = app_root.join("modules");
    let existing = std::iter::once(modules.as_path()).chain(scopes.iter().flat_map(|scope| {
        [
            scope.plugins.as_path(),
            scope.configs.as_path(),
            scope.data.as_path(),
        ]
        .into_iter()
        .chain(scope.dependencies.iter().map(PathBuf::as_path))
    }));
    for other in existing {
        let absolute = std::path::absolute(other).map_err(|error| error.to_string())?;
        let normalized = comparison_path(&absolute)?;
        if contains_path(&canonical, &normalized) || contains_path(&normalized, &canonical) {
            return Err("embedded_root must not overlap a legacy plugin, dependency, config, data, or modules root".into());
        }
    }
    // Preserve the supplied absolute path. The managed owner rechecks parents
    // and reads only its own Plugins/Dependencies scope.
    Ok(path)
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
        // The managed host accepts only absolute scopes, and `-appdatapath` may be relative.
        let root = std::path::absolute(app_folder)
            .map_err(|error| ConfigError::Io(app_folder.display().to_string(), error))?
            .join("SLForge");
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
        if !legacy_keys.contains("slforge.dotnet_root")
            && let Some(dotnet_root) = app.dotnet_root
        {
            settings.dotnet_root = Some(root.join(dotnet_root));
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
                embedded_root: None,
            }
        };
        let mut scopes = if legacy_keys.contains("slforge.plugins") {
            vec![scope(&port, legacy.plugins.clone())]
        } else if let Some(plugins) = app.plugins {
            vec![scope(&port, root.join(plugins))]
        } else {
            vec![
                scope("global", root.join("plugins/global")),
                scope(&port, root.join("plugins").join(&port)),
            ]
        };
        let mut embedded_root_refusal = None;
        if settings.enabled
            && matches!(settings.mode, Mode::ManagedOnly | Mode::Hybrid)
            && let Some(path) = app.embedded_root
        {
            match validate_embedded_root(path, &root, &scopes) {
                Ok(path) => {
                    // Exactly one managed host scope owns this flat catalog.
                    scopes
                        .last_mut()
                        .expect("installation has a scope")
                        .embedded_root = Some(path);
                }
                Err(error) => embedded_root_refusal = Some(error),
            }
        }
        Ok(Self {
            settings,
            scopes,
            embedded_root_refusal,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_profile_is_opt_in_once_and_respects_effective_mode_and_legacy_scopes() {
        let scratch = std::env::temp_dir().join(format!(
            "slforge-embedded-config-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&scratch).unwrap();
        let app = scratch.join("app");
        let experimental = scratch.join("flat");
        fs::create_dir_all(app.join("SLForge")).unwrap();
        fs::create_dir(&experimental).unwrap();
        let file = app.join("SLForge/slforge.toml");
        let admin_root = toml::Value::String(experimental.to_string_lossy().into_owned());
        let legacy = SlForgeSettings::default();
        let keys = HashSet::new();
        let make = || Installation::prepare(&app, 7777, &legacy, &keys).unwrap();

        fs::write(&file, "enabled=true").unwrap();
        let ordinary = make();
        assert_eq!(ordinary.scopes.len(), 2);
        assert!(ordinary.embedded_root_refusal.is_none());
        assert!(ordinary.scopes.iter().all(|scope| {
            scope.embedded_root.is_none()
                && !toml::to_string(scope).unwrap().contains("embeddedRoot")
        }));

        fs::write(&file, format!("enabled=true\nembedded_root={admin_root}")).unwrap();
        let on = make();
        assert!(on.embedded_root_refusal.is_none());
        assert_eq!(on.scopes.len(), 2);
        assert_eq!(on.scopes[0].plugins, ordinary.scopes[0].plugins);
        assert_eq!(on.scopes[1].plugins, ordinary.scopes[1].plugins);
        assert!(on.scopes[0].embedded_root.is_none());
        assert_eq!(on.scopes[1].embedded_root.as_ref(), Some(&experimental));

        let legacy_only = Installation::prepare(
            &app,
            7777,
            &legacy,
            &HashSet::from(["slforge.plugins".into()]),
        )
        .unwrap();
        assert_eq!(legacy_only.scopes.len(), 1);
        assert_eq!(legacy_only.scopes[0].plugins, legacy.plugins);
        assert_eq!(
            legacy_only.scopes[0].embedded_root.as_ref(),
            Some(&experimental)
        );

        for profile in [
            "enabled=false\nembedded_root='relative123'",
            "enabled=true\nmode='rust-only'\nembedded_root='relative123'",
            "enabled=true\nmode='core-only'\nembedded_root='relative123'",
        ] {
            fs::write(&file, profile).unwrap();
            let off = make();
            assert!(off.embedded_root_refusal.is_none());
            assert!(off.scopes.iter().all(|scope| scope.embedded_root.is_none()));
        }

        for path in [PathBuf::from("relative123"), app.join("SLForge/plugins")] {
            let path = toml::Value::String(path.to_string_lossy().into_owned());
            fs::write(&file, format!("enabled=true\nembedded_root={path}")).unwrap();
            let rejected = make();
            assert!(rejected.settings.enabled);
            assert!(rejected.embedded_root_refusal.is_some());
            assert!(
                rejected
                    .scopes
                    .iter()
                    .all(|scope| scope.embedded_root.is_none())
            );
        }
        fs::remove_dir_all(scratch).unwrap();
    }

    #[test]
    fn greenfield_is_the_only_configurable_managed_host() {
        let config = |s: &str| crate::Config::parse(s, "managed-backend");
        let configured = config("[slforge]\nenabled=true").unwrap().slforge;
        assert_eq!(
            configured.host.file_name().unwrap(),
            "SLForge.Host.Game.dll"
        );
        assert!(!SlForgeSettings::default().enabled);
        for removed in ["named", "greenfield"] {
            assert!(config(&format!("[slforge]\nmanaged_backend='{removed}'")).is_err());
        }
    }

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
    fn a_relative_app_folder_gives_absolute_scopes() {
        let app = PathBuf::from(format!("slforge-relative-{}", std::process::id()));
        fs::create_dir_all(app.join("SLForge")).unwrap();
        fs::write(
            app.join("SLForge/slforge.toml"),
            "enabled = true\nhost = 'runtime/host.dll'\n",
        )
        .unwrap();
        let settings = SlForgeSettings::default();
        let installed = Installation::prepare(&app, 7777, &settings, &HashSet::new());
        fs::remove_dir_all(&app).unwrap();
        let installed = installed.unwrap();
        assert!(installed.settings.host.is_absolute());
        for scope in &installed.scopes {
            for path in [&scope.plugins, &scope.configs, &scope.data] {
                assert!(path.is_absolute(), "{}", path.display());
            }
            assert!(scope.dependencies.iter().all(|path| path.is_absolute()));
        }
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
        assert_eq!(first.settings.dotnet_root, None);
        let config = root.join("slforge.toml");
        let contents = "enabled = true\nhost = 'runtime/host.dll'\ndotnet_root = 'dotnet'\n";
        fs::write(&config, contents).unwrap();
        let legacy_keys = HashSet::from(["slforge.plugins".to_string()]);
        let second = Installation::prepare(&app, 7778, &settings, &legacy_keys).unwrap();
        assert_eq!(fs::read_to_string(config).unwrap(), contents);
        assert!(second.settings.enabled);
        assert_eq!(second.settings.host, root.join("runtime/host.dll"));
        assert_eq!(second.settings.dotnet_root, Some(root.join("dotnet")));
        let legacy =
            crate::Config::parse("[slforge]\ndotnet_root='package/dotnet'\n", "private-root")
                .unwrap()
                .slforge;
        let keys = HashSet::from(["slforge.dotnet_root".to_string()]);
        let locked = Installation::prepare(&app, 7778, &legacy, &keys).unwrap();
        assert_eq!(
            locked.settings.dotnet_root,
            Some(PathBuf::from("package/dotnet"))
        );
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
