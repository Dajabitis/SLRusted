//! Owner-thread logical objects, not network identities or a second physics world.
//! Handles are process-unique and resolve only inside their owning live scope.
//! No managed pointers are stored by the native registry.
mod pose;
mod service;
#[cfg(test)]
mod tests;

pub use pose::Pose;
pub use service::{SceneModule, invoke, retire_caller};

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};

const MAX_OBJECTS: usize = 4096;
const MAX_COMPONENTS: usize = 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Stale,
    InvalidName,
    InvalidTransform,
    Cycle,
    Limit,
    Callback,
    InvalidStep,
}
pub type Result<T = ()> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct SceneObject(i64);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ComponentId(i64);

fn key() -> Result<i64> {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
        .map_err(|_| Error::Limit)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Awake,
    Enable,
    Update(f32),
    Disable,
    Destroy,
}

/// An owner borrow expires when the callback returns. Destroy requests are
/// processed after the callback, not recursively while its receiver is borrowed.
pub struct Context<'a, O> {
    pub owner: &'a mut O,
    pub object: SceneObject,
    pub component: ComponentId,
    pub world: Pose,
    destroying: bool,
}
impl<O> Context<'_, O> {
    pub fn destroy(&mut self) {
        self.destroying = true;
    }
}

pub trait Component<O>: Any {
    fn on_phase(&mut self, phase: Phase, ctx: &mut Context<'_, O>) -> Result;
    fn wants_update(&self) -> bool {
        false
    }
}

#[derive(Debug)]
pub struct Node {
    name: String,
    local: Pose,
    world: Pose,
    parent: Option<SceneObject>,
    children: Vec<SceneObject>,
    components: Vec<ComponentId>,
    active_self: bool,
    active: bool,
}
impl Node {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn parent(&self) -> Option<SceneObject> {
        self.parent
    }
    pub fn children(&self) -> &[SceneObject] {
        &self.children
    }
    pub fn local(&self) -> Pose {
        self.local
    }
    pub fn world(&self) -> Pose {
        self.world
    }
    pub fn active_self(&self) -> bool {
        self.active_self
    }
    pub fn active_in_hierarchy(&self) -> bool {
        self.active
    }
}

struct Slot<O> {
    object: SceneObject,
    enabled: bool,
    live: bool,
    updates: bool,
    value: Box<dyn Component<O>>,
}

/// One per owner/world generation; restart or unload retires the scope.
/// O is borrowed anew for operations, never a stored pointer to the game.
pub struct Scene<O> {
    nodes: BTreeMap<SceneObject, Node>,
    slots: BTreeMap<ComponentId, Slot<O>>,
    active: BTreeSet<ComponentId>,
    cursor: ComponentId,
    retired: bool,
    owner_thread: PhantomData<Rc<()>>,
}

impl<O> Default for Scene<O> {
    fn default() -> Self {
        Self {
            nodes: BTreeMap::new(),
            slots: BTreeMap::new(),
            active: BTreeSet::new(),
            cursor: ComponentId(0),
            retired: false,
            owner_thread: PhantomData,
        }
    }
}

impl<O: 'static> Scene<O> {
    pub fn create(&mut self, name: &str) -> Result<SceneObject> {
        if self.retired {
            return Err(Error::Stale);
        }
        if self.nodes.len() >= MAX_OBJECTS {
            return Err(Error::Limit);
        }
        if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
            return Err(Error::InvalidName);
        }
        let id = SceneObject(key()?);
        self.nodes.insert(
            id,
            Node {
                name: name.into(),
                local: Pose::default(),
                world: Pose::default(),
                parent: None,
                children: vec![],
                components: vec![],
                active_self: true,
                active: true,
            },
        );
        Ok(id)
    }
    pub fn node(&self, id: SceneObject) -> Result<&Node> {
        self.nodes.get(&id).ok_or(Error::Stale)
    }
    pub fn set_local(&mut self, id: SceneObject, pose: Pose) -> Result {
        let node = self.node(id)?;
        let changes = self.plan(id, node.parent, pose.validate()?, node.active_self)?;
        self.commit(changes);
        Ok(())
    }
    pub fn set_world(&mut self, id: SceneObject, pose: Pose) -> Result {
        let parent = self.node(id)?.parent;
        let local = self.relative(parent, pose.validate()?)?;
        self.set_local(id, local)
    }
    fn relative(&self, parent: Option<SceneObject>, pose: Pose) -> Result<Pose> {
        match parent {
            Some(p) => self.node(p)?.world.relative(pose),
            None => Ok(pose),
        }
    }
    pub fn set_parent(
        &mut self,
        owner: &mut O,
        id: SceneObject,
        parent: Option<SceneObject>,
        keep_world: bool,
    ) -> Result {
        let node = self.node(id)?;
        let mut ancestor = parent;
        while let Some(p) = ancestor {
            if p == id {
                return Err(Error::Cycle);
            }
            ancestor = self.node(p)?.parent;
        }
        let local = if keep_world {
            self.relative(parent, node.world)?
        } else {
            node.local
        };
        let changes = self.plan(id, parent, local, node.active_self)?;
        if let Some(old) = node.parent {
            self.nodes
                .get_mut(&old)
                .expect("live parent")
                .children
                .retain(|&x| x != id);
        }
        if let Some(p) = parent {
            self.nodes
                .get_mut(&p)
                .expect("verified parent")
                .children
                .push(id);
        }
        self.nodes.get_mut(&id).expect("verified node").parent = parent;
        let toggles = self.commit(changes);
        self.notify(owner, toggles)
    }
    pub fn set_active(&mut self, owner: &mut O, id: SceneObject, active: bool) -> Result {
        let n = self.node(id)?;
        if n.active_self == active {
            return Ok(());
        }
        let changes = self.plan(id, n.parent, n.local, active)?;
        self.nodes.get_mut(&id).expect("verified node").active_self = active;
        let toggles = self.commit(changes);
        self.notify(owner, toggles)
    }
    /// Validate the complete touched subtree before committing even one edit.
    /// No tick-time full graph walk. Parent-before-child, insertion-order DFS.
    fn plan(
        &self,
        id: SceneObject,
        parent: Option<SceneObject>,
        local: Pose,
        active: bool,
    ) -> Result<Vec<Change>> {
        let (world, enabled) = match parent {
            Some(p) => {
                let n = self.node(p)?;
                (n.world.compose(local)?, n.active && active)
            }
            None => (local, active),
        };
        let mut stack = vec![Change {
            id,
            local,
            world,
            enabled,
        }];
        let mut changes = vec![];
        while let Some(change) = stack.pop() {
            for &child in self.node(change.id)?.children.iter().rev() {
                let n = self.node(child)?;
                stack.push(Change {
                    id: child,
                    local: n.local,
                    world: change.world.compose(n.local)?,
                    enabled: change.enabled && n.active_self,
                });
            }
            changes.push(change);
        }
        Ok(changes)
    }
    fn commit(&mut self, changes: Vec<Change>) -> Vec<ComponentId> {
        let mut toggles = vec![];
        for change in changes {
            let n = self.nodes.get_mut(&change.id).expect("validated subtree");
            n.local = change.local;
            n.world = change.world;
            if n.active != change.enabled {
                n.active = change.enabled;
                toggles.extend_from_slice(&n.components);
            }
        }
        toggles
    }

    pub fn add<C: Component<O>>(
        &mut self,
        owner: &mut O,
        object: SceneObject,
        value: C,
    ) -> Result<ComponentId> {
        self.node(object)?;
        if self.slots.len() >= MAX_COMPONENTS {
            return Err(Error::Limit);
        }
        let updates =
            catch_unwind(AssertUnwindSafe(|| value.wants_update())).map_err(|_| Error::Callback)?;
        let id = ComponentId(key()?);
        self.slots.insert(
            id,
            Slot {
                object,
                enabled: true,
                live: false,
                updates,
                value: Box::new(value),
            },
        );
        self.nodes
            .get_mut(&object)
            .expect("verified node")
            .components
            .push(id);
        self.run(owner, id, Phase::Awake)?;
        self.refresh(owner, id)?;
        self.slots
            .contains_key(&id)
            .then_some(id)
            .ok_or(Error::Stale)
    }
    pub fn get<C: Component<O>>(&self, id: ComponentId) -> Option<&C> {
        let value: &dyn Any = self.slots.get(&id)?.value.as_ref();
        value.downcast_ref()
    }
    pub fn components<C: Component<O>>(
        &self,
        object: SceneObject,
    ) -> Result<impl Iterator<Item = (ComponentId, &C)>> {
        Ok(self
            .node(object)?
            .components
            .iter()
            .filter_map(|&id| self.get::<C>(id).map(|c| (id, c))))
    }
    pub fn first<C: Component<O>>(&self, object: SceneObject) -> Result<Option<&C>> {
        Ok(self.components::<C>(object)?.next().map(|(_, c)| c))
    }
    pub fn has<C: Component<O>>(&self, object: SceneObject) -> Result<bool> {
        Ok(self.first::<C>(object)?.is_some())
    }
    pub fn set_enabled(&mut self, owner: &mut O, id: ComponentId, enabled: bool) -> Result {
        self.slots.get_mut(&id).ok_or(Error::Stale)?.enabled = enabled;
        self.refresh(owner, id)
    }
    fn refresh(&mut self, owner: &mut O, id: ComponentId) -> Result {
        let slot = self.slots.get_mut(&id).ok_or(Error::Stale)?;
        let live = slot.enabled && self.nodes[&slot.object].active;
        if slot.live == live {
            return Ok(());
        }
        slot.live = live;
        if live && slot.updates {
            self.active.insert(id);
        } else {
            self.active.remove(&id);
        }
        self.run(owner, id, if live { Phase::Enable } else { Phase::Disable })
    }
    fn notify(&mut self, owner: &mut O, ids: Vec<ComponentId>) -> Result {
        let mut result = Ok(());
        for id in ids {
            if self.slots.contains_key(&id) {
                result = result.and(self.refresh(owner, id));
            }
        }
        result
    }
    fn invoke(&mut self, owner: &mut O, id: ComponentId, phase: Phase) -> Result<bool> {
        let slot = self.slots.get_mut(&id).ok_or(Error::Stale)?;
        let mut cx = Context {
            owner,
            object: slot.object,
            component: id,
            world: self.nodes[&slot.object].world,
            destroying: false,
        };
        catch_unwind(AssertUnwindSafe(|| slot.value.on_phase(phase, &mut cx)))
            .map_err(|_| Error::Callback)??;
        Ok(cx.destroying)
    }
    fn run(&mut self, owner: &mut O, id: ComponentId, phase: Phase) -> Result {
        match self.invoke(owner, id, phase) {
            Ok(false) => Ok(()),
            Ok(true) => self.destroy(owner, self.slots[&id].object),
            Err(error) => {
                let _ = self.remove(owner, id);
                Err(error)
            }
        }
    }
    pub fn remove(&mut self, owner: &mut O, id: ComponentId) -> Result {
        let slot = self.slots.get(&id).ok_or(Error::Stale)?;
        let object = slot.object;
        self.active.remove(&id);
        let mut result = Ok(());
        if slot.live {
            result = self.invoke(owner, id, Phase::Disable).map(|_| ());
        }
        result = result.and(self.invoke(owner, id, Phase::Destroy).map(|_| ()));
        self.slots.remove(&id);
        self.nodes
            .get_mut(&object)
            .expect("owner exists")
            .components
            .retain(|&v| v != id);
        result
    }
    pub fn destroy(&mut self, owner: &mut O, id: SceneObject) -> Result {
        let parent = self.node(id)?.parent;
        if let Some(p) = parent {
            self.nodes
                .get_mut(&p)
                .expect("live parent")
                .children
                .retain(|&x| x != id);
        }
        let mut stack = vec![(id, false)];
        let mut result = Ok(());
        while let Some((key, visited)) = stack.pop() {
            if !visited {
                stack.push((key, true));
                stack.extend(
                    self.nodes[&key]
                        .children
                        .iter()
                        .rev()
                        .map(|&id| (id, false)),
                );
                continue;
            }
            for component in self.nodes[&key].components.clone() {
                result = result.and(self.remove(owner, component));
            }
            self.nodes.remove(&key);
        }
        result
    }
    pub fn retire(&mut self, owner: &mut O) -> Result {
        self.retired = true;
        let roots: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|(&k, n)| n.parent.is_none().then_some(k))
            .collect();
        let mut result = Ok(());
        for root in roots {
            result = result.and(self.destroy(owner, root));
        }
        result
    }
    /// A bounded owner-scheduler phase. No inactive or uninterested slot is visited.
    pub fn advance(&mut self, owner: &mut O, delta: f32, budget: usize) -> Result<usize> {
        use std::ops::Bound::{Excluded, Unbounded};
        if self.retired {
            return Err(Error::Stale);
        }
        if !delta.is_finite() || delta <= 0. || budget > MAX_COMPONENTS {
            return Err(Error::InvalidStep);
        }
        let ids: Vec<_> = self
            .active
            .range((Excluded(self.cursor), Unbounded))
            .chain(self.active.range(..=self.cursor))
            .take(budget)
            .copied()
            .collect();
        let mut result = Ok(());
        let mut count = 0;
        for id in ids {
            if !self.active.contains(&id) {
                continue;
            }
            self.cursor = id;
            result = result.and(self.run(owner, id, Phase::Update(delta)));
            count += 1;
        }
        result.map(|_| count)
    }
}
struct Change {
    id: SceneObject,
    local: Pose,
    world: Pose,
    enabled: bool,
}
