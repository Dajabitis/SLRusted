//! Optional V1 methods only. Each return batch describes one synchronous
//! transition; these are not subscriptions to the strict service-event lane.
use super::{Component, ComponentId, Context, Error, Phase, Pose, Scene, SceneObject};
use crate::managed_v1::{NegotiatedServices, Reply};
use crate::{GameApp, GameModule, ModuleContext, Service, ServiceError, abi};
use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

const ID: &str = "slforge.scene.lifecycle";
pub struct SceneModule;
impl GameModule for SceneModule {
    fn id(&self) -> &str {
        ID
    }
    fn version(&self) -> u32 {
        1
    }
    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        let contract =
            serde_json::from_str(include_str!("contract.json")).map_err(|e| e.to_string())?;
        cx.register_service(contract, Scenes::default())
    }
}

type Signals = Vec<(ComponentId, Phase)>;
struct Managed {
    updates: bool,
}
impl Component<Signals> for Managed {
    fn on_phase(&mut self, phase: Phase, ctx: &mut Context<'_, Signals>) -> super::Result {
        ctx.owner.push((ctx.component, phase));
        Ok(())
    }
    fn wants_update(&self) -> bool {
        self.updates
    }
}

#[derive(Default)]
struct Scenes {
    caller: Option<u64>,
    scopes: BTreeMap<u64, Scene<Signals>>,
}

/// Trusted host boundary. Wrap only a V1 dispatch: NegotiatedServices::invoke
/// checks the epoch, provider and binding *before* any call reaches Scenes.
/// No scene method accepts a caller identity, even via the legacy dispatch.
pub fn invoke(
    negotiated: &mut NegotiatedServices,
    app: &mut GameApp,
    epoch: u64,
    binding: u64,
    request: u64,
    input: &[u8],
    capacity: usize,
) -> Result<Reply, ServiceError> {
    let mut dispatch =
        |app: &mut GameApp| negotiated.invoke(app, epoch, binding, request, input, capacity);
    let Some(s) = app.service_mut::<Scenes>(ID) else {
        return dispatch(app);
    };
    let previous = s.caller.replace(epoch);
    let result = catch_unwind(AssertUnwindSafe(|| dispatch(app)));
    if let Some(s) = app.service_mut::<Scenes>(ID) {
        s.caller = previous;
    }
    match result {
        Ok(v) => v,
        Err(e) => resume_unwind(e),
    }
}

/// Idempotent backstop for failed managed teardown. A regular retirement
/// first returns the lifecycle notifications via the retire method.
pub fn retire_caller(app: &mut GameApp, epoch: u64) {
    if let Some(s) = app.service_mut::<Scenes>(ID) {
        s.scopes.remove(&epoch);
    }
}

fn read_pose(r: &mut abi::Reader<'_>) -> Result<Pose, ServiceError> {
    Ok(Pose {
        position: [r.f32()?, r.f32()?, r.f32()?],
        rotation: [r.f32()?, r.f32()?, r.f32()?, r.f32()?],
        scale: [r.f32()?, r.f32()?, r.f32()?],
    })
}
fn write_pose(out: &mut abi::Writer, p: Pose) {
    for value in p.position.into_iter().chain(p.rotation).chain(p.scale) {
        out.f32(value);
    }
}

impl From<Error> for ServiceError {
    fn from(error: Error) -> Self {
        Self::new(
            match error {
                Error::Stale => "stale_scene_handle",
                Error::Limit => "scope_limit",
                Error::Callback => "callback_failed",
                Error::Cycle => "parent_cycle",
                _ => "invalid_argument",
            },
            &format!("scene: {error:?}"),
        )
    }
}
impl Service for Scenes {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn call(&mut self, method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError> {
        let caller = self.caller.filter(|&e| e != 0).ok_or_else(|| {
            ServiceError::new("stale_epoch", "scene requires negotiated V1 caller")
        })?;
        let mut r = abi::Reader::new(args);
        let mut out = abi::Writer::default();
        let mut signals = Signals::new();
        if method == "retire" {
            r.finish()?;
            if let Some(mut scene) = self.scopes.remove(&caller) {
                scene.retire(&mut signals)?;
            }
        } else if method == "create" {
            let name = r.string()?;
            r.finish()?;
            let id = self.scopes.entry(caller).or_default().create(&name)?;
            out.i64(id.0);
            return Ok(out.into_bytes());
        } else {
            // An empty owner's first explicit scheduler phase is a valid no-op.
            let scene = if method == "advance" {
                self.scopes.entry(caller).or_default()
            } else {
                self.scopes.get_mut(&caller).ok_or(Error::Stale)?
            };
            match method {
                "view" => {
                    let id = SceneObject(r.i64()?);
                    r.finish()?;
                    let n = scene.node(id)?;
                    out.string(n.name())?;
                    out.i64(n.parent().map_or(0, |p| p.0));
                    out.bool(n.active_self());
                    out.bool(n.active_in_hierarchy());
                    write_pose(&mut out, n.local());
                    write_pose(&mut out, n.world());
                    return Ok(out.into_bytes());
                }
                "children" => {
                    let id = SceneObject(r.i64()?);
                    r.finish()?;
                    let children = scene.node(id)?.children();
                    out.u32(children.len() as u32);
                    for child in children {
                        out.i64(child.0)
                    }
                    return Ok(out.into_bytes());
                }
                "pose" => {
                    let id = SceneObject(r.i64()?);
                    let local = r.bool()?;
                    let value = read_pose(&mut r)?;
                    r.finish()?;
                    if local {
                        scene.set_local(id, value)?;
                    } else {
                        scene.set_world(id, value)?;
                    }
                    out.bool(true);
                    return Ok(out.into_bytes());
                }
                "reparent" => {
                    let id = SceneObject(r.i64()?);
                    let parent = r.i64()?;
                    let preserve = r.bool()?;
                    r.finish()?;
                    scene.set_parent(
                        &mut signals,
                        id,
                        (parent != 0).then_some(SceneObject(parent)),
                        preserve,
                    )?;
                }
                "active" => {
                    let id = SceneObject(r.i64()?);
                    let value = r.bool()?;
                    r.finish()?;
                    scene.set_active(&mut signals, id, value)?;
                }
                "attach" => {
                    let id = SceneObject(r.i64()?);
                    let updates = r.bool()?;
                    r.finish()?;
                    scene.add(&mut signals, id, Managed { updates })?;
                }
                "enable" => {
                    let id = ComponentId(r.i64()?);
                    let enabled = r.bool()?;
                    r.finish()?;
                    scene.set_enabled(&mut signals, id, enabled)?;
                }
                "remove" => {
                    let id = ComponentId(r.i64()?);
                    r.finish()?;
                    scene.remove(&mut signals, id)?;
                }
                "destroy" => {
                    let id = SceneObject(r.i64()?);
                    r.finish()?;
                    scene.destroy(&mut signals, id)?;
                }
                "advance" => {
                    let dt = r.f32()?;
                    let budget = r.i32()?;
                    r.finish()?;
                    scene.advance(
                        &mut signals,
                        dt,
                        budget.try_into().map_err(|_| Error::InvalidStep)?,
                    )?;
                }
                _ => return Err(ServiceError::new("not_found", "unknown scene method")),
            }
        }
        // At most two transitions per component, below the 1 MiB V1 bound.
        out.u32(signals.len() as u32);
        for (id, phase) in signals {
            out.i64(id.0);
            out.i32(match phase {
                Phase::Awake => 0,
                Phase::Enable => 1,
                Phase::Update(_) => 2,
                Phase::Disable => 3,
                Phase::Destroy => 4,
            });
        }
        Ok(out.into_bytes())
    }
}
