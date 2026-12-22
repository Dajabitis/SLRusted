//! Built-in map editor, a port of the ProjectMER (MapEditorReborn) plugin: schematics and maps
//! in its file formats, placed from Remote Admin with `mp`.
//!
//! Objects are spawned flattened: every toy gets its world pose and no parent, so a schematic
//! costs exactly its visible blocks. Spawning is spread over ticks. The state belongs to the
//! round's `Session`: like ProjectMER, a new round starts with no maps, and `config.yml` can
//! load some again.

mod map;
mod schematic;
mod transform;
mod values;
mod yaml;

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use rand::Rng;

pub use map::CREATABLE;
use map::{Anchor, Body};
use schematic::Schematic;
use transform::Transform;
use yaml::Yaml;

use crate::admin_toys::PlacedKind;
use crate::geometry::{Vec3, add};

/// `AdminToyBase.MovementSmoothing` ProjectMER gives its toys.
const SMOOTHING: u8 = 60;
/// `TextToy.DefaultDisplaySize`.
const TEXT_SIZE: [f32; 2] = [200.0, 50.0];
/// The map `mp create` edits until it is saved under a name.
pub const UNTITLED: &str = "Untitled";
/// The room of the surface, whose objects keep world coordinates.
const OUTSIDE: &str = "Outside";
/// `ExtendedRoomName`'s additions: rooms the game leaves unnamed, told apart by their prefab.
const PREFAB_NAMES: [&str; 9] = [
    "HczCornerDeep",
    "EzCafeteria",
    "EzChef",
    "EzSmallRooms1",
    "EzSmallRooms2",
    "EzStraightColumn",
    "HczIntersectionJunk",
    "HczStraightC",
    "HczStraightPipeRoom",
];

fn target(kind: i32) -> PlacedKind {
    match kind {
        0 => PlacedKind::SportTarget,
        1 => PlacedKind::DboyTarget,
        _ => PlacedKind::BinaryTarget,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Content {
    Toy(PlacedKind),
    Pickup {
        /// `ItemType` name or number.
        item: String,
        /// Percent.
        chance: f32,
        locked: bool,
    },
}

/// One object to spawn, in world space.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Placement {
    pub content: Content,
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub scale: Vec3,
    pub smoothing: u8,
    pub is_static: bool,
}

/// A room objects can be anchored to.
#[derive(Clone, Debug)]
pub(crate) struct RoomFrame {
    /// `Zone_Shape_Name`, `GetRoomStringId`.
    id: String,
    frame: Transform,
}

impl RoomFrame {
    pub fn new(
        zone: &str,
        shape: &str,
        name: &str,
        prefab: &str,
        position: Vec3,
        rotation: [f32; 4],
    ) -> Self {
        let name = match name {
            "SzExterior" => OUTSIDE,
            "Unnamed" => {
                let prefab = prefab.replace('_', "");
                PREFAB_NAMES
                    .into_iter()
                    .find(|name| name.eq_ignore_ascii_case(&prefab))
                    .unwrap_or("Unnamed")
            }
            name => name,
        };
        let frame = if name == OUTSIDE {
            Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3])
        } else {
            Transform::new(position, rotation, [1.0; 3])
        };
        Self {
            id: format!("{zone}_{shape}_{name}"),
            frame,
        }
    }

    fn is_outside(&self) -> bool {
        self.id.ends_with("_Outside")
    }
}

/// The world frames an anchor selects.
fn frames(anchor: &Anchor, rooms: &[RoomFrame]) -> Vec<Transform> {
    let world = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let outside = anchor.room.split('_').count() != 3
        || anchor.room.ends_with("_Outside")
        || anchor.room.ends_with("_SzExterior");
    if outside {
        // There is one surface, and a disabled facility has no rooms at all.
        return if anchor.index <= 0 {
            vec![world]
        } else {
            Vec::new()
        };
    }
    rooms
        .iter()
        .filter(|room| room.id.eq_ignore_ascii_case(&anchor.room))
        .enumerate()
        .filter(|(i, _)| anchor.index < 0 || anchor.index as usize == *i)
        .map(|(_, room)| room.frame)
        .collect()
}

/// The maps and schematics folders.
#[derive(Clone, Debug, Default)]
struct Library {
    root: PathBuf,
}

/// A name that is a file's, not a path.
fn checked(name: &str) -> Result<&str, String> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?'));
    plain
        .then_some(name)
        .ok_or_else(|| format!("\"{name}\" is not a valid name!"))
}

/// Every file with an extension under a folder, shallowest first.
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = vec![folder.to_owned()];
    // Symbolic links are not followed, so this ends.
    while !level.is_empty() {
        let mut next = Vec::new();
        for entry in level
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .flatten()
        {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => next.push(path),
                Ok(_) if path.extension().is_some_and(|e| e == extension) => found.push(path),
                _ => {}
            }
        }
        level = next;
    }
    found
}

fn stem(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_str()?.to_owned())
}

impl Library {
    fn maps(&self) -> PathBuf {
        self.root.join("Maps")
    }

    fn schematics(&self) -> PathBuf {
        self.root.join("Schematics")
    }

    fn map_path(&self, name: &str) -> PathBuf {
        self.maps().join(format!("{name}.yml"))
    }

    fn map_names(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(self.maps())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "yml"))
            .filter_map(|path| stem(&path))
            .collect();
        names.sort();
        names
    }

    fn schematic_names(&self) -> Vec<String> {
        // `<name>-Rigidbodies.json` and the like are a schematic's companions.
        let mut names: Vec<_> = files(&self.schematics(), "json")
            .iter()
            .filter_map(|path| stem(path))
            .filter(|name| !name.contains('-'))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    fn read_map(&self, name: &str) -> Result<Yaml, String> {
        let text = std::fs::read_to_string(self.map_path(checked(name)?)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("Failed to load map data: File {name}.yml does not exist!")
            } else {
                format!("Failed to load map data: {name}.yml: {e}")
            }
        })?;
        Yaml::parse(&text)
            .map_err(|e| format!("Failed to load map data: File {name}.yml has YAML errors!\n{e}"))
    }

    fn read_schematic(&self, name: &str) -> Result<Schematic, String> {
        let file = format!("{}.json", checked(name)?);
        let path = files(&self.schematics(), "json")
            .into_iter()
            .find(|path| path.file_name().is_some_and(|f| f == file.as_str()))
            .ok_or_else(|| format!("Failed to load schematic data: File {file} does not exist!"))?;
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to load schematic data: {file}: {e}"))?;
        Schematic::parse(&text).map_err(|e| {
            format!("Failed to load schematic data: File {file} has JSON errors!\n{e}")
        })
    }

    fn write_map(&self, name: &str, map: &Yaml) -> Result<(), String> {
        let path = self.map_path(checked(name)?);
        let temporary = path.with_extension("yml.tmp");
        std::fs::create_dir_all(self.maps())
            .and_then(|()| std::fs::write(&temporary, map.emit()))
            .and_then(|()| std::fs::rename(&temporary, &path))
            .map_err(|e| format!("Could not save {name}.yml: {e}"))
    }
}

/// What a map object put into the world.
#[derive(Debug, Default)]
struct Live {
    id: String,
    toys: Vec<u32>,
    pickups: Vec<u32>,
}

#[derive(Debug, Default)]
struct LoadedMap {
    data: Yaml,
    dirty: bool,
    live: Vec<Live>,
}

#[derive(Debug)]
struct Job {
    map: String,
    object: String,
    placement: Placement,
}

/// One tick's work, handed to the session.
#[derive(Debug, Default)]
pub(crate) struct Work {
    pub remove_toys: Vec<u32>,
    pub remove_pickups: Vec<u32>,
    jobs: Vec<Job>,
}

impl Work {
    pub fn placements(&self) -> impl Iterator<Item = &Placement> {
        self.jobs.iter().map(|job| &job.placement)
    }
}

/// What became of a [`Work`] placement.
#[derive(Clone, Debug)]
pub(crate) enum Spawned {
    Toy(u32),
    Pickup(u32),
    /// Its chance did not come up.
    Nothing,
    Failed(String),
}

/// Spawned per tick: fast to appear, without stalling the tick or flooding the connections.
const SPAWN_BUDGET: usize = 128;
const REMOVE_BUDGET: usize = 128;

#[derive(Debug, Default)]
pub struct MapEditor {
    library: Library,
    maps: BTreeMap<String, LoadedMap>,
    jobs: VecDeque<Job>,
    remove_toys: VecDeque<u32>,
    remove_pickups: VecDeque<u32>,
    /// `config.yml`.
    on_waiting: Vec<String>,
    on_round_started: Vec<String>,
    steps: VecDeque<String>,
    resume_at: f64,
    round_started: bool,
    opened: bool,
    /// Why spawns failed, with counts, until reported.
    failures: BTreeMap<String, usize>,
    messages: Vec<String>,
}

const CONFIG: &str = "\
# Actions of the built-in map editor. Each is `load:<map>` or `unload:<map>`: `*` and `?` match
# parts of names, `a||b` picks one at random, `,` separates several, `wait:<ms>` pauses.
on_waiting_for_players: []
on_round_started: []
";

impl MapEditor {
    /// Opens (and creates) the editor's folder. Problems are reported by the first update.
    pub fn open(root: PathBuf) -> Self {
        let library = Library { root };
        let mut editor = Self::default();
        let config = library.root.join("config.yml");
        let ready = std::fs::create_dir_all(library.maps())
            .and_then(|()| std::fs::create_dir_all(library.schematics()))
            .and_then(|()| {
                if !config.exists() {
                    std::fs::write(&config, CONFIG)?;
                }
                std::fs::read_to_string(&config)
            })
            .map_err(|e| e.to_string())
            .and_then(|text| Yaml::parse(&text));
        match ready {
            Ok(config) => {
                let list = |key: &str| {
                    config
                        .get(key)
                        .map(Yaml::items)
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|item| Some(item.text()?.to_owned()))
                        .collect()
                };
                editor.on_waiting = list("on_waiting_for_players");
                editor.on_round_started = list("on_round_started");
            }
            Err(e) => editor
                .messages
                .push(format!("map editor: {}: {e}", library.root.display())),
        }
        editor.library = library;
        editor
    }

    /// `mp list`.
    pub fn list(&self) -> String {
        let mut names = self.library.map_names();
        names.extend(
            self.maps
                .keys()
                .filter(|name| !names.contains(name))
                .cloned()
                .collect::<Vec<_>>(),
        );
        let mut out = String::from("\nList of maps:");
        for name in names {
            let state = match self.maps.get(&name) {
                Some(map) if map.dirty => "loaded, not saved",
                Some(_) => "loaded, saved",
                None => "unloaded",
            };
            out.push_str(&format!("\n- {name} ({state})"));
        }
        out.push_str("\n\nList of schematics:");
        for name in self.library.schematic_names() {
            out.push_str(&format!("\n- {name}"));
        }
        out.push_str(&format!("\n\nFolder: {}", self.library.root.display()));
        out
    }

    pub(crate) fn load(&mut self, name: &str, rooms: &[RoomFrame]) -> Result<String, String> {
        let data = self.library.read_map(name)?;
        self.unload(name);
        let mut notes = Notes::default();
        for (section, objects) in data.entries() {
            if map::SECTIONS.contains(&section.as_str()) {
                continue;
            }
            if !objects.entries().is_empty() {
                *notes.skipped.entry(section.clone()).or_default() += objects.entries().len();
            }
        }
        for section in map::SECTIONS {
            for (id, entry) in data.get(section).map(Yaml::entries).unwrap_or_default() {
                self.enqueue(name, section, id, entry, rooms, &mut notes);
            }
        }
        let map = self.maps.entry(name.to_owned()).or_default();
        map.data = data;
        map.dirty = false;
        Ok(format!("{name} map has been loaded!{notes}"))
    }

    /// Queues one map object for every room it is anchored to.
    fn enqueue(
        &mut self,
        map: &str,
        section: &str,
        id: &str,
        entry: &Yaml,
        rooms: &[RoomFrame],
        notes: &mut Notes,
    ) {
        let (anchor, body) = match map::object(section, entry) {
            Ok(object) => object,
            Err(e) => return notes.problems.push(format!("{id}: {e}")),
        };
        let frames = frames(&anchor, rooms);
        if frames.is_empty() {
            notes.no_room += 1;
            return;
        }
        let schematic = match &body {
            Body::Schematic(name) => match self.library.read_schematic(name) {
                Ok(schematic) => Some(schematic),
                Err(e) => return notes.problems.push(e),
            },
            _ => None,
        };
        let mut placements = Vec::new();
        for frame in frames {
            let at = frame.child(anchor.position, anchor.rotation, anchor.scale);
            let single = |content: Content, position: Vec3| Placement {
                content,
                position,
                rotation: at.rotation,
                scale: anchor.scale,
                smoothing: SMOOTHING,
                is_static: false,
            };
            match &body {
                Body::Object(content) => placements.push(single(content.clone(), at.position)),
                Body::Items {
                    items,
                    count,
                    chance,
                    radius,
                    locked,
                } => {
                    let mut rng = rand::thread_rng();
                    for _ in 0..*count {
                        let item = pick(items, &mut rng);
                        // `Random.insideUnitCircle`: uniform over the disc.
                        let turn = rng.gen_range(0.0..std::f32::consts::TAU);
                        let reach = radius.max(0.0) * rng.gen_range(0.0f32..1.0).sqrt();
                        let offset = [reach * turn.cos(), 0.0, reach * turn.sin()];
                        let content = Content::Pickup {
                            item: item.to_owned(),
                            chance: *chance,
                            locked: *locked,
                        };
                        placements.push(single(content, add(at.position, offset)));
                    }
                }
                Body::Schematic(_) => {
                    let mut skipped = BTreeMap::new();
                    schematic.as_ref().expect("read above").place(
                        at,
                        &mut placements,
                        &mut skipped,
                    );
                    for (kind, count) in skipped {
                        *notes.skipped.entry(kind.to_owned()).or_default() += count;
                    }
                }
            }
        }
        notes.spawned += placements.len();
        self.maps
            .entry(map.to_owned())
            .or_default()
            .live
            .push(Live {
                id: id.to_owned(),
                ..Live::default()
            });
        self.jobs
            .extend(placements.into_iter().map(|placement| Job {
                map: map.to_owned(),
                object: id.to_owned(),
                placement,
            }));
    }

    pub fn unload(&mut self, name: &str) -> bool {
        let Some(map) = self.maps.remove(name) else {
            return false;
        };
        self.jobs.retain(|job| job.map != name);
        for live in map.live {
            self.retire(live);
        }
        true
    }

    pub fn unload_all(&mut self) {
        for name in self.maps.keys().cloned().collect::<Vec<_>>() {
            self.unload(&name);
        }
    }

    fn retire(&mut self, live: Live) {
        self.remove_toys.extend(live.toys);
        self.remove_pickups.extend(live.pickups);
    }

    /// Adds an object or schematic to the untitled map at a world position. `room` is the
    /// index of the room containing it.
    pub(crate) fn create(
        &mut self,
        what: &str,
        position: Vec3,
        room: Option<usize>,
        rooms: &[RoomFrame],
    ) -> Result<String, String> {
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
        let room = room
            .and_then(|i| Some((i, rooms.get(i)?)))
            .filter(|(_, room)| !room.is_outside());
        let anchor = match room {
            Some((i, room)) => Anchor {
                room: room.id.clone(),
                index: rooms[..i].iter().filter(|r| r.id == room.id).count() as i32,
                position: room.frame.inverse_point_unscaled(position),
                rotation: [0.0; 3],
                scale: [1.0; 3],
            },
            None => Anchor {
                room: format!("Surface_Undefined_{OUTSIDE}"),
                index: 0,
                position,
                rotation: [0.0; 3],
                scale: [1.0; 3],
            },
        };
        let entry = map::new_entry(&anchor, schematic);
        let id = loop {
            let id = format!("{:08x}", rand::thread_rng().r#gen::<u32>());
            if self
                .maps
                .values()
                .all(|m| m.live.iter().all(|o| o.id != id))
            {
                break id;
            }
        };
        let mut notes = Notes::default();
        self.enqueue(UNTITLED, section, &id, &entry, rooms, &mut notes);
        if let Some(problem) = notes.problems.first() {
            return Err(problem.clone());
        }
        let map = self.maps.entry(UNTITLED.to_owned()).or_default();
        map.data.section_mut(section).push((id.clone(), entry));
        map.dirty = true;
        Ok(format!("{what} has been spawned with ID {id}!{notes}"))
    }

    /// The map object a spawned toy belongs to.
    pub fn owner_of(&self, toy: u32) -> Option<&str> {
        self.maps
            .values()
            .flat_map(|map| &map.live)
            .find(|live| live.toys.contains(&toy))
            .map(|live| live.id.as_str())
    }

    pub fn delete(&mut self, id: &str) -> Result<String, String> {
        let name = self
            .maps
            .iter()
            .find(|(_, map)| map.live.iter().any(|live| live.id == id))
            .map(|(name, _)| name.clone())
            .ok_or_else(|| format!("Unable to find object with ID of {id}!"))?;
        let map = self.maps.get_mut(&name).expect("just found");
        for section in map::SECTIONS {
            if map.data.get(section).is_some() {
                map.data.section_mut(section).retain(|(key, _)| key != id);
            }
        }
        map.dirty = true;
        let (gone, kept) = std::mem::take(&mut map.live)
            .into_iter()
            .partition::<Vec<_>, _>(|live| live.id == id);
        map.live = kept;
        self.jobs.retain(|job| job.object != id || job.map != name);
        for live in gone {
            self.retire(live);
        }
        Ok(format!("Object {id} has been deleted from {name}!"))
    }

    /// Merges the untitled map into `name`, writes it and loads the result.
    pub(crate) fn save(&mut self, name: &str, rooms: &[RoomFrame]) -> Result<String, String> {
        checked(name)?;
        if name.eq_ignore_ascii_case(UNTITLED) {
            return Err("This map name is reserved for internal use!".to_owned());
        }
        let mut data = match self.maps.get(name) {
            Some(map) => map.data.clone(),
            None if self.library.map_path(name).exists() => self.library.read_map(name)?,
            None => Yaml::default(),
        };
        if let Some(untitled) = self.maps.get(UNTITLED) {
            for (section, objects) in untitled.data.entries() {
                let target = data.section_mut(section);
                for (id, object) in objects.entries() {
                    match target.iter_mut().find(|(key, _)| key == id) {
                        Some((_, old)) => *old = object.clone(),
                        None => target.push((id.clone(), object.clone())),
                    }
                }
            }
        }
        self.library.write_map(name, &data)?;
        self.unload(UNTITLED);
        self.load(name, rooms)?;
        Ok(format!("Map named {name} has been successfully saved!"))
    }

    /// Runs the configured actions that are due, then hands out this tick's work.
    pub(crate) fn work(&mut self, rooms: &[RoomFrame], round_started: bool, now: f64) -> Work {
        if !std::mem::replace(&mut self.opened, true) {
            let actions = self.on_waiting.clone();
            self.queue_actions(&actions);
        }
        if round_started && !std::mem::replace(&mut self.round_started, true) {
            let actions = self.on_round_started.clone();
            self.queue_actions(&actions);
        }
        while now >= self.resume_at
            && let Some(step) = self.steps.pop_front()
        {
            self.run(&step, rooms, now);
        }
        let take = |queue: &mut VecDeque<u32>| {
            let count = queue.len().min(REMOVE_BUDGET);
            queue.drain(..count).collect()
        };
        let count = self.jobs.len().min(SPAWN_BUDGET);
        Work {
            remove_toys: take(&mut self.remove_toys),
            remove_pickups: take(&mut self.remove_pickups),
            jobs: self.jobs.drain(..count).collect(),
        }
    }

    /// Whether [`MapEditor::work`] has anything to do.
    pub(crate) fn is_idle(&self, round_started: bool) -> bool {
        self.opened
            && (self.round_started || !round_started)
            && self.steps.is_empty()
            && self.jobs.is_empty()
            && self.remove_toys.is_empty()
            && self.remove_pickups.is_empty()
            && self.messages.is_empty()
    }

    /// Records the outcome of every placement of `work`, in order. Returns console messages.
    pub(crate) fn finish(&mut self, work: Work, results: Vec<Spawned>) -> Vec<String> {
        for (job, result) in work.jobs.into_iter().zip(results) {
            let live = self
                .maps
                .get_mut(&job.map)
                .and_then(|map| map.live.iter_mut().rev().find(|live| live.id == job.object));
            match (result, live) {
                (Spawned::Toy(id), Some(live)) => live.toys.push(id),
                (Spawned::Pickup(id), Some(live)) => live.pickups.push(id),
                (Spawned::Toy(id), None) => self.remove_toys.push_back(id),
                (Spawned::Pickup(id), None) => self.remove_pickups.push_back(id),
                (Spawned::Failed(e), _) => *self.failures.entry(e).or_default() += 1,
                (Spawned::Nothing, _) => {}
            }
        }
        if self.jobs.is_empty() {
            for (reason, count) in std::mem::take(&mut self.failures) {
                self.messages
                    .push(format!("map editor: {count} objects not spawned: {reason}"));
            }
        }
        std::mem::take(&mut self.messages)
    }

    fn queue_actions(&mut self, actions: &[String]) {
        for action in actions {
            let mut verb = String::new();
            for part in action.split(',') {
                // `load:A,B` repeats the verb for B.
                let argument = match part.split_once(':') {
                    Some((v, argument)) => {
                        verb = v.trim().to_ascii_lowercase();
                        argument
                    }
                    None => part,
                };
                self.steps.push_back(format!("{verb}:{}", argument.trim()));
            }
        }
    }

    fn run(&mut self, step: &str, rooms: &[RoomFrame], now: f64) {
        let (verb, argument) = step.split_once(':').unwrap_or((step, ""));
        let choices: Vec<&str> = argument.split('|').filter(|c| !c.is_empty()).collect();
        let pattern = match choices.len() {
            0 => "",
            n => choices[rand::thread_rng().gen_range(0..n)].trim(),
        };
        match verb {
            "load" | "l" => {
                let names: Vec<_> = self
                    .library
                    .map_names()
                    .into_iter()
                    .filter(|name| matches(pattern, name))
                    .collect();
                if names.is_empty() {
                    self.messages
                        .push(format!("map editor: no map matches \"{pattern}\""));
                }
                for name in names {
                    let message = self.load(&name, rooms).unwrap_or_else(|e| e);
                    self.messages.push(format!("map editor: {message}"));
                }
            }
            "unload" | "unl" => {
                for name in self.maps.keys().cloned().collect::<Vec<_>>() {
                    if matches(pattern, &name) {
                        self.unload(&name);
                    }
                }
            }
            "wait" | "w" if argument.parse::<u32>().is_ok() => {
                let ms = argument.parse::<u32>().unwrap_or(0);
                self.resume_at = now + f64::from(ms) / 1000.0;
            }
            _ => self
                .messages
                .push(format!("map editor: unknown action \"{step}\"")),
        }
    }
}

/// What a load left out.
#[derive(Debug, Default)]
struct Notes {
    spawned: usize,
    skipped: BTreeMap<String, usize>,
    no_room: usize,
    problems: Vec<String>,
}

impl std::fmt::Display for Notes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, " ({} objects)", self.spawned)?;
        if !self.skipped.is_empty() {
            let list: Vec<_> = self
                .skipped
                .iter()
                .map(|(kind, count)| format!("{kind} x{count}"))
                .collect();
            write!(f, "\nNot supported yet: {}", list.join(", "))?;
        }
        if self.no_room > 0 {
            write!(
                f,
                "\n{} objects have no matching room on this map",
                self.no_room
            )?;
        }
        for problem in self.problems.iter().take(5) {
            write!(f, "\n{problem}")?;
        }
        if self.problems.len() > 5 {
            write!(f, "\n... and {} more problems", self.problems.len() - 5)?;
        }
        Ok(())
    }
}

/// `PickItemType`: weighted; the list is never empty.
fn pick<'a>(items: &'a [(String, f32)], rng: &mut impl Rng) -> &'a str {
    let total: f32 = items.iter().map(|(_, weight)| weight).sum();
    let mut roll = rng.gen_range(0.0..1.0) * total;
    for (item, weight) in items {
        roll -= weight;
        if roll < 0.0 {
            return item;
        }
    }
    &items[items.len() - 1].0
}

/// `*` and `?` wildcards over a whole name.
fn matches(pattern: &str, name: &str) -> bool {
    let regex = regex::escape(pattern)
        .replace("\\*", ".*")
        .replace("\\?", ".");
    regex::Regex::new(&format!("^{regex}$")).is_ok_and(|r| r.is_match(name))
}

#[cfg(test)]
mod tests;
