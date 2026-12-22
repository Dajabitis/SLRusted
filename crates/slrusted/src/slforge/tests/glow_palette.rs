//! Test-only provider: pure finite RGBA conversion, no game state or transport.
use super::*;
use sl_config::slforge::Mode;
use slforge_modules::{Contract, CounterModule, GameModule, ModuleContext, Service, ServiceError};
use std::any::Any;

const ID: &str = "test.slforge.cosmetic.glow-color";
const METHOD: &str = "to_glow_color";

struct GlowPalette;

impl GameModule for GlowPalette {
    fn id(&self) -> &str {
        ID
    }
    fn version(&self) -> u32 {
        1
    }
    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        let contract: Contract = serde_json::from_str(include_str!(
            "../../../../../slforge/tests/glow-palette-fixture/contract.json"
        ))
        .map_err(|error| error.to_string())?;
        if contract.service_id != ID || contract.version != 1 || !contract.events.is_empty() {
            return Err("invalid glow palette fixture identity".into());
        }
        cx.register_service(contract, GlowPaletteService::default())
    }
}

#[derive(Default)]
struct GlowPaletteService {
    calls: usize,
}

impl Service for GlowPaletteService {
    fn call(&mut self, method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError> {
        if method != METHOD {
            return Err(ServiceError::new(
                "not_found",
                "unknown glow palette method",
            ));
        }
        let mut reader = abi::Reader::new(args);
        let mut rgba = [reader.f32()?, reader.f32()?, reader.f32()?, reader.f32()?];
        reader.finish()?;
        if rgba.iter().any(|channel| !channel.is_finite()) {
            return Err(ServiceError::new("invalid_argument", "RGBA must be finite"));
        }
        // Prefabs.ToGlowColor: strict upper threshold on RGB, no clamp or RGB rewrite.
        if rgba[..3].iter().any(|&channel| channel > 1.0) {
            rgba[3] = 0.1;
        }
        let mut output = abi::Writer::default();
        for channel in rgba {
            output.f32(channel);
        }
        self.calls += 1;
        Ok(output.into_bytes())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[test]
fn rejects_nonfinite_or_malformed_color_without_counting_a_call() {
    let mut service = GlowPaletteService::default();
    for nonfinite in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut args = abi::Writer::default();
        for channel in [0.0, 0.0, 0.0, nonfinite] {
            args.f32(channel);
        }
        assert_eq!(
            service.call(METHOD, args.bytes()).unwrap_err().code,
            "invalid_argument"
        );
    }
    for bad in [&[0; 15][..], &[0; 17][..]] {
        assert_eq!(
            service.call(METHOD, bad).unwrap_err().code,
            "invalid_argument"
        );
    }
    assert_eq!(service.calls, 0);
}

#[test]
#[ignore = "requires the local .NET 8 glow palette plugin and generated wrapper"]
fn embedded_glow_palette_reaches_rust_from_negotiated_csharp() {
    let _guard = lock(&TEST_RUNTIME_LOCK);
    let path =
        |name| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("missing {name}")));
    let root = path("SLFORGE_GLOW_PALETTE_FIXTURE");
    assert!(
        root.is_absolute() && root.is_dir(),
        "fixture root must be a local directory"
    );
    let plugins = root.join("plugins");
    assert!(plugins.join("GlowPaletteProbe/plugin.json").is_file());
    let data = root.join("data");
    let evidence = data.join("GlowPaletteProbe/glow-palette.tsv");
    assert!(!evidence.exists(), "use a fresh evidence directory");
    let settings = SlForgeSettings {
        managed_backend: sl_config::slforge::ManagedBackend::Named,
        enabled: true,
        mode: Mode::Hybrid,
        host: path("SLFORGE_GLOW_PALETTE_HOST"),
        nethost: path("SLFORGE_NETHOST"),
        plugins: plugins.clone(),
    };
    let scope = ManagedScope {
        plugins,
        dependencies: Vec::new(),
        configs: root.join("configs"),
        data,
        embedded_root: None,
    };
    // This constructs only an in-memory server/event bus, not a driver or socket.
    let mut server = MirrorServer::new(Default::default());
    let mut runtime = Runtime::start_with_modules(
        &settings,
        vec![scope],
        &mut server,
        &[&CounterModule, &GlowPalette],
    )
    .expect("embedded local CoreCLR runtime must start");
    assert!(runtime.host.as_ref().is_some_and(|host| host.is_active()));

    let evidence =
        std::fs::read_to_string(evidence).expect("the real plugin did not write its receipt");
    let mut lines = evidence.lines();
    assert_eq!(lines.next(), Some("schema_mismatch"));
    // The .NET probe records the original C# calculation and the Rust reply
    // independently. Pin both to the expected bit patterns, not just equality.
    let cases = [
        (
            "at-one",
            "3f800000,3e800000,c0000000,80000000",
            "3f800000,3e800000,c0000000,80000000",
        ),
        (
            "below-one",
            "3f7fffff,80000000,00000000,40000000",
            "3f7fffff,80000000,00000000,40000000",
        ),
        (
            "red-over",
            "3f800001,80000000,c0000000,80000000",
            "3f800001,80000000,c0000000,3dcccccd",
        ),
        (
            "green-over",
            "80000000,3f800001,bf800000,3fc00000",
            "80000000,3f800001,bf800000,3dcccccd",
        ),
        (
            "blue-over",
            "00000000,3f800000,3f800001,be800000",
            "00000000,3f800000,3f800001,3dcccccd",
        ),
        (
            "negatives",
            "c3000000,bf800000,bf000000,00000000",
            "c3000000,bf800000,bf000000,00000000",
        ),
    ];
    for (name, input, output) in cases {
        let row: Vec<_> = lines
            .next()
            .expect("missing palette row")
            .split('\t')
            .collect();
        assert_eq!(row, [name, input, output, output]);
    }
    assert!(lines.next().is_none(), "unexpected extra receipt rows");
    assert_eq!(
        runtime
            .service_ctx
            .as_ref()
            .unwrap()
            .borrow_mut()
            .app
            .service_mut::<GlowPaletteService>(ID)
            .unwrap()
            .calls,
        cases.len(),
        "only the six known-good negotiated calls may reach the provider"
    );
    runtime.shutdown_with_bus(server.plugin_events());
    assert!(runtime.shutdown, "embedded shutdown failed");
    println!("{evidence}");
}
