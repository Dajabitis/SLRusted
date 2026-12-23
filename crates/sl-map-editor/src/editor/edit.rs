//! Editing: each user's selection, undo history, clipboard, grid and quick edit.

use std::collections::VecDeque;

use rand::Rng;

use super::fields::{self, Field, STEP_NAMES};
use super::live::Live;
use super::notes::Notes;
use super::rooms::{OUTSIDE, RoomFrame, frames};
use super::{LoadedMap, MapEditor, UNTITLED, User};
use crate::files::library::checked;
use crate::files::map::{self, Anchor, CREATABLE, SECTIONS, vector_text};
use crate::files::values;
use crate::files::yaml::Yaml;
use crate::math::transform::Transform;
use crate::math::{Vec3, add, conjugate, rotate};

const MAX_UNDO: usize = 50;
const GRID_SIZES: [f32; 5] = [0.05, 0.1, 0.25, 0.5, 1.0];
/// How close a look has to pass to an indicator to aim at it.
const INDICATOR_RADIUS: f32 = 0.2;

/// What a player looks at.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
    pub toy: u32,
    /// The index of the room containing the point.
    pub room: Option<usize>,
}

/// Where a player is and looks.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub origin: Vec3,
    /// A unit vector.
    pub forward: Vec3,
    pub position: Vec3,
    pub room: Option<usize>,
    pub hit: Option<Surface>,
}

/// An object as its map file has it.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    section: String,
    entry: Yaml,
}

#[derive(Clone, Debug)]
struct Change {
    map: String,
    id: String,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
    what: &'static str,
    /// Changes in a row with the same key are one step.
    merge: Option<&'static str>,
}

#[derive(Debug)]
struct Grab {
    id: String,
    before: Snapshot,
    distance: f32,
    /// The object's place relative to the point looked at.
    offset: Vec3,
}

#[derive(Debug)]
pub struct UserState {
    selected: Option<String>,
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    clipboard: Option<(Snapshot, String, String)>,
    pub snap: bool,
    pub grid: f32,
    pub align: bool,
    field: &'static str,
    pub step: usize,
    grab: Option<Grab>,
    pub toast: Option<(String, f64)>,
}

impl Default for UserState {
    fn default() -> Self {
        Self {
            selected: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            clipboard: None,
            snap: false,
            grid: 0.25,
            align: false,
            field: "",
            step: 1,
            grab: None,
            toast: None,
        }
    }
}

/// `mp position|rotation|scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Position,
    Rotation,
    Scale,
}

impl Part {
    fn key(self) -> &'static str {
        match self {
            Self::Position => "position",
            Self::Rotation => "rotation",
            Self::Scale => "scale",
        }
    }

    fn default(self) -> Vec3 {
        [if self == Self::Scale { 1.0 } else { 0.0 }; 3]
    }
}

const NO_SELECTION: &str = "You haven't selected any object!";

fn vector_of(entry: &Yaml, part: Part) -> Vec3 {
    entry
        .get(part.key())
        .and_then(Yaml::text)
        .and_then(values::vector)
        .unwrap_or_else(|| part.default())
}

/// The axis a direction follows most.
fn dominant_axis(v: Vec3) -> usize {
    let [x, y, z] = v.map(f32::abs);
    if x >= y && x >= z {
        0
    } else if y >= z {
        1
    } else {
        2
    }
}

fn snapped(value: f32, size: f32) -> f32 {
    ((value / size).round() * size * 10_000.0).round() / 10_000.0
}

pub fn size_text(size: f32) -> String {
    format!("{}", (size * 1000.0).round() / 1000.0)
}

impl MapEditor {
    pub fn user(&mut self, user: User) -> &mut UserState {
        self.users.entry(user).or_default()
    }

    /// Drops a player who left.
    pub fn forget_user(&mut self, user: User) {
        self.users.remove(&user);
        self.teleported.retain(|(_, u), _| *u != user);
    }

    /// The map and section an object is in.
    fn locate(&self, id: &str) -> Option<(&str, &'static str)> {
        self.maps.iter().find_map(|(name, map)| {
            let section = SECTIONS.into_iter().find(|s| {
                map.data
                    .get(s)
                    .is_some_and(|objects| objects.get(id).is_some())
            })?;
            Some((name.as_str(), section))
        })
    }

    fn snapshot(&self, id: &str) -> Option<(String, Snapshot)> {
        let (map, section) = self.locate(id)?;
        let entry = self.maps[map].data.get(section)?.get(id)?.clone();
        let snapshot = Snapshot {
            section: section.to_owned(),
            entry,
        };
        Some((map.to_owned(), snapshot))
    }

    /// The object as its map file has it: its map, section and entry.
    pub(crate) fn object(&self, id: &str) -> Option<(&str, &'static str, &Yaml)> {
        let (map, section) = self.locate(id)?;
        let entry = self.maps[map].data.get(section)?.get(id)?;
        Some((map, section, entry))
    }

    fn live(&self, map: &str, id: &str) -> Option<&Live> {
        self.maps.get(map)?.live.iter().find(|live| live.id == id)
    }

    /// `TryGetMapObject`: indicators near the line of sight first, then what it hits.
    pub fn target(&self, look: &Look) -> Option<String> {
        let mut best = look.hit.map_or(100.0, |hit| hit.distance);
        let mut found = None;
        for live in self.maps.values().flat_map(|map| &map.live) {
            if live.marks.is_empty() {
                continue;
            }
            for frame in &live.frames {
                let to: Vec3 = std::array::from_fn(|i| frame.position[i] - look.origin[i]);
                let along: f32 = (0..3).map(|i| to[i] * look.forward[i]).sum();
                let away = to.iter().map(|v| v * v).sum::<f32>() - along * along;
                if (0.0..=best).contains(&along) && away <= INDICATOR_RADIUS * INDICATOR_RADIUS {
                    best = along;
                    found = Some(live.id.clone());
                }
            }
        }
        found.or_else(|| self.owner_of(look.hit?.toy).map(str::to_owned))
    }

    pub fn selected(&self, user: User) -> Option<&str> {
        let id = self.users.get(&user)?.selected.as_deref()?;
        self.locate(id).map(|_| id)
    }

    fn selection(&self, user: User) -> Result<String, String> {
        self.selected(user)
            .map(str::to_owned)
            .ok_or_else(|| NO_SELECTION.to_owned())
    }

    /// `mp select`: an id, what is looked at, or nothing.
    pub fn select(&mut self, user: User, id: Option<&str>, look: &Look) -> Result<String, String> {
        let had = self.selected(user).is_some();
        let target = match id {
            Some(id) => {
                let id = id.trim_start_matches('#');
                self.locate(id)
                    .ok_or_else(|| format!("Unable to find object with ID of {id}!"))?;
                Some(id.to_owned())
            }
            None => self.target(look),
        };
        let found = target.is_some();
        self.user(user).grab = None;
        self.user(user).selected = target;
        match (found, had) {
            (true, _) => Ok("You've successfully selected the object!".to_owned()),
            (false, true) => Ok("You've successfully unselected the object!".to_owned()),
            (false, false) => Err("You aren't looking at any Map Editor object!".to_owned()),
        }
    }

    /// Writes an object's state into its map and the world. `None` removes it.
    fn put(&mut self, map: &str, id: &str, state: Option<&Snapshot>) -> Result<Notes, String> {
        let mut notes = Notes::default();
        if let Some(state) = state {
            notes.add(self.show(map, &state.section, id, &state.entry)?);
        }
        let loaded: &mut LoadedMap = self.maps.entry(map.to_owned()).or_default();
        loaded.dirty = true;
        for section in SECTIONS {
            if loaded.data.get(section).is_none() || state.is_some_and(|s| s.section == section) {
                continue;
            }
            loaded
                .data
                .section_mut(section)
                .retain(|(key, _)| key != id);
        }
        match state {
            Some(state) => {
                let objects = loaded.data.section_mut(&state.section);
                match objects.iter_mut().find(|(key, _)| key == id) {
                    Some((_, old)) => *old = state.entry.clone(),
                    None => objects.push((id.to_owned(), state.entry.clone())),
                }
            }
            None => {
                if let Some(index) = loaded.live.iter().position(|live| live.id == id) {
                    let live = loaded.live.remove(index);
                    self.spawner.retire(map, live);
                }
            }
        }
        Ok(notes)
    }

    fn record(&mut self, user: Option<User>, change: Change) {
        let Some(user) = user else { return };
        let state = self.user(user);
        if change.merge.is_some()
            && state.redo.is_empty()
            && let Some(last) = state.undo.back_mut()
            && last.merge == change.merge
            && last.id == change.id
            && last.map == change.map
        {
            last.after = change.after;
            if last.before == last.after {
                state.undo.pop_back();
            }
            return;
        }
        if change.before == change.after {
            return;
        }
        state.redo.clear();
        state.undo.push_back(change);
        if state.undo.len() > MAX_UNDO {
            state.undo.pop_front();
        }
    }

    /// Edits an object. Nothing changes when the result is not a valid object.
    fn change(
        &mut self,
        user: User,
        id: &str,
        merge: Option<&'static str>,
        edit: impl FnOnce(&str, &mut Yaml) -> Result<(), String>,
    ) -> Result<(), String> {
        let (map, before) = self.snapshot(id).ok_or(NO_SELECTION)?;
        let mut after = before.clone();
        edit(&before.section, &mut after.entry)?;
        self.put(&map, id, Some(&after))?;
        let change = Change {
            map,
            id: id.to_owned(),
            before: Some(before),
            after: Some(after),
            what: "modify",
            merge,
        };
        self.record(Some(user), change);
        Ok(())
    }

    fn new_id(&self) -> String {
        loop {
            let id = format!("{:08x}", rand::thread_rng().r#gen::<u32>());
            if self.locate(&id).is_none() {
                return id;
            }
        }
    }

    /// The room containing a point: its id, which of its kind it is, and its frame.
    fn room(&self, room: Option<usize>) -> (String, i32, Transform) {
        match room.and_then(|i| Some((i, self.rooms.get(i)?))) {
            Some((i, room)) if !room.is_outside() && !self.config.use_always_global_coordinates => {
                let same = |r: &&RoomFrame| r.id == room.id;
                let index = self.rooms[..i].iter().filter(same).count() as i32;
                (room.id.clone(), index, room.frame)
            }
            _ => {
                let world = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
                (format!("Surface_Undefined_{OUTSIDE}"), 0, world)
            }
        }
    }

    /// `GetRoomString`: the HUD's name for a room.
    pub(crate) fn room_text(&self, room: Option<usize>) -> String {
        let (id, index, _) = self.room(room);
        let count = self.rooms.iter().filter(|r| r.id == id).count();
        if count > 1 {
            format!("{id} ({index}) ({count})")
        } else {
            id
        }
    }

    /// The room-local place for an object put on a surface, on the user's grid.
    fn on_surface(&self, user: Option<User>, section: &str, at: &Surface) -> (Anchor, Vec3) {
        let (room, index, frame) = self.room(at.room);
        let mut position = frame.inverse_point_unscaled(at.point);
        let normal = rotate(conjugate(frame.rotation), at.normal);
        if let Some(state) = user.and_then(|user| self.users.get(&user))
            && state.snap
        {
            // Off the grid along the surface's own axis, so the object stays on it.
            let keep = dominant_axis(normal);
            for (axis, value) in position.iter_mut().enumerate() {
                if axis != keep {
                    *value = snapped(*value, state.grid);
                }
            }
        }
        position[1] += match section {
            "player_spawnpoints" => 0.01,
            "teleports" => 1.0,
            _ => 0.0,
        };
        let anchor = Anchor {
            room,
            index,
            position,
            rotation: [0.0; 3],
            scale: [1.0; 3],
        };
        (anchor, normal)
    }

    /// Adds an object or schematic to the untitled map. Returns its id and the reply.
    pub fn create(
        &mut self,
        user: Option<User>,
        what: &str,
        at: &Surface,
    ) -> Result<(String, String), String> {
        let object = CREATABLE
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(what));
        let (section, schematic) = match object {
            Some((_, section)) => (*section, None),
            None => {
                self.library.read_schematic(what)?;
                ("schematics", Some(what))
            }
        };
        let (mut anchor, normal) = self.on_surface(user, section, at);
        if user.is_some_and(|user| self.user(user).align) {
            align(section, normal, &mut anchor);
        }
        let snapshot = Snapshot {
            section: section.to_owned(),
            entry: map::new_entry(&anchor, schematic),
        };
        let id = self.new_id();
        let notes = self.add(user, UNTITLED, &id, snapshot)?;
        Ok((
            id.clone(),
            format!("{what} has been spawned with ID {id}!{notes}"),
        ))
    }

    fn add(
        &mut self,
        user: Option<User>,
        map: &str,
        id: &str,
        snapshot: Snapshot,
    ) -> Result<Notes, String> {
        let notes = self.put(map, id, Some(&snapshot))?;
        self.mark(map, id);
        let change = Change {
            map: map.to_owned(),
            id: id.to_owned(),
            before: None,
            after: Some(snapshot),
            what: "create",
            merge: None,
        };
        self.record(user, change);
        if let Some(user) = user
            && self.config.auto_select
        {
            self.user(user).grab = None;
            self.user(user).selected = Some(id.to_owned());
        }
        Ok(notes)
    }

    fn mark(&mut self, map: &str, id: &str) {
        let live = self
            .maps
            .get_mut(map)
            .and_then(|m| m.live.iter_mut().find(|live| live.id == id));
        if let Some(live) = live {
            live.marked = true;
            self.show_marks(map, id);
        }
    }

    pub fn delete(&mut self, user: Option<User>, id: &str) -> Result<String, String> {
        let id = id.trim_start_matches('#');
        let (map, before) = self
            .snapshot(id)
            .ok_or_else(|| format!("Unable to find object with ID of {id}!"))?;
        self.put(&map, id, None)?;
        let reply = format!("Object {id} has been deleted from {map}!");
        let change = Change {
            map,
            id: id.to_owned(),
            before: Some(before),
            after: None,
            what: "delete",
            merge: None,
        };
        self.record(user, change);
        Ok(reply)
    }

    pub fn undo(&mut self, user: User) -> Result<String, String> {
        let change = self.user(user).undo.pop_back().ok_or("Nothing to undo.")?;
        self.restore(&change, change.before.as_ref())?;
        let text = describe(change.after.as_ref(), change.before.as_ref());
        let reply = format!("Undone {} of {}.{text}", change.what, change.id);
        self.user(user).redo.push(change);
        Ok(reply)
    }

    pub fn redo(&mut self, user: User) -> Result<String, String> {
        let change = self.user(user).redo.pop().ok_or("Nothing to redo.")?;
        self.restore(&change, change.after.as_ref())?;
        let text = describe(change.before.as_ref(), change.after.as_ref());
        let reply = format!("Redone {} of {}.{text}", change.what, change.id);
        self.user(user).undo.push_back(change);
        Ok(reply)
    }

    fn restore(&mut self, change: &Change, state: Option<&Snapshot>) -> Result<(), String> {
        let Some(map) = self.maps.get(&change.map) else {
            return Err(format!(
                "Map {} isn't loaded anymore, this change was dropped.",
                change.map
            ));
        };
        let exists = map.live.iter().any(|live| live.id == change.id);
        if state.is_none() && !exists {
            return Err(format!(
                "Object {} doesn't exist anymore, this change was dropped.",
                change.id
            ));
        }
        self.put(&change.map, &change.id, state)?;
        if !exists {
            self.mark(&change.map, &change.id);
        }
        Ok(())
    }

    /// Follows objects that moved to another map or got another id.
    pub(crate) fn rename_history(&mut self, from: &str, to: &str, id: Option<(&str, &str)>) {
        for state in self.users.values_mut() {
            for change in state.undo.iter_mut().chain(&mut state.redo) {
                if change.map == from && id.is_none_or(|(old, _)| change.id == old) {
                    to.clone_into(&mut change.map);
                    if let Some((_, new)) = id {
                        new.clone_into(&mut change.id);
                    }
                }
            }
        }
    }

    /// `GetObjectName`.
    pub(crate) fn object_name(&self, id: &str) -> Option<String> {
        let (_, section, entry) = self.object(id)?;
        if section == "schematics" {
            let name = entry.get("schematic_name").and_then(Yaml::text)?;
            return Some(name.to_uppercase());
        }
        let (name, _) = CREATABLE.iter().find(|(_, s)| *s == section)?;
        Some(name.to_uppercase())
    }

    pub(crate) fn clipboard(&self, user: User) -> Option<&str> {
        let (_, _, name) = self.users.get(&user)?.clipboard.as_ref()?;
        Some(name)
    }

    pub fn copy(&mut self, user: User, look: &Look) -> Result<String, String> {
        let id = self
            .selected(user)
            .map(str::to_owned)
            .or_else(|| self.target(look))
            .ok_or("Select an object or look at one to copy it.")?;
        let name = self.object_name(&id).unwrap_or_default();
        let (map, snapshot) = self.snapshot(&id).ok_or(NO_SELECTION)?;
        self.user(user).clipboard = Some((snapshot, map, name.clone()));
        Ok(format!("Copied {name} ({id})."))
    }

    /// Pastes where the player looks, or at their feet, into the map it was copied from.
    pub fn paste(&mut self, user: User, look: &Look) -> Result<String, String> {
        let (mut snapshot, map, name) = self
            .user(user)
            .clipboard
            .clone()
            .ok_or("Nothing to paste, copy an object first.")?;
        let at = look.hit.unwrap_or(Surface {
            point: look.position,
            normal: [0.0, 1.0, 0.0],
            distance: 0.0,
            toy: 0,
            room: look.room,
        });
        let (anchor, _) = self.on_surface(Some(user), &snapshot.section, &at);
        let entry = &mut snapshot.entry;
        entry.set("position", Yaml::plain(vector_text(anchor.position)));
        entry.set("room", Yaml::plain(anchor.room));
        entry.set("index", Yaml::plain(anchor.index.to_string()));
        let map = if self.maps.contains_key(&map) {
            map
        } else {
            UNTITLED.to_owned()
        };
        let id = self.new_id();
        self.add(Some(user), &map, &id, snapshot)?;
        Ok(format!("Pasted {name} as {id}."))
    }

    /// `mp position|rotation|scale`: shows, sets or adds to a vector of the selected object.
    pub fn transform(
        &mut self,
        user: User,
        part: Part,
        value: Option<(Vec3, bool)>,
    ) -> Result<String, String> {
        let id = self.selection(user)?;
        if let Some((value, relative)) = value {
            self.change(user, &id, None, |_, entry| {
                let new = if relative {
                    add(vector_of(entry, part), value)
                } else {
                    value
                };
                entry.set(part.key(), Yaml::plain(vector_text(new)));
                Ok(())
            })?;
        }
        let (_, _, entry) = self.object(&id).ok_or(NO_SELECTION)?;
        Ok(vector_text(vector_of(entry, part)))
    }

    /// Puts an object at a world position, in the first of its rooms.
    fn place_at(
        &mut self,
        id: &str,
        world: Vec3,
        snap: Option<f32>,
    ) -> Result<(String, Snapshot), String> {
        let (map, mut snapshot) = self.snapshot(id).ok_or(NO_SELECTION)?;
        let (anchor, _) = map::object(&snapshot.section, &snapshot.entry)?;
        let frame = *frames(&anchor, &self.rooms)
            .first()
            .ok_or("The object's room is not on this map.")?;
        let mut local = frame.inverse_point_unscaled(world);
        if let Some(size) = snap {
            local = local.map(|v| snapped(v, size));
        }
        let position = Yaml::plain(vector_text(local));
        if snapshot.entry.get("position") != Some(&position) {
            snapshot.entry.set("position", position);
            self.put(&map, id, Some(&snapshot))?;
        }
        Ok((map, snapshot))
    }

    /// `mp position bring`.
    pub fn bring(&mut self, user: User, look: &Look) -> Result<String, String> {
        let id = self.selection(user)?;
        let (_, before) = self.snapshot(&id).ok_or(NO_SELECTION)?;
        let (map, after) = self.place_at(&id, look.position, None)?;
        self.moved(user, map, id, before, after);
        self.transform(user, Part::Position, None)
    }

    fn moved(&mut self, user: User, map: String, id: String, before: Snapshot, after: Snapshot) {
        let change = Change {
            map,
            id,
            before: Some(before),
            after: Some(after),
            what: "modify",
            merge: None,
        };
        self.record(Some(user), change);
    }

    /// `mp position grab`: the selected object follows the player's aim until the next call.
    pub fn grab(&mut self, user: User, look: &Look) -> Result<String, String> {
        if self.drop_grabbed(user) {
            return Ok("Ungrabbed".to_owned());
        }
        let id = self
            .selection(user)
            .map_err(|_| "You need to select an object first!".to_owned())?;
        let (map, before) = self.snapshot(&id).ok_or(NO_SELECTION)?;
        let at = self
            .live(&map, &id)
            .and_then(|live| live.frames.first())
            .ok_or("The object's room is not on this map.")?
            .position;
        let distance = (0..3)
            .map(|i| (at[i] - look.origin[i]).powi(2))
            .sum::<f32>()
            .sqrt();
        let offset = std::array::from_fn(|i| at[i] - look.origin[i] - look.forward[i] * distance);
        self.user(user).grab = Some(Grab {
            id,
            before,
            distance,
            offset,
        });
        Ok("Grabbed".to_owned())
    }

    fn drop_grabbed(&mut self, user: User) -> bool {
        let Some(grab) = self.user(user).grab.take() else {
            return false;
        };
        if let Some((map, after)) = self.snapshot(&grab.id) {
            self.moved(user, map, grab.id, grab.before, after);
        }
        true
    }

    pub fn is_grabbing(&self, user: User) -> bool {
        self.users.get(&user).is_some_and(|s| s.grab.is_some())
    }

    /// Moves what a user holds to where they look now.
    pub fn drag(&mut self, user: User, look: &Look) {
        let selected = self.selected(user).map(str::to_owned);
        let state = self.user(user);
        let Some(grab) = &state.grab else { return };
        if selected.as_ref() != Some(&grab.id) {
            state.grab = None;
            return;
        }
        let id = grab.id.clone();
        let world = std::array::from_fn(|i| {
            look.origin[i] + look.forward[i] * grab.distance + grab.offset[i]
        });
        let snap = state.snap.then_some(state.grid);
        if self.place_at(&id, world, snap).is_err() {
            self.user(user).grab = None;
        }
    }

    pub fn toggle_snap(&mut self, user: User) -> String {
        let state = self.user(user);
        state.snap = !state.snap;
        if state.snap {
            format!("Snap on ({} m)", size_text(state.grid))
        } else {
            "Snap off".to_owned()
        }
    }

    /// `mp snap <size>`; none turns it off.
    pub fn set_snap(&mut self, user: User, size: Option<f32>) -> String {
        let state = self.user(user);
        state.snap = size.is_none();
        state.grid = size.unwrap_or(state.grid);
        self.toggle_snap(user)
    }

    pub fn next_grid_size(&mut self, user: User) -> String {
        let grid = self.user(user).grid;
        let at = GRID_SIZES.iter().position(|size| *size == grid);
        let next = at.map_or(0, |at| (at + 1) % GRID_SIZES.len());
        self.set_snap(user, Some(GRID_SIZES[next]))
    }

    pub fn toggle_align(&mut self, user: User) -> &'static str {
        let state = self.user(user);
        state.align = !state.align;
        if state.align {
            "Align to surface on (experimental)"
        } else {
            "Align to surface off"
        }
    }

    /// `mp modify`.
    pub fn modify(&mut self, user: User, args: &[&str]) -> Result<String, String> {
        let id = self.selection(user)?;
        let (map, section, entry) = self.object(&id).ok_or(NO_SELECTION)?;
        let all = || fields::PLACE.iter().chain(fields::of(section));
        let Some((name, values)) = args.split_first() else {
            let lines: Vec<_> = all().map(|f| format!("\n{}", f.line(entry))).collect();
            return Ok(format!(
                "\nObject properties:\n\nMapName: <b>{map}</b>\nID: <b>{id}</b>{}",
                lines.concat()
            ));
        };
        let name = name.to_ascii_lowercase();
        if name == "id" {
            let new = values.first().ok_or("Not enough arguments!")?;
            return self.set_id(user, &id, new);
        }
        if name.contains("map") {
            return self.set_map(&id, &values.join(" "));
        }
        let field = *all()
            .find(|f| f.name().to_ascii_lowercase().contains(&name))
            .ok_or_else(|| {
                format!("There isn't any object property that contains \"{name}\" in its name!")
            })?;
        let catalog = self.catalog.clone();
        self.change(user, &id, None, |_, entry| {
            field.set(entry, values, &catalog)
        })?;
        Ok(format!(
            "You've successfully modified the object!\n{}",
            self.object(&id)
                .map(|(_, _, entry)| field.line(entry))
                .unwrap_or_default()
        ))
    }

    fn set_id(&mut self, user: User, id: &str, new: &str) -> Result<String, String> {
        let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.');
        if new.is_empty() || !new.chars().all(plain) {
            return Err("An ID can only have letters, numbers, '-', '_' and '.'.".to_owned());
        }
        if self.locate(new).is_some() {
            return Err("This ID is already used by another object!".to_owned());
        }
        let (map, snapshot) = self.snapshot(id).ok_or(NO_SELECTION)?;
        self.put(&map, id, None)?;
        self.put(&map, new, Some(&snapshot))?;
        self.mark(&map, new);
        self.rename_history(&map, &map, Some((id, new)));
        self.user(user).grab = None;
        self.user(user).selected = Some(new.to_owned());
        Ok("You've successfully modified the object's ID!".to_owned())
    }

    fn set_map(&mut self, id: &str, new: &str) -> Result<String, String> {
        checked(new)?;
        if new.eq_ignore_ascii_case(UNTITLED) {
            return Err("This map name is reserved for internal use!".to_owned());
        }
        let (map, snapshot) = self.snapshot(id).ok_or(NO_SELECTION)?;
        if map == new {
            return Err("This object is already a part of this map!".to_owned());
        }
        if !self.maps.contains_key(new) && self.library.map_path(new).exists() {
            self.load(new)?;
        }
        if self.maps.get(new).is_some_and(|map| {
            SECTIONS
                .iter()
                .any(|s| map.data.get(s).is_some_and(|o| o.get(id).is_some()))
        }) {
            return Err(format!("{new} already has an object with this ID!"));
        }
        self.put(&map, id, None)?;
        self.put(new, id, Some(&snapshot))?;
        self.mark(new, id);
        self.rename_history(&map, new, Some((id, id)));
        Ok("You've successfully modified the object's map!".to_owned())
    }

    /// The property quick edit changes on an object.
    pub(crate) fn edited_field(&self, user: User, section: &str) -> Option<&'static Field> {
        let key = self.users.get(&user).map_or("", |state| state.field);
        let mut stepped = fields::of(section).iter().filter(|f| f.is_stepped());
        stepped
            .clone()
            .find(|f| f.key == key)
            .or_else(|| stepped.next())
    }

    pub fn next_field(&mut self, user: User, forward: bool) -> Result<String, String> {
        let id = self
            .selection(user)
            .map_err(|_| "Select an object first.")?;
        let (_, section, _) = self.object(&id).ok_or(NO_SELECTION)?;
        let stepped: Vec<_> = fields::of(section)
            .iter()
            .filter(|f| f.is_stepped())
            .collect();
        let current = self
            .edited_field(user, section)
            .ok_or("This object has nothing to edit.")?;
        let at = stepped
            .iter()
            .position(|f| f.key == current.key)
            .unwrap_or(0);
        let step = if forward { 1 } else { stepped.len() - 1 };
        self.user(user).field = stepped[(at + step) % stepped.len()].key;
        Ok(String::new())
    }

    pub fn step_field(&mut self, user: User, up: bool) -> Result<String, String> {
        let id = self
            .selection(user)
            .map_err(|_| "Select an object first.")?;
        let (_, section, entry) = self.object(&id).ok_or(NO_SELECTION)?;
        let field = self
            .edited_field(user, section)
            .ok_or("This object has nothing to edit.")?;
        let step = self.users.get(&user).map_or(1, |state| state.step);
        let value = field
            .stepped(entry, up, step, &self.catalog)
            .ok_or("This field can't be edited.")?;
        self.change(user, &id, Some(field.key), |_, entry| {
            field.store(entry, Yaml::plain(value));
            Ok(())
        })?;
        Ok(String::new())
    }

    pub fn next_step(&mut self, user: User) -> String {
        let state = self.user(user);
        state.step = (state.step + 1) % STEP_NAMES.len();
        format!("Step: {}", STEP_NAMES[state.step])
    }
}

fn describe(from: Option<&Snapshot>, to: Option<&Snapshot>) -> String {
    match (from, to) {
        (None, _) => "\n<color=#4CD964>object restored</color>".to_owned(),
        (_, None) => "\n<color=#FF3B30>object removed</color>".to_owned(),
        (Some(from), Some(to)) => fields::changes(&to.section, &from.entry, &to.entry),
    }
}

/// `AlignLocal`: turns an object's top (a light's beam) out of the surface, in right angles.
/// Primitives also move out by half their height so they rest on it.
fn align(section: &str, normal: Vec3, anchor: &mut Anchor) {
    let axis = dominant_axis(normal);
    let positive = normal[axis] >= 0.0;
    let pick = |yes: f32, no: f32| if positive { yes } else { no };
    if section == "lights" {
        anchor.rotation = match axis {
            0 => [0.0, pick(90.0, 270.0), 0.0],
            1 => [pick(270.0, 90.0), 0.0, 0.0],
            _ => [0.0, pick(0.0, 180.0), 0.0],
        };
        return;
    }
    anchor.rotation = match axis {
        0 => [0.0, 0.0, pick(270.0, 90.0)],
        1 => [pick(0.0, 180.0), 0.0, 0.0],
        _ => [pick(90.0, 270.0), 0.0, 0.0],
    };
    if section == "primitives" {
        anchor.position[axis] += pick(0.5, -0.5) * anchor.scale[1].abs();
    }
}
