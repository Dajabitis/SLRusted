//! Exact case and installed SDK2 manifest custody shared by the two 632 stock fixtures.
use super::*;
use sl_config::slforge::ManagedBackend;

pub(super) const GATE: &str = "SLFORGE_PRIVATE_CASSIE_RADIO_POST";

pub(super) struct CassieRadioCase {
    pub(super) name: String,
    pub(super) backend: ManagedBackend,
    pub(super) deliver: bool,
    pub(super) retire_before_stimulus: bool,
}

impl CassieRadioCase {
    pub(super) fn read(
        selector: &str, id: &str, assembly: &str, active_type: &str, idle_type: &str,
    ) -> Self {
        let name = std::env::var(selector).expect("explicit fresh installed case");
        let (backend, deliver, install_active, gate, retire_before_stimulus) = match name.as_str() {
            "active" => (ManagedBackend::Named, true, true, None, false),
            "idle" => (ManagedBackend::Named, false, false, None, false),
            "off" => (ManagedBackend::Named, false, true, None, true),
            "green" => (ManagedBackend::Greenfield, true, true, Some("1"), false),
            "green-idle" => (ManagedBackend::Greenfield, false, false, Some("1"), false),
            "green-off" => (ManagedBackend::Greenfield, false, true, None, false),
            _ => panic!("unsupported 632 stock fixture case {name}"),
        };
        assert_eq!(
            std::env::var_os(GATE).as_deref(),
            gate.map(std::ffi::OsStr::new),
            "only live Greenfield enabled arms may request the new cohort",
        );
        assert_manifest(id, assembly, if install_active { active_type } else { idle_type });
        Self { name, backend, deliver, retire_before_stimulus }
    }
}

pub(super) fn assert_manifest(id: &str, assembly: &str, entry: &str) -> PathBuf {
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap());
    assert!(root.is_absolute() && root.is_dir(), "absolute isolated scope");
    let plugin_dir = root.join("plugins").join(id);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(plugin_dir.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(manifest["id"].as_str(), Some(id));
    assert_eq!(manifest["apiVersion"].as_u64(), Some(2));
    assert_eq!(manifest["entryAssembly"].as_str(), Some(assembly));
    assert_eq!(manifest["entryType"].as_str(), Some(entry));
    assert!(plugin_dir.join(assembly).is_file(), "exact fixture assembly must be installed");
    root
}
