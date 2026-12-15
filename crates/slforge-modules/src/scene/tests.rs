use super::*;
use crate::{Contract, GameApp, GameModule, abi, managed_v1::NegotiatedServices};
use std::path::Path;

#[test]
fn generated_scene_contract_is_current() {
    let contract: Contract = serde_json::from_str(include_str!("contract.json")).unwrap();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../slforge/SLForge.SDK");
    let dst = sdk.join("World/SceneCommands.g.cs");
    let tmp = std::env::temp_dir().join(format!("slforge-scene-export-{}", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    crate::export::generate_negotiated(&contract, &tmp, &sdk.join("SLForge.SDK.csproj")).unwrap();
    let text = std::fs::read_to_string(tmp.join("Generated.cs")).unwrap();
    for file in ["Generated.cs", "Generated.csproj", "contract.json"] {
        std::fs::remove_file(tmp.join(file)).unwrap();
    }
    std::fs::remove_dir(tmp).unwrap();
    if std::env::var_os("SLFORGE_WRITE_SCENE_BINDINGS").as_deref()
        == Some(std::ffi::OsStr::new("1"))
    {
        std::fs::write(&dst, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(dst).unwrap().replace('\r', "") == text,
        "Regenerate with SLFORGE_WRITE_SCENE_BINDINGS=1"
    );
}

#[test]
fn parent_rotation_scale_reparent_cycle_and_atomic_failure() {
    let mut scene = Scene::<()>::default();
    let parent = scene.create("Root").unwrap();
    let child = scene.create("Station").unwrap();
    let leaf = scene.create("Lamp").unwrap();
    scene
        .set_parent(&mut (), child, Some(parent), false)
        .unwrap();
    scene.set_parent(&mut (), leaf, Some(child), false).unwrap();
    scene
        .set_local(
            child,
            Pose {
                position: [1., 0., 0.],
                ..Pose::default()
            },
        )
        .unwrap();
    scene
        .set_world(
            parent,
            Pose {
                position: [10., 1., 0.],
                rotation: [0., 0., 3., 3.],
                scale: [2., 3., 4.],
            },
        )
        .unwrap();
    let before = scene.node(leaf).unwrap().world();
    assert!((before.position[1] - 3.).abs() < 1e-5);
    assert!((before.position[0] - 10.).abs() < 1e-5);
    assert_eq!(before.scale, [2., 3., 4.]);
    assert_eq!(
        scene.set_parent(&mut (), parent, Some(leaf), false),
        Err(Error::Cycle)
    );
    assert_eq!(scene.node(parent).unwrap().parent(), None);
    let invalid = Pose {
        scale: [0.; 3],
        ..Pose::default()
    };
    assert_eq!(
        scene.set_local(child, invalid),
        Err(Error::InvalidTransform)
    );
    assert_eq!(
        scene.set_local(
            child,
            Pose {
                position: [f32::NAN; 3],
                ..before
            }
        ),
        Err(Error::InvalidTransform)
    );
    assert_eq!(
        scene.set_local(
            child,
            Pose {
                rotation: [0.; 4],
                ..before
            }
        ),
        Err(Error::InvalidTransform)
    );
    assert_eq!(
        scene.set_local(
            child,
            Pose {
                scale: [f32::MAX; 3],
                ..before
            }
        ),
        Err(Error::InvalidTransform)
    );
    assert_eq!(scene.node(leaf).unwrap().world(), before);
    scene.set_parent(&mut (), child, None, true).unwrap();
    assert!(scene.node(parent).unwrap().children().is_empty());
    scene
        .set_parent(&mut (), child, Some(parent), true)
        .unwrap();
    assert_eq!(scene.node(parent).unwrap().children(), &[child]);
    assert!((scene.node(child).unwrap().local().position[0] - 1.).abs() < 1e-5);
    assert!((scene.node(leaf).unwrap().world().position[1] - 3.).abs() < 1e-5);
}

type Log = Vec<(u8, Phase)>;
struct Probe(u8);
impl Component<Log> for Probe {
    fn on_phase(&mut self, phase: Phase, cx: &mut Context<'_, Log>) -> Result {
        cx.owner.push((self.0, phase));
        match (self.0, phase) {
            (4, Phase::Awake) => {
                cx.destroy();
                return Err(Error::Callback);
            }
            (5, Phase::Update(_)) => cx.destroy(),
            (6, Phase::Update(_)) => panic!("isolated callback"),
            (7, Phase::Enable) => cx.destroy(),
            _ => {}
        }
        Ok(())
    }
    fn wants_update(&self) -> bool {
        self.0 != 3
    }
}

#[test]
fn typed_instances_inactive_hierarchy_budget_and_child_first_retirement() {
    use Phase::*;
    let mut log = vec![];
    let mut scene = Scene::default();
    let a = scene.create("Root").unwrap();
    let b = scene.create("Station").unwrap();
    scene.set_parent(&mut log, b, Some(a), false).unwrap();
    let first = scene.add(&mut log, b, Probe(1)).unwrap();
    let second = scene.add(&mut log, b, Probe(2)).unwrap();
    scene.add(&mut log, a, Probe(3)).unwrap();
    assert_eq!(scene.first::<Probe>(b).unwrap().unwrap().0, 1);
    assert_eq!(scene.components::<Probe>(b).unwrap().count(), 2);
    assert!(scene.has::<Probe>(a).unwrap());
    assert_eq!(
        log,
        [
            (1, Awake),
            (1, Enable),
            (2, Awake),
            (2, Enable),
            (3, Awake),
            (3, Enable)
        ]
    );
    log.clear();
    assert_eq!(scene.advance(&mut log, 0.1, 1), Ok(1));
    assert_eq!(scene.advance(&mut log, 0.2, 1), Ok(1));
    assert_eq!(log, [(1, Update(0.1)), (2, Update(0.2))]);
    scene.set_enabled(&mut log, first, false).unwrap();
    scene.set_active(&mut log, a, false).unwrap();
    assert!(!scene.node(b).unwrap().active_in_hierarchy());
    assert!(scene.node(b).unwrap().active_self());
    assert_eq!(scene.advance(&mut log, 0.1, 10), Ok(0));
    log.clear();
    scene.set_active(&mut log, a, true).unwrap();
    scene.remove(&mut log, second).unwrap();
    assert_eq!(scene.remove(&mut log, second), Err(Error::Stale));
    scene.retire(&mut log).unwrap();
    scene.retire(&mut log).unwrap();
    assert_eq!(
        log,
        [
            (3, Enable),
            (2, Enable),
            (2, Disable),
            (2, Destroy),
            (1, Destroy),
            (3, Disable),
            (3, Destroy)
        ]
    );
    assert!(scene.get::<Probe>(first).is_none());
    assert_eq!(scene.create("Old generation"), Err(Error::Stale));
    assert_eq!(scene.advance(&mut log, 0.1, 1), Err(Error::Stale));
    let mut next = Scene::<Log>::default();
    let fresh = next.create("Station").unwrap();
    assert_ne!(fresh, b);
    assert!(matches!(next.node(b), Err(Error::Stale)));
    assert_eq!(
        next.set_parent(&mut log, fresh, Some(a), false),
        Err(Error::Stale)
    );
}

#[test]
fn failed_init_callback_panic_and_deferred_destroy_are_local() {
    use Phase::*;
    let mut log = vec![];
    let mut scene = Scene::default();
    let a = scene.create("Init").unwrap();
    let b = scene.create("Update").unwrap();
    let c = scene.create("Survivor").unwrap();
    assert_eq!(scene.add(&mut log, a, Probe(4)), Err(Error::Callback));
    assert_eq!(scene.add(&mut log, a, Probe(7)), Err(Error::Stale));
    assert_eq!(
        log,
        [
            (4, Awake),
            (4, Destroy),
            (7, Awake),
            (7, Enable),
            (7, Disable),
            (7, Destroy)
        ]
    );
    scene.add(&mut log, b, Probe(5)).unwrap();
    scene.add(&mut log, b, Probe(2)).unwrap();
    scene.add(&mut log, c, Probe(6)).unwrap();
    scene.add(&mut log, c, Probe(1)).unwrap();
    log.clear();
    assert_eq!(scene.advance(&mut log, 0.1, 10), Err(Error::Callback));
    assert_eq!(
        log,
        [
            (5, Update(0.1)),
            (5, Disable),
            (5, Destroy),
            (2, Disable),
            (2, Destroy),
            (6, Update(0.1)),
            (6, Disable),
            (6, Destroy),
            (1, Update(0.1))
        ]
    );
    assert_eq!(scene.advance(&mut log, 0.1, 10), Ok(1));
    assert_eq!(
        scene.advance(&mut log, f32::NAN, 10),
        Err(Error::InvalidStep)
    );
}

fn frame(method: &str, args: &[u8]) -> Vec<u8> {
    let mut w = abi::Writer::default();
    w.string(method).unwrap();
    w.bytes_mut_extend(args);
    w.into_bytes()
}
#[test]
fn negotiated_identity_cannot_be_forged_by_legacy_stale_or_other_scope() {
    let mut app = GameApp::default();
    app.register_module(&SceneModule).unwrap();
    let contract = &app.contracts()[0];
    let mut bind = abi::Writer::default();
    bind.string(SceneModule.id()).unwrap();
    bind.u32(1);
    bind.bytes_mut_extend(&contract.fingerprint().unwrap().0);
    let mut host = NegotiatedServices::default();
    let a = host.open_epoch().unwrap();
    let b = host.open_epoch().unwrap();
    let x = host.bind(&app, a, bind.bytes()).unwrap();
    let y = host.bind(&app, b, bind.bytes()).unwrap();
    let args = frame("Station", &[]);
    let create = frame("create", &args);
    assert_eq!(
        app.call(SceneModule.id(), 1, "create", &args)
            .unwrap_err()
            .code,
        "stale_epoch"
    );
    assert_eq!(
        invoke(&mut host, &mut app, b, x, 1, &create, 100)
            .unwrap_err()
            .code,
        "stale_binding"
    );
    let id = invoke(&mut host, &mut app, a, x, 1, &create, 100)
        .unwrap()
        .bytes;
    assert_eq!(id.len(), 8);
    let view = frame("view", &id);
    assert_eq!(
        invoke(&mut host, &mut app, b, y, 1, &create, 100)
            .unwrap()
            .status,
        0
    );
    assert_eq!(
        invoke(&mut host, &mut app, b, y, 2, &view, 100)
            .unwrap()
            .status,
        1
    );
    assert_eq!(
        invoke(&mut host, &mut app, a, x, 2, &view, 200)
            .unwrap()
            .status,
        0
    );
    assert_eq!(
        app.call(SceneModule.id(), 1, "view", &id).unwrap_err().code,
        "stale_epoch"
    );
    retire_caller(&mut app, a);
    assert_eq!(
        invoke(&mut host, &mut app, a, x, 3, &view, 100)
            .unwrap()
            .status,
        1
    );
    host.close_epoch(a);
    assert_eq!(
        invoke(&mut host, &mut app, a, x, 4, &create, 100)
            .unwrap_err()
            .code,
        "stale_epoch"
    );
    assert_eq!(
        invoke(&mut host, &mut app, b, y, 3, &create, 100)
            .unwrap()
            .status,
        0
    );
}
