//! Built-in map editor, a port of the ProjectMER (MapEditorReborn) plugin: schematics and maps
//! in its file formats, placed from Remote Admin with `mp`.
//!
//! Objects are spawned flattened: every toy gets its world pose and no parent, so a schematic
//! costs exactly its visible blocks. Spawning is spread over ticks. The state belongs to the
//! round's `Session`: like ProjectMER, a new round starts with no maps, and `config.yml` can
//! load some again.

mod edit;
mod fields;
mod gameplay;
mod indicators;
mod library;
mod live;
mod map;
mod math;
mod obj;
mod placed;
mod schematic;
mod tool_gun;
mod transform;
mod values;
mod yaml;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use rand::Rng;

pub use edit::{Look, Part as TransformPart, Surface};
pub use gameplay::Teleported;
use library::{Library, checked};
use live::{Live, Part, Spawner};
pub use live::{Pose, Spawned, Work};
pub use map::CREATABLE;
use map::{Anchor, Body};
pub use placed::PlacedKind;
pub use tool_gun::{Hud, Mode, SCHEMATIC_SETTING, Setting, settings};
use transform::Transform;
pub use values::parse_html_color;
use yaml::Yaml;

use math::{Vec3, add};

/// The options after the file of `mp objimport`, and whether to overwrite.
fn mesh_options(args: &[&str]) -> Result<(obj::Options, bool), String> {
    let mut options = obj::Options {
        scale: 1.0,
        flip: true,
        solid: false,
    };
    let mut overwrite = false;
    for arg in args {
        match arg.to_ascii_lowercase().as_str() {
            "solid" => options.solid = true,
            "noflip" => options.flip = false,
            "overwrite" => overwrite = true,
            text => {
                options.scale = text
                    .replace(',', ".")
                    .parse()
                    .ok()
                    .filter(|scale| (0.0001..=10_000.0).contains(scale))
                    .ok_or_else(|| format!("\"{arg}\" isn't a valid scale or option."))?;
            }
        }
    }
    Ok((options, overwrite))
}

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

/// Whoever edits: a connection.
pub type User = i32;

/// Names only the game knows.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// `ItemType`.
    pub items: Vec<String>,
    /// `RoleTypeId` with each role's color.
    pub roles: Vec<(String, [f32; 4])>,
}

fn target(kind: i32) -> PlacedKind {
    match kind {
        0 => PlacedKind::SportTarget,
        1 => PlacedKind::DboyTarget,
        _ => PlacedKind::BinaryTarget,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Toy(PlacedKind),
    Pickup {
        /// `ItemType` name or number.
        item: String,
        /// Percent.
        chance: f32,
        locked: bool,
    },
    Door(DoorSpec),
    Tesla(TeslaSpec),
    Generator(GeneratorSpec),
}

/// A door as a map describes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorSpec {
    /// ProjectMER's `DoorType`, 0 to 11.
    pub kind: i32,
    pub open: bool,
    pub locked: bool,
    /// `DoorPermissionFlags`.
    pub permissions: u16,
    /// Every permission is needed, not just one.
    pub require_all: bool,
}

/// A tesla gate as a map describes it. Below zero is the game's own value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeslaSpec {
    pub trigger_range: f32,
    pub idle_range: f32,
    pub windup_time: f32,
    pub cooldown_time: f32,
}

impl Default for TeslaSpec {
    fn default() -> Self {
        Self {
            trigger_range: -1.0,
            idle_range: -1.0,
            windup_time: -1.0,
            cooldown_time: -1.0,
        }
    }
}

/// An SCP-079 generator as a map describes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorSpec {
    /// Seconds.
    pub activation_time: f32,
    pub deactivation_time: f32,
    pub open: bool,
    pub unlocked: bool,
    pub engaged: bool,
    pub activating: bool,
    /// `DoorPermissionFlags`.
    pub permissions: u16,
}

impl Default for GeneratorSpec {
    fn default() -> Self {
        Self {
            activation_time: 125.0,
            deactivation_time: 125.0,
            open: false,
            unlocked: false,
            engaged: false,
            activating: false,
            permissions: 256,
        }
    }
}

/// One object to spawn, in world space.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub content: Content,
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub scale: Vec3,
    pub smoothing: u8,
    pub is_static: bool,
}

/// A room objects can be anchored to.
#[derive(Clone, Debug)]
pub struct RoomFrame {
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

#[derive(Debug, Default)]
struct LoadedMap {
    data: Yaml,
    dirty: bool,
    live: Vec<Live>,
}

#[derive(Debug, Default)]
pub struct MapEditor {
    library: Library,
    maps: BTreeMap<String, LoadedMap>,
    rooms: Vec<RoomFrame>,
    has_facility: bool,
    catalog: Catalog,
    spawner: Spawner,
    /// Every object shows its indicator, not only those just created.
    marks: bool,
    users: HashMap<User, edit::UserState>,
    guns: HashMap<u16, usize>,
    /// Who stands in which teleport: object id and room.
    inside: HashSet<(String, usize, User)>,
    teleported: HashMap<(String, User), f64>,
    auto_select: bool,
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
# Whether an object made with the ToolGun or paste is selected right away.
auto_select: true
";

impl MapEditor {
    /// Opens (and creates) the editor's folder. Problems are reported by the first update.
    pub fn open(root: PathBuf) -> Self {
        let library = Library::new(root);
        let mut editor = Self {
            auto_select: true,
            ..Self::default()
        };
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
                editor.auto_select = config
                    .get("auto_select")
                    .and_then(Yaml::text)
                    .and_then(values::boolean)
                    .unwrap_or(true);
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

    /// The rooms and names of this round's facility.
    pub fn set_facility(&mut self, rooms: Vec<RoomFrame>, catalog: Catalog) {
        self.rooms = rooms;
        self.catalog = catalog;
        self.has_facility = true;
    }

    pub fn has_facility(&self) -> bool {
        self.has_facility
    }

    pub fn load(&mut self, name: &str) -> Result<String, String> {
        let data = self.library.read_map(name)?;
        self.unload(name);
        let mut notes = Notes::default();
        for (section, objects) in data.entries() {
            if !map::SECTIONS.contains(&section.as_str()) && !objects.entries().is_empty() {
                *notes.skipped.entry(section.clone()).or_default() += objects.entries().len();
            }
        }
        for section in map::SECTIONS {
            for (id, entry) in data.get(section).map(Yaml::entries).unwrap_or_default() {
                match self.show(name, section, id, entry) {
                    Ok(shown) => notes.add(shown),
                    Err(e) => notes.problems.push(e),
                }
            }
        }
        let map = self.maps.entry(name.to_owned()).or_default();
        map.data = data;
        map.dirty = false;
        Ok(format!("{name} map has been loaded!{notes}"))
    }

    /// Brings what the world has of one map object in line with its entry.
    fn show(&mut self, map: &str, section: &str, id: &str, entry: &Yaml) -> Result<Shown, String> {
        let (anchor, body) = map::object(section, entry).map_err(|e| format!("{id}: {e}"))?;
        let schematic = match &body {
            Body::Schematic(name) => Some(self.library.read_schematic(name)?),
            _ => None,
        };
        let frames: Vec<_> = frames(&anchor, &self.rooms)
            .into_iter()
            .map(|room| room.child(anchor.position, anchor.rotation, anchor.scale))
            .collect();
        let mut shown = Shown {
            rooms: frames.len(),
            ..Shown::default()
        };
        let mut placements = Vec::new();
        for &at in &frames {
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
                Body::Schematic(_) => schematic.as_ref().expect("read above").place(
                    at,
                    &mut placements,
                    &mut shown.skipped,
                ),
                Body::PlayerSpawn { .. } | Body::Teleport { .. } => {}
            }
        }
        shown.spawned = match body {
            Body::PlayerSpawn { .. } | Body::Teleport { .. } => frames.len(),
            _ => placements.len(),
        };
        let live = &mut self.maps.entry(map.to_owned()).or_default().live;
        let index = live.iter().position(|l| l.id == id).unwrap_or_else(|| {
            live.push(Live {
                id: id.to_owned(),
                ..Live::default()
            });
            live.len() - 1
        });
        let live = &mut live[index];
        live.frames = frames;
        live.object = Some(body);
        live.scale = anchor.scale;
        self.spawner
            .replace(map, id, Part::Body, &mut live.body, placements);
        self.show_marks(map, id);
        Ok(shown)
    }

    fn show_marks(&mut self, map: &str, id: &str) {
        let Some(live) = self
            .maps
            .get_mut(map)
            .and_then(|m| m.live.iter_mut().find(|l| l.id == id))
        else {
            return;
        };
        let marks = match &live.object {
            Some(body) if self.marks || live.marked => {
                indicators::of(body, &live.frames, live.scale, &self.catalog)
            }
            _ => Vec::new(),
        };
        self.spawner
            .replace(map, id, Part::Marks, &mut live.marks, marks);
    }

    /// `mp indicators`.
    pub fn toggle_indicators(&mut self) -> &'static str {
        let shown = self
            .maps
            .values()
            .any(|map| map.live.iter().any(|live| !live.marks.is_empty()));
        self.marks = !shown;
        let mut ids = Vec::new();
        for (name, map) in &mut self.maps {
            for live in &mut map.live {
                live.marked = false;
                ids.push((name.clone(), live.id.clone()));
            }
        }
        for (map, id) in ids {
            self.show_marks(&map, &id);
        }
        if shown {
            "Removed all indicators!"
        } else {
            "Indicators have been shown!"
        }
    }

    pub fn unload(&mut self, name: &str) -> bool {
        let Some(map) = self.maps.remove(name) else {
            return false;
        };
        for live in map.live {
            self.spawner.retire(name, live);
        }
        true
    }

    pub fn unload_all(&mut self) {
        for name in self.maps.keys().cloned().collect::<Vec<_>>() {
            self.unload(&name);
        }
    }

    /// The map object a spawned toy belongs to.
    pub fn owner_of(&self, toy: u32) -> Option<&str> {
        self.maps
            .values()
            .flat_map(|map| &map.live)
            .find(|live| live.body.has(toy) || live.marks.has(toy))
            .map(|live| live.id.as_str())
    }

    /// Merges the untitled map into `name`, writes it and loads the result.
    pub fn save(&mut self, name: &str) -> Result<String, String> {
        checked(name)?;
        if name.eq_ignore_ascii_case(UNTITLED) {
            return Err("This map name is reserved for internal use!".to_owned());
        }
        let data = self.merged(name)?;
        self.library.write_map(name, &data)?;
        self.unload(UNTITLED);
        self.rename_history(UNTITLED, name, None);
        self.load(name)?;
        Ok(format!("Map named {name} has been successfully saved!"))
    }

    /// What `mp save` would write.
    fn merged(&self, name: &str) -> Result<Yaml, String> {
        let mut data = match self.maps.get(name) {
            Some(map) => map.data.clone(),
            None if self.library.map_path(name).exists() => self.library.read_map(name)?,
            None => Yaml::default(),
        };
        if let Some(untitled) = self.maps.get(UNTITLED) {
            merge(&mut data, &untitled.data);
        }
        Ok(data)
    }

    /// `mp objimport`: a mesh file as a schematic of triangles.
    pub fn import_mesh(&mut self, args: &[&str]) -> Result<String, String> {
        const USAGE: &str = "Usage: mp objimport <file> [scale] [solid] [noflip] [overwrite]\n\
            file: a .obj in the Schematics folder\n\
            scale: multiplies the size (default 1)\n\
            solid: uses shapes 5 cm thick\n\
            noflip: does not mirror the model\n\
            overwrite: replaces the schematic with this name";
        if args.is_empty() {
            return Err(USAGE.to_owned());
        }
        // Names may contain spaces and end like an option ("house 2"): the longest that is a
        // file wins.
        let meshes = self.library.meshes();
        let mut problem = None;
        let mut chosen = None;
        for split in (1..=args.len()).rev() {
            let name = args[..split].join(" ").to_lowercase();
            let Some(path) = meshes.get(name.strip_suffix(".obj").unwrap_or(&name)) else {
                continue;
            };
            match mesh_options(&args[split..]) {
                Ok(options) => {
                    chosen = Some((path, options));
                    break;
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        let Some((path, (options, overwrite))) = chosen else {
            return Err(problem.unwrap_or_else(|| {
                format!(
                    "Couldn't find an .obj file for \"{}\" in {}",
                    args.join(" "),
                    self.library.schematics().display()
                )
            }));
        };
        let (name, imported) = self.library.import_mesh(path, options, overwrite)?;
        let skipped = match imported.skipped {
            0 => String::new(),
            count => format!(" ({count} too thin, left out)"),
        };
        Ok(format!(
            "Created schematic {name}: {} triangles -> {} primitives ({} quads, {} \
             triangles){skipped}. Spawn it with: mp create {name}",
            imported.triangles,
            imported.primitives,
            imported.quads,
            imported.primitives - imported.quads
        ))
    }

    /// `mp merge`: several map files in one.
    pub fn merge(&mut self, output: &str, inputs: &[&str]) -> Result<String, String> {
        checked(output)?;
        if output.eq_ignore_ascii_case(UNTITLED) {
            return Err("This map name is reserved for internal use!".to_owned());
        }
        let mut data = Yaml::default();
        for input in inputs {
            merge(&mut data, &self.library.read_map(input)?);
        }
        self.library.write_map(output, &data)?;
        Ok(format!(
            "You've successfully merged {} maps into one!",
            inputs.len()
        ))
    }

    /// `mp diff`: what saving to `name` would change in its file.
    pub fn diff(&self, name: Option<&str>) -> Result<String, String> {
        let name = match name {
            Some(name) => name,
            None => {
                let loaded: Vec<&String> = self.maps.keys().filter(|n| *n != UNTITLED).collect();
                match *loaded {
                    [name] => name.as_str(),
                    [] => return Err("No map is loaded. Usage: mp diff <map>".to_owned()),
                    _ => return Err("More than one map is loaded. Usage: mp diff <map>".to_owned()),
                }
            }
        };
        checked(name)?;
        let new = self.merged(name)?;
        let old = if self.library.map_path(name).exists() {
            self.library.read_map(name)?
        } else {
            Yaml::default()
        };
        let mut lines = Vec::new();
        let object = |data: &Yaml, section: &str, id: &str| {
            data.get(section)
                .and_then(|objects| objects.get(id))
                .cloned()
        };
        for (section, objects) in new.entries() {
            for (id, entry) in objects.entries() {
                match object(&old, section, id) {
                    None => lines.push(format!("\n<color=green>+ {section} {id}</color>")),
                    Some(before) if before != *entry => lines.push(format!(
                        "\n<color=yellow>~ {section} {id}</color>{}",
                        fields::changes(section, &before, entry)
                    )),
                    Some(_) => {}
                }
            }
        }
        for (section, objects) in old.entries() {
            for (id, _) in objects.entries() {
                if object(&new, section, id).is_none() {
                    lines.push(format!("\n<color=red>- {section} {id}</color>"));
                }
            }
        }
        if lines.is_empty() {
            return Ok(format!("{name} has no unsaved changes."));
        }
        Ok(format!("Unsaved changes of {name}:{}", lines.concat()))
    }

    /// Runs the configured actions that are due, then hands out this tick's work.
    pub fn work(&mut self, round_started: bool, now: f64) -> Work {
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
            self.run(&step, now);
        }
        self.spawner.take(&self.maps)
    }

    /// Whether [`MapEditor::work`] has anything to do.
    pub fn is_idle(&self, round_started: bool) -> bool {
        self.opened
            && (self.round_started || !round_started)
            && self.steps.is_empty()
            && self.spawner.is_idle()
            && self.messages.is_empty()
    }

    /// Records the outcome of every placement of `work`, in order. Returns console messages.
    pub fn finish(&mut self, work: Work, results: Vec<Spawned>) -> Vec<String> {
        for ((job, _), result) in work.jobs.into_iter().zip(results) {
            if let Spawned::Failed(e) = &result {
                *self.failures.entry(e.clone()).or_default() += 1;
            }
            self.spawner.landed(&mut self.maps, &job, result);
        }
        if self.spawner.nothing_queued() {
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

    fn run(&mut self, step: &str, now: f64) {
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
                    let message = self.load(&name).unwrap_or_else(|e| e);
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

/// Adds a map's objects to another's; the same id is replaced.
fn merge(data: &mut Yaml, from: &Yaml) {
    for (section, objects) in from.entries() {
        let target = data.section_mut(section);
        for (id, object) in objects.entries() {
            match target.iter_mut().find(|(key, _)| key == id) {
                Some((_, old)) => *old = object.clone(),
                None => target.push((id.clone(), object.clone())),
            }
        }
    }
}

/// What showing one object did.
#[derive(Debug, Default)]
struct Shown {
    rooms: usize,
    spawned: usize,
    skipped: BTreeMap<&'static str, usize>,
}

/// What a load left out.
#[derive(Debug, Default)]
struct Notes {
    spawned: usize,
    skipped: BTreeMap<String, usize>,
    no_room: usize,
    problems: Vec<String>,
}

impl Notes {
    fn add(&mut self, shown: Shown) {
        self.spawned += shown.spawned;
        self.no_room += usize::from(shown.rooms == 0);
        for (kind, count) in shown.skipped {
            *self.skipped.entry(kind.to_owned()).or_default() += count;
        }
    }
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
