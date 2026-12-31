//! `config.yml`, with the options of ProjectMER's `Config`.

use std::path::Path;

use crate::files::values;
use crate::files::yaml::Yaml;

#[derive(Debug)]
pub struct Config {
    pub enable_file_system_watcher: bool,
    pub auto_select: bool,
    pub use_always_global_coordinates: bool,
    pub backward_compatibility: bool,
    /// Whether blocks of schematics run their actions.
    pub action_enabled: bool,
    pub banned_commands_for_actions: Vec<String>,
    pub on_waiting_for_players: Vec<String>,
    pub on_round_started: Vec<String>,
    pub on_lcz_decontamination_started: Vec<String>,
    pub on_warhead_started: Vec<String>,
    pub on_warhead_stopped: Vec<String>,
    pub on_warhead_detonated: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enable_file_system_watcher: true,
            auto_select: true,
            use_always_global_coordinates: false,
            backward_compatibility: false,
            action_enabled: true,
            banned_commands_for_actions: BANNED.map(str::to_owned).to_vec(),
            on_waiting_for_players: Vec::new(),
            on_round_started: Vec::new(),
            on_lcz_decontamination_started: Vec::new(),
            on_warhead_started: Vec::new(),
            on_warhead_stopped: Vec::new(),
            on_warhead_detonated: Vec::new(),
        }
    }
}

/// `Config.BannedCommandsForActions`.
const BANNED: [&str; 10] = [
    "exit",
    "softrestart",
    "restartnextround",
    "quit",
    "ban",
    "offlineban",
    "unban",
    "setgroup",
    "executeas",
    "setspectatable",
];

/// Every option as a new file has it. What a file lacks is added to its end.
const OPTIONS: [(&str, &str); 12] = [
    (
        "enable_file_system_watcher",
        "# Show changed files by themselves: a loaded map is loaded again, a placed schematic is placed\n\
         # again. A map with unsaved changes is left alone.\n\
         enable_file_system_watcher: true\n",
    ),
    (
        "auto_select",
        "# Whether an object is selected right after it is created or pasted.\nauto_select: true\n",
    ),
    (
        "use_always_global_coordinates",
        "# New objects use world coordinates instead of belonging to a room (for a fixed map seed).\n\
         use_always_global_coordinates: false\n",
    ),
    (
        "backward_compatibility",
        "# Saving a map also writes the doors, lockers, workstations, cameras, targets, capybaras and\n\
         # tesla gates of its schematics as objects of their own, for the original MapEditorReborn.\n\
         backward_compatibility: false\n",
    ),
    (
        "action_enabled",
        "# Whether buttons and triggers of schematics run their actions.\naction_enabled: true\n",
    ),
    (
        "banned_commands_for_actions",
        "# Remote Admin commands that schematics may not run, whatever their file says.\n\
         banned_commands_for_actions:\n\
         - exit\n- softrestart\n- restartnextround\n- quit\n- ban\n- offlineban\n- unban\n\
         - setgroup\n- executeas\n- setspectatable\n",
    ),
    (
        "on_waiting_for_players",
        "# Actions, run when the event happens:\n\
         #   load:MapA            loads a map; loading it again reloads it\n\
         #   unload:MapA          unloads a map\n\
         #   load:MapA,MapB       loads both\n\
         #   load:MapA||MapB      loads one of them at random\n\
         #   load:Lcz*            loads every map with such a name (* and ? match parts of names)\n\
         #   wait:500             waits half a second before the next action\n\
         #   console:buildinfo    runs a server console command\n\
         #   console:/bc 10 Hi!   runs a Remote Admin command\n\
         # Put an action with \": \" in it in quotes. Example:\n\
         # on_round_started:\n\
         # - load:MapA\n\
         # - console:/bc 5 The map is ready\n\
         on_waiting_for_players: []\n",
    ),
    ("on_round_started", "on_round_started: []\n"),
    (
        "on_lcz_decontamination_started",
        "on_lcz_decontamination_started: []\n",
    ),
    ("on_warhead_started", "on_warhead_started: []\n"),
    ("on_warhead_stopped", "on_warhead_stopped: []\n"),
    ("on_warhead_detonated", "on_warhead_detonated: []\n"),
];

/// ProjectMER writes this name with a Cyrillic letter in it.
const BACKWARD_ALIAS: &str = "backward_\u{441}ompatibility";

/// Options for what this server does not have, by the value that asks for nothing.
const UNSUPPORTED: [(&str, &str); 2] = [
    ("use_client_side_static_toys", "false"),
    ("light_disabling_radius_scp2176", "16"),
];

impl Config {
    /// Reads the file, creating it or adding the options it lacks. Also returns what to tell
    /// the owner about it.
    pub fn open(path: &Path) -> Result<(Self, Vec<String>), String> {
        let error = |e: std::io::Error| e.to_string();
        let mut text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                "# The built-in map editor. Changes apply from the next round.\n".to_owned()
            }
            Err(e) => return Err(error(e)),
        };
        let yaml = Yaml::parse(&text)?;
        let has = |key: &str| {
            yaml.get(key).is_some()
                || (key == "backward_compatibility" && yaml.get(BACKWARD_ALIAS).is_some())
        };
        let missing: Vec<_> = OPTIONS.iter().filter(|(key, _)| !has(key)).collect();
        if !missing.is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            for (_, option) in missing {
                text.push_str(option);
            }
            std::fs::write(path, &text).map_err(error)?;
        }
        Ok(Self::read(&yaml))
    }

    fn actions_mut(&mut self) -> [(&'static str, &mut Vec<String>); 6] {
        [
            ("on_waiting_for_players", &mut self.on_waiting_for_players),
            ("on_round_started", &mut self.on_round_started),
            (
                "on_lcz_decontamination_started",
                &mut self.on_lcz_decontamination_started,
            ),
            ("on_warhead_started", &mut self.on_warhead_started),
            ("on_warhead_stopped", &mut self.on_warhead_stopped),
            ("on_warhead_detonated", &mut self.on_warhead_detonated),
        ]
    }

    fn read(yaml: &Yaml) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let default = Self::default();
        let mut flag = |key: &str, default: bool| match yaml.get(key).and_then(Yaml::text) {
            Some(text) => values::boolean(text).unwrap_or_else(|| {
                problems.push(format!("{key}: \"{text}\" is not true or false"));
                default
            }),
            None => default,
        };
        let mut config = Self {
            enable_file_system_watcher: flag(
                "enable_file_system_watcher",
                default.enable_file_system_watcher,
            ),
            auto_select: flag("auto_select", default.auto_select),
            use_always_global_coordinates: flag("use_always_global_coordinates", false),
            backward_compatibility: flag("backward_compatibility", false)
                || flag(BACKWARD_ALIAS, false),
            action_enabled: flag("action_enabled", default.action_enabled),
            ..default
        };
        if let Some(banned) = yaml.get("banned_commands_for_actions") {
            let names = banned.items().iter().filter_map(Yaml::text);
            config.banned_commands_for_actions = names.map(str::to_owned).collect();
        }
        for (key, actions) in config.actions_mut() {
            for item in yaml.get(key).map(Yaml::items).unwrap_or_default() {
                match item.text() {
                    Some(text) => actions.push(text.to_owned()),
                    None => problems.push(format!(
                        "{key}: put an action with \": \" in it in quotes: - \"console:/bc 5 Note: hi\""
                    )),
                }
            }
        }
        for (key, idle) in UNSUPPORTED {
            let value = yaml.get(key).and_then(Yaml::text);
            let same = |value: &str| {
                value.eq_ignore_ascii_case(idle)
                    || values::number(value).is_some_and(|v| Some(v) == values::number(idle))
            };
            if value.is_some_and(|value| !same(value)) {
                problems.push(format!("{key} is not supported yet and does nothing"));
            }
        }
        (config, problems)
    }
}
