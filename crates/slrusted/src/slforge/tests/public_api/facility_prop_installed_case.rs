//! Exact SDK2 manifest and active/idle/flag-off mapping for the two stock facility props.
use super::*;
use sl_config::slforge::ManagedBackend;

pub(super) const GATE: &str = "SLFORGE_PRIVATE_FACILITY_PROPS_POST";

pub(super) struct FacilityPropCase {
    pub(super) name: String,
    pub(super) backend: ManagedBackend,
    pub(super) deliver: bool,
    pub(super) retire_before_stimulus: bool,
}

impl FacilityPropCase {
    pub(super) fn read(
        selector: &str, id: &str, assembly: &str, active: &str, idle: &str, disposed: Option<&str>,
    ) -> Self {
        let name = std::env::var(selector).expect("explicit fresh installed case");
        let (backend, deliver, entry, gate, retire_before_stimulus) = match name.as_str() {
            "active" => (ManagedBackend::Named, true, active, None, false),
            "idle" => (ManagedBackend::Named, false, idle, None, false),
            "off" => (ManagedBackend::Named, false, disposed.unwrap_or(active), None, disposed.is_none()),
            "green" => (ManagedBackend::Greenfield, true, active, Some("1"), false),
            "green-idle" => (ManagedBackend::Greenfield, false, idle, Some("1"), false),
            "green-off" => (ManagedBackend::Greenfield, false, active, None, false),
            _ => panic!("unsupported 664 stock fixture case {name}"),
        };
        assert_eq!(
            std::env::var_os(GATE).as_deref(),
            gate.map(std::ffi::OsStr::new),
            "exact advertised flag for live Greenfield and OFF controls",
        );
        assert_manifest(id, assembly, entry);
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
    assert!(plugin_dir.join(assembly).is_file(), "fixture assembly must be installed");
    root
}
