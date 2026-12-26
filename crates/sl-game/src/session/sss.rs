//! `ServerSpecificSettingsSync` and `SSExampleImplementationBase`: the server-specific settings
//! runtime and the six implementation examples the `sssimplementationexample` RA command
//! activates. The spawner examples are the vanilla network paths that edit admin toys after
//! spawn (`SSPrimitiveSpawnerExample`, `SSLightSpawnerExample`).

use std::collections::HashMap;
use std::sync::OnceLock;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use sl_admin::PermissionsHandler;
use sl_admin::permissions::perm;
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_physics::Filter;

use super::Session;
use super::plugins::settings::{PluginSettings, SettingAnswer};
use crate::admin_toys::ToyKind;
use crate::damage::{DamageHandler, translation};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, ray_capsule, scale, sqr_distance};
use crate::inventory::item;
use crate::players::Players;
use crate::roles::{is_enemy, is_human, role, role_display_name};
use crate::sss::{
    self, ENTRIES_PACK, Kind, ResponseMode, Setting, UPDATE_MESSAGE, UserValue, VERSION,
};

/// `SLRUSTED_SSS_TRACE=1`: log every SSS message (activation, packs, responses, disconnect
/// reasons) with ids, type codes, sizes and field counts. Off by default; the SSS path is
/// event-driven, so this never logs per game tick.
fn sss_trace() -> bool {
    static TRACE: OnceLock<bool> = OnceLock::new();
    *TRACE.get_or_init(|| std::env::var("SLRUSTED_SSS_TRACE").as_deref() == Ok("1"))
}

/// A one-line summary of a settings list for the trace: counts per type.
fn settings_summary(settings: &[Setting]) -> String {
    let mut counts = [0usize; 8];
    for s in settings {
        counts[s.kind.type_code() as usize] += 1;
    }
    format!(
        "{} settings (group {} keybind {} dropdown {} twobuttons {} slider {} plaintext {} button {} textarea {})",
        settings.len(),
        counts[0],
        counts[1],
        counts[2],
        counts[3],
        counts[4],
        counts[5],
        counts[6],
        counts[7]
    )
}

/// `SSExampleImplementationBase.AllExamples`, in order.
pub const EXAMPLE_NAMES: [&str; 6] = [
    "All fields demo (no functionality)",
    "Abilities Extension",
    "Different types of Text Areas",
    "Multiple pages demo",
    "Primitive Spawner",
    "Light Spawner",
];

/// `KeyCode.H` / `KeyCode.Y` (UnityEngine.CoreModule).
const KEY_H: i32 = 104;
const KEY_Y: i32 = 121;

/// `SSAbilitiesExample.HealAllyHp` / `HealAllyRange`.
const HEAL_ALLY_HP: f32 = 50.0;
const HEAL_ALLY_RANGE: f32 = 3.5;
/// `SSAbilitiesExample.BoostIntensity` / `BoostHealthDrain`.
const BOOST_INTENSITY: u8 = 60;
const BOOST_HEALTH_DRAIN: f32 = 5.0;

/// `SSPrimitiveSpawnerExample.ExampleId`.
mod primitive_id {
    pub const CONFIRM: i32 = 0;
    pub const DESTROY_ALL: i32 = 1;
    pub const TYPE: i32 = 2;
    pub const COLOR_PRESET: i32 = 3;
    pub const COLOR_FIELD: i32 = 4;
    pub const OPACITY: i32 = 5;
    pub const COLLISIONS: i32 = 6;
    pub const RENDERER: i32 = 7;
    pub const COLOR_INFO: i32 = 8;
    pub const SCALE_X: i32 = 9;
    pub const SCALE_Y: i32 = 10;
    pub const SCALE_Z: i32 = 11;
}

/// `SSLightSpawnerExample.ExampleId`.
mod light_id {
    pub const INTENSITY: i32 = 0;
    pub const RANGE: i32 = 1;
    pub const COLOR_PRESET: i32 = 2;
    pub const CUSTOM_COLOR: i32 = 3;
    pub const COLOR_INFO: i32 = 4;
    pub const SHADOW_TYPE: i32 = 5;
    pub const SHADOW_STRENGTH: i32 = 6;
    pub const LIGHT_TYPE: i32 = 7;
    pub const LIGHT_SHAPE: i32 = 8;
    pub const SPOT_ANGLE: i32 = 9;
    pub const INNER_SPOT_ANGLE: i32 = 10;
    pub const CONFIRM: i32 = 11;
    pub const DESTROY_ALL: i32 = 12;
}

/// The nine colour presets of both spawner examples (`Color.white` … `Color.magenta`, from
/// UnityEngine.CoreModule).
const COLOR_PRESETS: [(&str, [f32; 4]); 9] = [
    ("White", [1.0, 1.0, 1.0, 1.0]),
    ("Black", [0.0, 0.0, 0.0, 1.0]),
    ("Gray", [0.5, 0.5, 0.5, 1.0]),
    ("Red", [1.0, 0.0, 0.0, 1.0]),
    ("Green", [0.0, 1.0, 0.0, 1.0]),
    ("Blue", [0.0, 0.0, 1.0, 1.0]),
    ("Yellow", [1.0, 47.0 / 51.0, 0.015686275, 1.0]),
    ("Cyan", [0.0, 1.0, 1.0, 1.0]),
    ("Magenta", [1.0, 0.0, 1.0, 1.0]),
];

/// `Misc.ToHex`: `#RRGGBBAA` of the `Color32` cast (`Mathf.Round(Clamp01(c) * 255)`, ties to even).
fn color_hex(c: [f32; 4]) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8;
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        byte(c[0]),
        byte(c[1]),
        byte(c[2]),
        byte(c[3])
    )
}

/// `Color.ToString()` (`RGBA({0:F3}, …)`, invariant).
fn color_string(c: [f32; 4]) -> String {
    format!("RGBA({:.3}, {:.3}, {:.3}, {:.3})", c[0], c[1], c[2], c[3])
}

/// `Vector3.ToString()` (`({0:F2}, …)`, invariant).
fn vec3_string(v: Vec3) -> String {
    format!("({:.2}, {:.2}, {:.2})", v[0], v[1], v[2])
}

fn header(label: &str) -> Setting {
    Setting::new(
        None,
        label,
        Kind::GroupHeader {
            reduced_padding: false,
        },
    )
}

/// The spawner examples' `SSSliderSetting(…, "0.00", "x{0}", …, isServerOnly: true)`.
fn slider(id: i32, label: &str, min: f32, max: f32, default: f32) -> Setting {
    Setting::new(
        Some(id),
        label,
        Kind::Slider {
            default: default.clamp(min, max),
            min,
            max,
            integer: false,
            value_format: "0.00".into(),
            display_format: "x{0}".into(),
        },
    )
    .server_only()
}

fn button(id: Option<i32>, label: impl Into<String>, text: &str, hold: f32) -> Setting {
    Setting::new(
        id,
        label,
        Kind::Button {
            hold_time: hold,
            button_text: text.into(),
        },
    )
}

fn dropdown(id: Option<i32>, label: &str, options: Vec<String>, entry_type: u8) -> Setting {
    Setting::new(
        id,
        label,
        Kind::Dropdown {
            options,
            default_index: 0,
            entry_type,
        },
    )
}

fn preset_names() -> Vec<String> {
    COLOR_PRESETS.iter().map(|(n, _)| (*n).to_owned()).collect()
}

/// The state of one activated example (`_activeExample`'s fields).
#[derive(Default)]
struct ExampleState {
    /// The settings list (`_allSettings`), rebuilt on changes.
    settings: Vec<Setting>,
    /// `_anySpawned`: the destroy-all section was appended.
    any_spawned: bool,
    /// `SSPagesExample._lastSentPages`.
    last_pages: HashMap<ConnectionId, i32>,
    /// `SSPagesExample`'s combined pages (selector section + header + own entries).
    pages: Vec<Vec<Setting>>,
    /// `SSAbilitiesExample._activeSpeedBoosts`.
    speed_boosts: Vec<ConnectionId>,
    /// `SSTextAreaExample._responseScan` / `_requestScanButton` ids.
    scan_area: Option<i32>,
    scan_button: Option<i32>,
    /// `SSPagesExample._pageSelectorDropdown`'s id.
    page_selector: Option<i32>,
    /// `SSLightSpawnerExample.Activate`'s starting values.
    light_intensity: f32,
    light_range: f32,
    shadow_strength: f32,
    spot_angle: f32,
    inner_spot_angle: f32,
}

/// `ServerSpecificSettingsSync`'s server side: the defined settings, the per-user values and the
/// active implementation example.
pub(crate) struct Sss {
    /// `DefinedSettings` (the example's list, or empty).
    defined: Vec<Setting>,
    /// `ReceivedUserSettings`: per user, setting id → value.
    values: HashMap<ConnectionId, HashMap<i32, UserValue>>,
    /// `ReceivedUserStatuses`: the client's version and tab state.
    statuses: HashMap<ConnectionId, (i32, bool)>,
    /// `_activeExample`'s index into `AllExamples`.
    active: Option<usize>,
    state: ExampleState,
    /// `SendOnJoinFilter`: null (send) by default, false while a spawner example is active.
    send_on_join: bool,
    plugins: PluginSettings,
}

impl Default for Sss {
    fn default() -> Self {
        Self {
            defined: Vec::new(),
            values: HashMap::new(),
            statuses: HashMap::new(),
            active: None,
            state: ExampleState::default(),
            send_on_join: true,
            plugins: PluginSettings::default(),
        }
    }
}

impl Session {
    /// `PlayerAuthenticationManager.OnInstanceModeChanged`: the pack goes to a player once they
    /// authenticate, unless the active example's `SendOnJoinFilter` refuses it.
    pub fn sss_on_authenticated(
        &mut self,
        conn: ConnectionId,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if sss_trace() {
            eprintln!(
                "SSS join conn {conn}: active {:?}, send_on_join {}",
                self.sss.active, self.sss.send_on_join
            );
        }
        if self.sss.send_on_join {
            let defined = self.sss.defined.clone();
            self.sss_send_pack(conn, &defined, server, now);
        }
    }

    /// `ReferenceHub.OnPlayerRemoved`: the user's values and status are dropped.
    pub(crate) fn sss_forget(&mut self, conn: ConnectionId) {
        self.sss.values.remove(&conn);
        self.sss.statuses.remove(&conn);
        self.sss.plugins.forget(conn);
        self.sss.state.last_pages.remove(&conn);
        self.sss.state.speed_boosts.retain(|c| *c != conn);
    }

    /// `ServerSpecificSettingsSync.IsTabOpenForUser` / `GetUserVersion`.
    pub fn sss_user_status(&self, conn: ConnectionId) -> Option<(i32, bool)> {
        self.sss.statuses.get(&conn).copied()
    }

    /// `SSSExampleCommand.TryActivateExample`. Returns the command's response.
    pub fn sss_activate(
        &mut self,
        index: usize,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> (bool, String) {
        let Some(name) = EXAMPLE_NAMES.get(index) else {
            return (false, format!("Index {index} out of range."));
        };
        if self.sss.active == Some(index) {
            return (
                false,
                "This example is already active. Use the 'stop' argument to deactivate.".into(),
            );
        }
        if self.sss.active.is_some() {
            return (
                false,
                "Another example is already active. Use the 'stop' argument to deactivate.".into(),
            );
        }
        self.sss.active = Some(index);
        self.sss.state = ExampleState::default();
        self.sss_activate_example(index, players, server, now);
        if sss_trace() {
            eprintln!(
                "SSS activate example {index} ({name}): {}",
                settings_summary(&self.sss.defined)
            );
        }
        (true, format!("{name} activated."))
    }

    /// `SSExampleImplementationBase.TryDeactivateExample`.
    pub fn sss_deactivate(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> (bool, String) {
        let Some(index) = self.sss.active else {
            return (false, "No example implementation active.".into());
        };
        let name = EXAMPLE_NAMES[index];
        // `Deactivate`: the abilities' boosts go off.
        if index == 1 {
            let boosted = std::mem::take(&mut self.sss.state.speed_boosts);
            for conn in boosted {
                self.sss_set_boost(conn, false, players, world, now);
            }
        }
        self.sss.active = None;
        self.sss.send_on_join = true;
        self.sss.defined.clear();
        self.sss.state = ExampleState::default();
        // `DefinedSettings = null; SendToAll()`: an empty pack hides the tab.
        self.sss_send_to_all(players, server, now);
        (true, format!("{name} successfully deactivated."))
    }

    fn sss_activate_example(
        &mut self,
        index: usize,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.sss.send_on_join = true;
        match index {
            0 => self.sss_fields_demo(),
            1 => self.sss_abilities(),
            2 => self.sss_text_areas(),
            3 => self.sss_pages(),
            4 => {
                self.sss.state.settings = self.sss_primitive_settings();
                self.sss.send_on_join = false;
                let permissions = self.sss_permissions(players);
                self.sss_resend_spawner(ToyKind::PrimitiveObject, &permissions, server, now);
                return;
            }
            5 => {
                self.sss.state.light_intensity = 1.0;
                self.sss.state.light_range = 10.0;
                self.sss.state.shadow_strength = 0.0;
                self.sss.state.spot_angle = 30.0;
                self.sss.state.inner_spot_angle = 0.0;
                self.sss.state.settings = self.sss_light_settings();
                self.sss.send_on_join = false;
                let permissions = self.sss_permissions(players);
                self.sss_resend_spawner(ToyKind::LightSource, &permissions, server, now);
                return;
            }
            _ => {}
        }
        self.sss.defined = self.sss.state.settings.clone();
        self.sss_send_to_all(players, server, now);
    }

    /// `SSFieldsDemoExample.Activate`: every setting type, no functionality.
    fn sss_fields_demo(&mut self) {
        let options = || {
            ["Option 1", "Option 2", "Option 3", "Option 4"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<_>>()
        };
        let keybind = |label: &str, hint: Option<&str>, collection: u8| {
            let s = Setting::new(
                None,
                label,
                Kind::Keybind {
                    prevent_gui: true,
                    allow_spectator: true,
                    suggested_key: 0,
                },
            )
            .collection(collection);
            match hint {
                Some(h) => s.hint(h),
                None => s,
            }
        };
        let two_buttons = |label: &str, hint: Option<&str>, collection: u8| {
            let s = Setting::new(
                None,
                label,
                Kind::TwoButtons {
                    option_a: "Option A".into(),
                    option_b: "Option B".into(),
                    default_is_b: false,
                },
            )
            .collection(collection);
            match hint {
                Some(h) => s.hint(h),
                None => s,
            }
        };
        let plain = |label: &str, hint: Option<&str>, collection: u8| {
            let s = Setting::new(
                None,
                label,
                Kind::Plaintext {
                    default_text: None,
                    placeholder: "...".into(),
                    char_limit: 64,
                    content_type: 0,
                },
            )
            .collection(collection);
            match hint {
                Some(h) => s.hint(h),
                None => s,
            }
        };
        let slider_plain = |label: &str, hint: Option<&str>, collection: u8| {
            let s = Setting::new(
                None,
                label,
                Kind::Slider {
                    default: 0.0,
                    min: 0.0,
                    max: 1.0,
                    integer: false,
                    value_format: "0.##".into(),
                    display_format: "{0}".into(),
                },
            )
            .collection(collection);
            match hint {
                Some(h) => s.hint(h),
                None => s,
            }
        };
        let drop = |label: &str, entry_type: u8, hint: Option<&str>, collection: u8| {
            let s = dropdown(None, label, options(), entry_type).collection(collection);
            match hint {
                Some(h) => s.hint(h),
                None => s,
            }
        };
        let text_area = |content: &str, foldout: u8| {
            Setting::new(
                None,
                content,
                Kind::TextArea {
                    foldout,
                    alignment: 257,
                },
            )
        };
        self.sss.state.settings = vec![
            header("GroupHeader"),
            two_buttons("TwoButtonsSetting", None, u8::MAX),
            text_area("TextArea", 0),
            text_area(
                "Multiline collapsable TextArea.\nLorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.",
                4,
            ),
            slider_plain("SliderSetting", None, u8::MAX),
            plain("Plaintext", None, u8::MAX),
            keybind("KeybindSetting", None, u8::MAX),
            drop("DropdownSetting", 0, None, u8::MAX),
            drop("Scrollable DropdownSetting", 1, None, u8::MAX),
            button(None, "Button", "Press me!", 0.0),
            header("Hints").hint("Group headers are used to separate settings into subcategories."),
            two_buttons(
                "Another TwoButtonsSetting",
                Some("Two Buttons are used to store Boolean values."),
                u8::MAX,
            ),
            slider_plain(
                "Another SliderSetting",
                Some("Sliders store a numeric value within a defined range."),
                u8::MAX,
            ),
            plain(
                "Another Plaintext",
                Some("Plaintext fields store any provided text."),
                u8::MAX,
            ),
            keybind(
                "Another KeybindSetting",
                Some("Allows checking if the player is currently holding the action key."),
                u8::MAX,
            ),
            drop(
                "Another DropdownSetting",
                0,
                Some("Stores an integer value between 0 and the length of options minus 1."),
                u8::MAX,
            ),
            drop(
                "Another Scrollable DropdownSetting",
                1,
                Some(
                    "Alternative to dropdown. API is the same as in regular dropdown, but the client-side entry behaves differently.",
                ),
                u8::MAX,
            ),
            button(None, "Another Button", "Press me! (again)", 0.0)
                .hint("Triggers an event whenever it is pressed."),
            header("Collections"),
            text_area(
                "Settings assigned with the same CollectionId are shared between servers with the same IP",
                0,
            ),
            two_buttons("Shared TwoButtonsSetting", None, 0),
            slider_plain("Shared SliderSetting", None, 0),
            plain("Shared Plaintext", None, 0),
            keybind("Shared KeybindSetting", None, 0),
            drop("Shared DropdownSetting", 0, None, 0),
            drop("Shared Scrollable DropdownSetting", 1, None, 0),
        ];
    }

    /// `SSAbilitiesExample.Activate`.
    fn sss_abilities(&mut self) {
        self.sss.state.settings = vec![
            header("Abilities"),
            Setting::new(
                Some(2),
                "Heal Ally",
                Kind::Keybind {
                    prevent_gui: true,
                    allow_spectator: true,
                    suggested_key: KEY_H,
                },
            )
            .hint(format!(
                "Press this key while holding a medkit to instantly heal a stationary ally for {HEAL_ALLY_HP} HP."
            )),
            Setting::new(
                Some(0),
                "Speed Boost (Human-only)",
                Kind::Keybind {
                    prevent_gui: true,
                    allow_spectator: true,
                    suggested_key: KEY_Y,
                },
            )
            .hint("Increase your speed by draining your health."),
            Setting::new(
                Some(1),
                "Speed Boost - Activation Mode",
                Kind::TwoButtons {
                    option_a: "Hold".into(),
                    option_b: "Toggle".into(),
                    default_is_b: false,
                },
            ),
        ];
    }

    /// `SSTextAreaExample.Activate`.
    fn sss_text_areas(&mut self) {
        let area = |content: &str, foldout: u8, collapsed: Option<&str>| {
            let s = Setting::new(
                None,
                content,
                Kind::TextArea {
                    foldout,
                    alignment: 257,
                },
            );
            match collapsed {
                Some(c) => s.hint(c),
                None => s,
            }
        };
        let scan = area("Not scanned yet", 0, None);
        let scan_button = button(None, "Scan for players", "Scan", 0.0);
        self.sss.state.scan_area = Some(scan.id);
        self.sss.state.scan_button = Some(scan_button.id);
        self.sss.state.settings = vec![
            header("Different Text Area Types"),
            area("This is a single-line text area.", 0, None),
            area(
                "<color=green>This</color> <size=30>text</size> <color=red>area</color> <u>supports</u> <i>Rich</i> <b>Text</b> <rotate=\"25\">Tags</rotate>.",
                0,
                None,
            ),
            area(
                "This is a multi-line text area which is collapsed by default. It can be expanded, retaining its previous state when toggling this tab on and off. As you probably noticed, it also features a custom text while collapsed.\n\nYou can use the newline symbol (or \"<noparse><br></noparse>\") to create\nnew\nlines\nwithout\nrestrictions. \n\nRich Text Tags are still supported, but due to technical limitations, links only work on non-collapsable text areas.\n\nDifferent writing systems are also supported:\nA B C D   А Б В Г    Α Β Γ Δ    أ ب ت ث   א ב ג ד   山 水 火 木   あ い う え   가 나 다 라",
                3,
                Some("Expand me!"),
            ),
            area(
                "This is another multi-line text area, but this one features auto-generated preview text when collapsed, with ellipses appearing when the text no longer fits. It also has an option enabled to collapse automatically when you switch off this settings tab. In other words, you will need to re-expand this text area each time you visit this tab.",
                1,
                None,
            ),
            area(
                "This multi-line text area is expanded by default but can be collapsed if needed. It will retain its previous state when toggling this tab on and off.",
                4,
                None,
            ),
            area(
                "This multi-line text area is similar to the one above, but it will re-expand itself after collapsing each time you visit this tab.",
                2,
                None,
            ),
            area(
                "This multi-line text area cannot be collapsed.\nIt remains fully expanded at all times, but supports URL links.\nExample link: <link=\"https://www.youtube.com/watch?v=dQw4w9WgXcQ\"><mark=#5865f215>[Click]</mark></link>",
                0,
                None,
            ),
            header("Human Scanner").hint("Generates a list of alive humans with their distances to you. The size is automatically adjusted based on the number of results."),
            scan,
            scan_button,
        ];
    }

    /// `SSPagesExample.Activate`: three pages behind a pinned selector.
    fn sss_pages(&mut self) {
        let keybind = |label: &str| {
            Setting::new(
                None,
                label,
                Kind::Keybind {
                    prevent_gui: true,
                    allow_spectator: true,
                    suggested_key: 0,
                },
            )
        };
        let plain = |label: &str| {
            Setting::new(
                None,
                label,
                Kind::Plaintext {
                    default_text: None,
                    placeholder: "...".into(),
                    char_limit: 64,
                    content_type: 0,
                },
            )
        };
        let area = |content: &str| {
            Setting::new(
                None,
                content,
                Kind::TextArea {
                    foldout: 0,
                    alignment: 257,
                },
            )
        };
        let slider_plain = |label: &str| {
            Setting::new(
                None,
                label,
                Kind::Slider {
                    default: 0.0,
                    min: 0.0,
                    max: 1.0,
                    integer: false,
                    value_format: "0.##".into(),
                    display_format: "{0}".into(),
                },
            )
        };
        let pages: [(&str, Vec<Setting>); 3] = [
            (
                "Page A",
                vec![
                    keybind("Keybind at Page A"),
                    plain("Plaintext Input Field at Page A"),
                    area("Just a generic text area for page A!"),
                    slider_plain("Example slider at page A"),
                ],
            ),
            (
                "Page B",
                vec![
                    Setting::new(
                        None,
                        "Which page is your favorite?",
                        Kind::TwoButtons {
                            option_a: "Page B".into(),
                            option_b: "Also Page B".into(),
                            default_is_b: false,
                        },
                    ),
                    dropdown(
                        None,
                        "Please rate this page",
                        ["10/10", "5/5", "B", "★★★★★"]
                            .iter()
                            .map(|s| (*s).to_owned())
                            .collect(),
                        0,
                    ),
                    button(None, "\"B\", as in \"Button\"", "BBBB", 0.0),
                    area("Page B stands for <color=red><b><i>BESTEST PAGE</i></b></color>"),
                ],
            ),
            (
                "Page C",
                vec![
                    slider_plain("Slider C1"),
                    slider_plain("Slider C2"),
                    slider_plain("Slider C3"),
                    Setting::new(
                        None,
                        "Two buttons",
                        Kind::TwoButtons {
                            option_a: "C1".into(),
                            option_b: "C2".into(),
                            default_is_b: false,
                        },
                    ),
                    Setting::new(
                        None,
                        "Subcategory",
                        Kind::GroupHeader {
                            reduced_padding: true,
                        },
                    )
                    .hint("You can still make additional subcategories using group headers."),
                    dropdown(
                        None,
                        "Dropdown C",
                        ["C1", "C2", "C3"].iter().map(|s| (*s).to_owned()).collect(),
                        1,
                    ),
                ],
            ),
        ];
        let selector_options: Vec<String> = pages
            .iter()
            .enumerate()
            .map(|(i, (name, _))| format!("{name} ({} out of {})", i + 1, pages.len()))
            .collect();
        let selector = dropdown(None, "Page", selector_options, 4);
        self.sss.state.page_selector = Some(selector.id);
        let pinned = vec![
            selector,
            button(None, "Another Pinned Element", "Do Nothing", 0.0).hint(
                "This button doesn't do anything, but it shows you can \"pin\" multiple elements.",
            ),
        ];
        // `GenerateCombinedEntries`: the pinned section, the page header, the page's entries.
        self.sss.state.pages = pages
            .iter()
            .map(|(name, entries)| {
                let mut combined = pinned.clone();
                combined.push(header(name));
                combined.extend(entries.iter().cloned());
                combined
            })
            .collect();
        // `DefinedSettings` holds the pinned section plus every page's own entries.
        let mut all = pinned;
        for (_, entries) in &pages {
            all.extend(entries.iter().cloned());
        }
        self.sss.state.settings = all;
    }

    /// `SSPrimitiveSpawnerExample.GenerateNewSettings`.
    fn sss_primitive_settings(&self) -> Vec<Setting> {
        let types: Vec<String> = self
            .schema
            .enum_values("PrimitiveToyType")
            .iter()
            .map(|(_, n)| (*n).to_owned())
            .collect();
        vec![
            header("Primitive Spawner"),
            dropdown(Some(primitive_id::TYPE), "Type", types, 0).server_only(),
            dropdown(
                Some(primitive_id::COLOR_PRESET),
                "Color (preset)",
                preset_names(),
                0,
            )
            .server_only(),
            Setting::new(
                Some(primitive_id::OPACITY),
                "Opacity",
                Kind::Slider {
                    default: 100.0,
                    min: 0.0,
                    max: 100.0,
                    integer: true,
                    value_format: "0.##".into(),
                    display_format: "{0}%".into(),
                },
            )
            .server_only(),
            Setting::new(
                Some(primitive_id::COLOR_FIELD),
                "Custom Color (R G B)",
                Kind::Plaintext {
                    default_text: None,
                    placeholder: "...".into(),
                    char_limit: 11,
                    content_type: 0,
                },
            )
            .hint("Leave empty to use a preset.")
            .server_only(),
            Setting::new(
                Some(primitive_id::COLOR_INFO),
                "Selected color: None",
                Kind::TextArea {
                    foldout: 0,
                    alignment: 257,
                },
            ),
            Setting::new(
                Some(primitive_id::COLLISIONS),
                "Collisions",
                Kind::TwoButtons {
                    option_a: "Disabled".into(),
                    option_b: "Enabled".into(),
                    default_is_b: true,
                },
            )
            .server_only(),
            Setting::new(
                Some(primitive_id::RENDERER),
                "Renderer",
                Kind::TwoButtons {
                    option_a: "Invisible".into(),
                    option_b: "Visible".into(),
                    default_is_b: true,
                },
            )
            .hint("Invisible primitives can still receive collisions.")
            .server_only(),
            slider(primitive_id::SCALE_X, "Scale (X)", 0.0, 25.0, 1.0),
            slider(primitive_id::SCALE_Y, "Scale (Y)", 0.0, 25.0, 1.0),
            slider(primitive_id::SCALE_Z, "Scale (Z)", 0.0, 25.0, 1.0),
            button(
                Some(primitive_id::CONFIRM),
                "Confirm Spawning",
                "Spawn",
                0.0,
            ),
        ]
    }

    /// `SSLightSpawnerExample.GenerateNewSettings`.
    fn sss_light_settings(&self) -> Vec<Setting> {
        let enum_options = |name: &str| -> Vec<String> {
            self.schema
                .enum_values(name)
                .iter()
                .map(|(_, n)| (*n).to_owned())
                .collect()
        };
        let s = &self.sss.state;
        vec![
            header("Light Spawner"),
            slider(
                light_id::INTENSITY,
                "Intensity",
                0.0,
                100.0,
                s.light_intensity,
            ),
            slider(light_id::RANGE, "Range", 0.0, 100.0, s.light_range),
            dropdown(
                Some(light_id::COLOR_PRESET),
                "Color (preset)",
                preset_names(),
                0,
            )
            .server_only(),
            Setting::new(
                Some(light_id::CUSTOM_COLOR),
                "Custom Color (R G B)",
                Kind::Plaintext {
                    default_text: None,
                    placeholder: "...".into(),
                    char_limit: 10,
                    content_type: 0,
                },
            )
            .hint("Leave empty to use a preset.")
            .server_only(),
            Setting::new(
                Some(light_id::COLOR_INFO),
                "Selected color: None",
                Kind::TextArea {
                    foldout: 0,
                    alignment: 257,
                },
            ),
            dropdown(
                Some(light_id::SHADOW_TYPE),
                "Shadow Type",
                enum_options("LightShadows"),
                0,
            )
            .server_only(),
            slider(
                light_id::SHADOW_STRENGTH,
                "Shadow Strength",
                0.0,
                100.0,
                s.shadow_strength,
            ),
            dropdown(
                Some(light_id::LIGHT_TYPE),
                "Light Type",
                enum_options("LightType"),
                0,
            )
            .server_only(),
            dropdown(
                Some(light_id::LIGHT_SHAPE),
                "Light Shape",
                enum_options("LightShape"),
                0,
            )
            .server_only(),
            slider(light_id::SPOT_ANGLE, "Spot Angle", 0.0, 100.0, s.spot_angle),
            slider(
                light_id::INNER_SPOT_ANGLE,
                "Inner Spot Angle",
                0.0,
                100.0,
                s.inner_spot_angle,
            ),
            button(Some(light_id::CONFIRM), "Confirm Spawning", "Spawn", 0.0),
        ]
    }

    // ---- Sending ------------------------------------------------------------------------------

    fn sss_send_pack(
        &self,
        conn: ConnectionId,
        settings: &[Setting],
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        let (version, of_plugins) = self.sss.plugins.sent(conn).unwrap_or((VERSION, &[]));
        let of_editor = self.tool_gun_settings(conn);
        // Their count is a byte.
        let room = usize::from(u8::MAX).saturating_sub(settings.len() + of_editor.len());
        let of_plugins = &of_plugins[..of_plugins.len().min(room)];
        let settings = [settings, of_plugins, &of_editor].concat();
        sss::write_entries_pack(&mut w, &settings, version);
        let id = message_id(ENTRIES_PACK);
        if sss_trace() {
            eprintln!(
                "SSS send EntriesPack to conn {conn}: id {id} (0x{id:04X}), {} bytes, {}",
                w.len(),
                settings_summary(&settings)
            );
        }
        server.send_packed(conn, &pack(id, w.as_bytes()), RELIABLE, now);
    }

    /// The defined settings to one client, after its own part of them changed.
    pub(super) fn sss_resend(&self, conn: ConnectionId, server: &mut MirrorServer, now: f64) {
        self.sss_send_pack(conn, &self.sss.defined, server, now);
    }

    /// `SendToAll`: the defined settings to every authenticated client.
    fn sss_send_to_all(&self, players: &Players, server: &mut MirrorServer, now: f64) {
        for conn in players.connections() {
            if conn != HOST_CONNECTION && server.is_ready(conn) {
                self.sss_send_pack(conn, &self.sss.defined, server, now);
            }
        }
    }

    pub(super) fn sss_send_update(
        &self,
        conn: ConnectionId,
        setting: &Setting,
        payload: &[u8],
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        sss::write_update_message(&mut w, setting.id, setting.kind.type_code(), payload);
        let id = message_id(UPDATE_MESSAGE);
        if sss_trace() {
            eprintln!(
                "SSS send UpdateMessage to conn {conn}: id {id} (0x{id:04X}), setting {} type {}, {} bytes",
                setting.id,
                setting.kind.type_code(),
                w.len()
            );
        }
        server.send_packed(conn, &pack(id, w.as_bytes()), RELIABLE, now);
    }

    /// `SSTextArea.SendTextUpdate` to one user.
    fn sss_text_update(
        &self,
        conn: ConnectionId,
        id: i32,
        text: &str,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(setting) = self.sss.defined.iter().find(|s| s.id == id) {
            self.sss_send_update(
                conn,
                setting,
                &sss::label_update_payload(text, setting.hint.as_deref()),
                server,
                now,
            );
        }
    }

    // ---- Receiving ----------------------------------------------------------------------------

    /// `ServerProcessClientResponseMsg`: validate against the defined settings, store the value,
    /// then run the active example's `ProcessUserInput`. A malformed message disconnects.
    #[allow(clippy::too_many_arguments)]
    pub fn sss_on_response(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        permissions: &HashMap<ConnectionId, u64>,
        logged_names: &HashMap<ConnectionId, String>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(response) = sss::ClientResponse::read(payload) else {
            if sss_trace() {
                eprintln!(
                    "SSS response from conn {conn}: MALFORMED envelope ({} bytes) -> disconnect",
                    payload.len()
                );
            }
            return false;
        };
        // `GetTypeFromCode` throws outside the type table.
        if response.type_code > 7 {
            if sss_trace() {
                eprintln!(
                    "SSS response from conn {conn}: type code {} out of range -> disconnect",
                    response.type_code
                );
            }
            return false;
        }
        if let Some(setting) = self.tool_gun_settings(conn).into_iter().find(|s| {
            s.id == response.id && s.kind.type_code() == response.type_code
        }) {
            let Some(value) = setting.read_value(&mut NetworkReader::new(&response.payload)) else {
                return setting.response_mode() == ResponseMode::None;
            };
            self.tool_guns.setting(conn, setting.id, &value);
            return true;
        }
        if let Some(setting) = self.sss.plugins.find(response.id, response.type_code) {
            if !SettingAnswer::is_reported(setting) {
                return true;
            }
            if setting
                .read_value(&mut NetworkReader::new(&response.payload))
                .is_none()
            {
                return false;
            }
            let answer = SettingAnswer::Value {
                type_code: response.type_code,
                id: response.id,
                payload: response.payload,
            };
            self.sss.plugins.answer(conn, answer);
            return true;
        }
        // `ServerPrevalidateClientResponse`: a defined setting of the same id and type.
        let Some(setting) = self
            .sss
            .defined
            .iter()
            .find(|s| s.id == response.id && s.kind.type_code() == response.type_code)
            .cloned()
        else {
            if sss_trace() {
                eprintln!(
                    "SSS response from conn {conn}: setting {} type {} not defined -> ignored",
                    response.id, response.type_code
                );
            }
            return true;
        };
        if setting.response_mode() == ResponseMode::None {
            return true;
        }
        let mut reader = NetworkReader::new(&response.payload);
        let Some(value) = setting.read_value(&mut reader) else {
            if sss_trace() {
                eprintln!(
                    "SSS response from conn {conn}: setting {} type {} value does not deserialize ({} bytes) -> disconnect",
                    response.id,
                    response.type_code,
                    response.payload.len()
                );
            }
            return false;
        };
        if sss_trace() {
            eprintln!(
                "SSS response from conn {conn}: setting {} type {} value {value:?} ({} bytes)",
                response.id,
                response.type_code,
                response.payload.len()
            );
        }
        self.sss
            .values
            .entry(conn)
            .or_default()
            .insert(setting.id, value.clone());
        self.sss_process_input(
            conn,
            &setting,
            &value,
            permissions,
            logged_names,
            players,
            world,
            server,
            now,
        );
        true
    }

    /// `ServerProcessClientStatusMsg`.
    pub fn sss_on_status(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let Some(report) = sss::StatusReport::read(payload) else {
            if sss_trace() {
                eprintln!(
                    "SSS status from conn {conn}: MALFORMED ({} bytes) -> disconnect",
                    payload.len()
                );
            }
            return false;
        };
        if sss_trace() {
            eprintln!(
                "SSS status from conn {conn}: version {} tab_open {}",
                report.version, report.tab_open
            );
        }
        self.sss
            .statuses
            .insert(conn, (report.version, report.tab_open));
        let answer = SettingAnswer::Status {
            version: report.version,
            tab_open: report.tab_open,
        };
        self.sss.plugins.answer(conn, answer);
        true
    }

    pub(super) fn plugin_settings_mut(&mut self) -> &mut PluginSettings {
        &mut self.sss.plugins
    }

    /// The active example's `ServerOnSettingValueReceived` handler.
    #[allow(clippy::too_many_arguments)]
    fn sss_process_input(
        &mut self,
        conn: ConnectionId,
        setting: &Setting,
        value: &UserValue,
        permissions: &HashMap<ConnectionId, u64>,
        logged_names: &HashMap<ConnectionId, String>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        match self.sss.active {
            Some(1) => self.sss_abilities_input(conn, setting, value, players, world, server, now),
            Some(2) => {
                if Some(setting.id) == self.sss.state.scan_button {
                    self.sss_scan(conn, server, now);
                }
            }
            Some(3) => {
                if Some(setting.id) == self.sss.state.page_selector
                    && let UserValue::Selection(_) = value
                {
                    let index = setting.validated_selection(value);
                    if self.sss.state.last_pages.get(&conn) != Some(&index) {
                        self.sss.state.last_pages.insert(conn, index);
                        if let Some(page) = self.sss.state.pages.get(index as usize).cloned() {
                            self.sss_send_pack(conn, &page, server, now);
                        }
                    }
                }
            }
            Some(4) => self.sss_spawner_input(
                conn,
                setting,
                ToyKind::PrimitiveObject,
                permissions,
                logged_names,
                players,
                world,
                server,
                now,
            ),
            Some(5) => self.sss_spawner_input(
                conn,
                setting,
                ToyKind::LightSource,
                permissions,
                logged_names,
                players,
                world,
                server,
                now,
            ),
            _ => {}
        }
    }

    // ---- The abilities example ----------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn sss_abilities_input(
        &mut self,
        conn: ConnectionId,
        setting: &Setting,
        value: &UserValue,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let UserValue::Bool(pressed) = value else {
            // The activation-mode toggle turns any boost off.
            if setting.id == 1 {
                self.sss_set_boost(conn, false, players, world, now);
                self.sss.state.speed_boosts.retain(|c| *c != conn);
            }
            return;
        };
        match setting.id {
            2 if *pressed => self.sss_heal_ally(conn, players, world, server, now),
            0 => {
                let toggle = matches!(self.sss_user_value(conn, 1), Some(UserValue::Bool(true)));
                if toggle {
                    if *pressed {
                        let active = self.sss.state.speed_boosts.contains(&conn);
                        self.sss_set_boost(conn, !active, players, world, now);
                        if active {
                            self.sss.state.speed_boosts.retain(|c| *c != conn);
                        } else {
                            self.sss.state.speed_boosts.push(conn);
                        }
                    }
                } else {
                    // Hold mode: the drain runs while the key is held.
                    self.sss_set_boost(conn, *pressed, players, world, now);
                    if *pressed {
                        if !self.sss.state.speed_boosts.contains(&conn) {
                            self.sss.state.speed_boosts.push(conn);
                        }
                    } else {
                        self.sss.state.speed_boosts.retain(|c| *c != conn);
                    }
                }
            }
            _ => {}
        }
    }

    /// `SSAbilitiesExample.SetSpeedBoost`: `MovementBoost` intensity 60 while human.
    fn sss_set_boost(
        &mut self,
        conn: ConnectionId,
        state: bool,
        players: &Players,
        world: &mut World,
        now: f64,
    ) {
        let human = self.roles.get(&conn).is_some_and(|r| is_human(r.role));
        let intensity = if state && human { BOOST_INTENSITY } else { 0 };
        self.effects.set_state(
            conn,
            Effect::MovementBoost,
            intensity,
            0.0,
            now,
            players,
            world,
        );
    }

    /// `SSAbilitiesExample.TryHealAlly`: a medkit in hand, a ray to a non-enemy's hitbox (the
    /// sender's own hitbox is stepped past, 0.08 m at a time).
    fn sss_heal_ally(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some((serial, held)) = self.inventories.as_ref().and_then(|i| i.current(conn)) else {
            return;
        };
        if held != item::MEDKIT {
            return;
        }
        let Some(state) = self.roles.get(&conn).copied() else {
            return;
        };
        let camera = self.camera(conn, &state);
        let mut origin = camera.position;
        let forward = camera.forward();
        let wall = self
            .physics
            .as_ref()
            .and_then(|p| {
                p.raycast(
                    origin,
                    forward,
                    HEAL_ALLY_RANGE,
                    // `DefaultRaycastLayers`: everything but "Ignore Raycast".
                    Filter::solid(!(1 << 2)),
                )
            })
            .map_or(HEAL_ALLY_RANGE, |h| h.distance);
        let target = loop {
            let mut best: Option<(f32, ConnectionId)> = None;
            for &other in &self.order {
                if other == HOST_CONNECTION {
                    continue;
                }
                let Some(r) = self.roles.get(&other).filter(|r| r.is_alive()) else {
                    continue;
                };
                let stats = self.spawnpoints.stats(r.role as i32);
                let (radius, height) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
                let scale = self.size(other);
                let radius = radius * scale[0].max(scale[2]);
                let height = height * scale[1];
                if let Some(d) =
                    ray_capsule(origin, forward, wall, r.position, height / 2.0, radius)
                    && best.is_none_or(|b| d < b.0)
                {
                    best = Some((d, other));
                }
            }
            let Some((_, other)) = best else {
                return;
            };
            if other != conn {
                break other;
            }
            origin = add(origin, scale(forward, 0.08));
        };
        // `HitboxIdentity.IsEnemy(component.TargetHub, sender)`.
        if is_enemy(self.team_of(conn), self.team_of(target)) {
            return;
        }
        self.add_health(target, HEAL_ALLY_HP, 1.0, players, server, now);
        // `ServerRemoveItem(curItem.SerialNumber, null)`.
        if let Some(inv) = &mut self.inventories {
            inv.consume(conn, serial, players, world, server, now);
        }
    }

    /// `SSAbilitiesExample.OnUpdate`: the boost drains health while moving
    /// (`UniversalDamageHandler(Time.deltaTime * 5, DeathTranslations.Scp207)`).
    pub(crate) fn sss_update(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) {
        if self.sss.active != Some(1) || dt <= 0.0 {
            return;
        }
        let boosted = self.sss.state.speed_boosts.clone();
        for conn in boosted {
            let v = self.velocity(conn);
            // `!Mathf.Approximately(GetVelocity().SqrMagnitudeIgnoreY(), 0)`.
            if v[0] * v[0] + v[2] * v[2] > 1e-6 {
                let handler =
                    DamageHandler::universal(dt * BOOST_HEALTH_DRAIN, translation::SCP207);
                self.deal_damage(conn, handler, None, players, world, server, now);
            }
        }
    }

    /// `PlayerRoleManager.OnRoleChanged`: the boost goes off.
    pub(crate) fn sss_on_role_changed(&mut self, conn: ConnectionId) {
        if self.sss.active == Some(1) {
            // `change_role_inner` already reset the effects; forget the boost membership.
            self.sss.state.speed_boosts.retain(|c| *c != conn);
        }
    }

    // ---- The text area example ----------------------------------------------------------------

    /// `SSTextAreaExample.OnScannerButtonPressed`.
    fn sss_scan(&mut self, conn: ConnectionId, server: &mut MirrorServer, now: f64) {
        let Some(area) = self.sss.state.scan_area else {
            return;
        };
        let Some(state) = self.roles.get(&conn).copied() else {
            return;
        };
        if !self.fpc.contains_key(&conn) {
            self.sss_text_update(
                conn,
                area,
                "Your current role is not supported.",
                server,
                now,
            );
            return;
        }
        let mut text: Option<String> = None;
        for &other in &self.order {
            if other == HOST_CONNECTION || other == conn {
                continue;
            }
            let Some(r) = self.roles.get(&other).filter(|r| is_human(r.role)) else {
                continue;
            };
            let distance = sqr_distance(r.position, state.position).sqrt();
            let name = self.nicknames.get(&other).cloned().unwrap_or_default();
            let colored = self.sss_colored_role_name(r.role);
            let line = format!("\n-{name} ({colored}) - {distance} m");
            text.get_or_insert_with(|| "Detected humans: ".to_owned())
                .push_str(&line);
        }
        self.sss_text_update(
            conn,
            area,
            &text.unwrap_or_else(|| "No humans detected.".into()),
            server,
            now,
        );
    }

    /// `PlayerRolesUtils.GetColoredName`: `<color=#hex>RoleName</color>`. The role colours come
    /// from the extracted prefabs; the code-defined ones are the C# constants.
    fn sss_colored_role_name(&self, role_id: i8) -> String {
        let color = self
            .spawnpoints
            .stats(role_id as i32)
            .and_then(|s| s.role_color)
            .unwrap_or(match role_id {
                // FpcStandardScp/Scp079Role: Color.red; OverwatchRole: Color.cyan;
                // FilmmakerRole: (0.05, 0.05, 0.05); the rest: Color.white.
                r if crate::roles::is_scp(r) => [1.0, 0.0, 0.0, 1.0],
                role::OVERWATCH => [0.0, 1.0, 1.0, 1.0],
                role::FILMMAKER => [0.05, 0.05, 0.05, 1.0],
                _ => [1.0, 1.0, 1.0, 1.0],
            });
        format!(
            "<color={}>{}</color>",
            color_hex(color),
            role_display_name(role_id)
        )
    }

    // ---- The spawner examples -----------------------------------------------------------------

    fn sss_user_value(&self, conn: ConnectionId, id: i32) -> Option<&UserValue> {
        self.sss.values.get(&conn)?.get(&id)
    }

    fn sss_user_float(&self, conn: ConnectionId, id: i32, default: f32) -> f32 {
        match self.sss_user_value(conn, id) {
            Some(UserValue::Float(v)) => *v,
            _ => default,
        }
    }

    fn sss_user_bool(&self, conn: ConnectionId, id: i32, default: bool) -> bool {
        match self.sss_user_value(conn, id) {
            Some(UserValue::Bool(v)) => *v,
            _ => default,
        }
    }

    fn sss_user_selection(&self, conn: ConnectionId, id: i32) -> i32 {
        let Some(setting) = self.sss.defined.iter().find(|s| s.id == id) else {
            return 0;
        };
        match self.sss_user_value(conn, id) {
            Some(value @ UserValue::Selection(_)) => setting.validated_selection(value),
            _ => setting
                .default_value()
                .map(|v| setting.validated_selection(&v))
                .unwrap_or(0),
        }
    }

    /// `GetColorForUser`: the custom "R G B" text over the preset, alpha from the opacity slider
    /// (the light example keeps alpha 1).
    fn sss_color(
        &self,
        conn: ConnectionId,
        field: i32,
        preset: i32,
        opacity: Option<i32>,
    ) -> [f32; 4] {
        let index = self.sss_user_selection(conn, preset) as usize;
        let base = COLOR_PRESETS
            .get(index)
            .map(|(_, c)| *c)
            .unwrap_or(COLOR_PRESETS[0].1);
        let text = match self.sss_user_value(conn, field) {
            Some(UserValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        let mut parts = text.split(' ');
        let channel = |part: Option<&str>, fallback: f32| {
            part.and_then(|p| p.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .map(|v| v / 255.0)
                .unwrap_or(fallback)
        };
        let r = channel(parts.next(), base[0]);
        let g = channel(parts.next(), base[1]);
        let b = channel(parts.next(), base[2]);
        let a = match opacity {
            Some(id) => self.sss_user_float(conn, id, 100.0) / 100.0,
            None => 1.0,
        };
        [r, g, b, a]
    }

    fn sss_color_info(
        &self,
        conn: ConnectionId,
        field: i32,
        preset: i32,
        opacity: Option<i32>,
    ) -> String {
        let color = self.sss_color(conn, field, preset, opacity);
        format!(
            "Selected color: <color={}>███████████</color>",
            color_hex(color)
        )
    }

    /// The spawner examples' ids, by toy kind.
    fn spawner_ids(kind: ToyKind) -> (i32, i32, i32, i32, Option<i32>, i32) {
        match kind {
            ToyKind::PrimitiveObject => (
                primitive_id::CONFIRM,
                primitive_id::DESTROY_ALL,
                primitive_id::COLOR_FIELD,
                primitive_id::COLOR_PRESET,
                Some(primitive_id::OPACITY),
                primitive_id::COLOR_INFO,
            ),
            _ => (
                light_id::CONFIRM,
                light_id::DESTROY_ALL,
                light_id::CUSTOM_COLOR,
                light_id::COLOR_PRESET,
                None,
                light_id::COLOR_INFO,
            ),
        }
    }

    /// `ResendSettings`: the pack to every FacilityManagement holder, then each one's colour
    /// preview.
    fn sss_resend_spawner(
        &mut self,
        kind: ToyKind,
        permissions: &HashMap<ConnectionId, u64>,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.sss.defined = self.sss.state.settings.clone();
        let (_, _, field, preset, opacity, info_id) = Self::spawner_ids(kind);
        let recipients: Vec<ConnectionId> = permissions
            .iter()
            .filter(|(c, p)| {
                **c != HOST_CONNECTION
                    && server.is_ready(**c)
                    && PermissionsHandler::is_permitted(**p, perm::FACILITY_MANAGEMENT)
            })
            .map(|(c, _)| *c)
            .collect();
        for conn in recipients {
            self.sss_send_pack(conn, &self.sss.defined, server, now);
            let info = self.sss_color_info(conn, field, preset, opacity);
            self.sss_text_update(conn, info_id, &info, server, now);
        }
    }

    /// `ProcessUserInput` of both spawner examples: FacilityManagement per action, a button first
    /// tries to destroy the toy whose net id is its SettingId.
    #[allow(clippy::too_many_arguments)]
    fn sss_spawner_input(
        &mut self,
        conn: ConnectionId,
        setting: &Setting,
        kind: ToyKind,
        permissions: &HashMap<ConnectionId, u64>,
        logged_names: &HashMap<ConnectionId, String>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if !permissions
            .get(&conn)
            .is_some_and(|p| PermissionsHandler::is_permitted(*p, perm::FACILITY_MANAGEMENT))
        {
            return;
        }
        let (confirm, destroy_all, field, preset, opacity, info_id) = Self::spawner_ids(kind);
        if matches!(setting.kind, Kind::Button { .. })
            && self.sss_try_destroy(setting.id, kind, permissions, world, server, now)
        {
            return;
        }
        match setting.id {
            id if id == preset || id == field || Some(id) == opacity => {
                let info = self.sss_color_info(conn, field, preset, opacity);
                self.sss_text_update(conn, info_id, &info, server, now);
            }
            id if id == destroy_all => {
                self.sss_destroy_all(kind, permissions, world, server, now);
            }
            id if id == confirm => {
                self.sss_spawn_toy(conn, kind, logged_names, players, world, server, now);
            }
            _ => {}
        }
    }

    /// `SpawnPrimitive` / `SpawnLight`: `OnSpawned(sender, new string[0])`, then the user's values
    /// into the toy's SyncVars, a per-toy destroy button and a resend.
    #[allow(clippy::too_many_arguments)]
    fn sss_spawn_toy(
        &mut self,
        conn: ConnectionId,
        kind: ToyKind,
        logged_names: &HashMap<ConnectionId, String>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Ok(net_id) = self.spawn_admin_toy(conn, kind, &[], world, server, now) else {
            return;
        };
        let (_, _, field, preset, opacity, _) = Self::spawner_ids(kind);
        let color = self.sss_color(conn, field, preset, opacity);
        let position = self
            .admin_toy_world_pose(net_id, world)
            .map(|(p, _, _)| p)
            .unwrap_or([0.0; 3]);
        let (type_name, hint) = match kind {
            ToyKind::PrimitiveObject => {
                let primitive_type = self.sss_user_selection(conn, primitive_id::TYPE);
                let size = [
                    self.sss_user_float(conn, primitive_id::SCALE_X, 1.0),
                    self.sss_user_float(conn, primitive_id::SCALE_Y, 1.0),
                    self.sss_user_float(conn, primitive_id::SCALE_Z, 1.0),
                ];
                // `PrimitiveFlags`: Collidable (1) and Visible (2) from the two toggles.
                let flags = u8::from(self.sss_user_bool(conn, primitive_id::COLLISIONS, true))
                    | (u8::from(self.sss_user_bool(conn, primitive_id::RENDERER, true)) << 1);
                self.set_admin_toy_primitive_type(net_id, primitive_type, world);
                self.set_admin_toy_primitive_color(net_id, color, world);
                self.set_admin_toy_transform(net_id, None, None, Some(size), world, server, now);
                self.set_admin_toy_primitive_flags(net_id, flags, world);
                let name = self
                    .schema
                    .enum_name("PrimitiveToyType", primitive_type as i64)
                    .unwrap_or("?")
                    .to_owned();
                let hint = format!(
                    "{name} Color: {} Size: {} SpawnPosition: {}",
                    color_string(color),
                    vec3_string(size),
                    vec3_string(position),
                );
                (name, hint)
            }
            _ => {
                let shadow_type = self.sss_user_selection(conn, light_id::SHADOW_TYPE);
                let light_type = self.sss_user_selection(conn, light_id::LIGHT_TYPE);
                let light_shape = self.sss_user_selection(conn, light_id::LIGHT_SHAPE);
                let fields: [(&str, serde_json::Value); 9] = [
                    (
                        "LightIntensity",
                        serde_json::json!(self.sss_user_float(conn, light_id::INTENSITY, 1.0)),
                    ),
                    (
                        "LightRange",
                        serde_json::json!(self.sss_user_float(conn, light_id::RANGE, 10.0)),
                    ),
                    (
                        "LightColor",
                        serde_json::json!({"r": color[0], "g": color[1], "b": color[2], "a": color[3]}),
                    ),
                    ("ShadowType", serde_json::json!(shadow_type)),
                    (
                        "ShadowStrength",
                        serde_json::json!(self.sss_user_float(
                            conn,
                            light_id::SHADOW_STRENGTH,
                            0.0
                        )),
                    ),
                    ("LightType", serde_json::json!(light_type)),
                    ("LightShape", serde_json::json!(light_shape)),
                    (
                        "SpotAngle",
                        serde_json::json!(self.sss_user_float(conn, light_id::SPOT_ANGLE, 30.0)),
                    ),
                    (
                        "InnerSpotAngle",
                        serde_json::json!(self.sss_user_float(
                            conn,
                            light_id::INNER_SPOT_ANGLE,
                            0.0
                        )),
                    ),
                ];
                for (field, value) in fields {
                    self.set_admin_toy_light(net_id, field, value, world);
                }
                let name = self
                    .schema
                    .enum_name("LightType", light_type as i64)
                    .unwrap_or("?")
                    .to_owned();
                let hint = format!(
                    "{name} Color: {} SpawnPosition: {}",
                    color_string(color),
                    vec3_string(position),
                );
                (name, hint)
            }
        };
        let _ = type_name;
        if !self.sss.state.any_spawned {
            let (title, all_label) = match kind {
                ToyKind::PrimitiveObject => ("Destroy Spawned Primitives", "All Primitives"),
                _ => ("Destroy Spawned Lights", "All Lights"),
            };
            let destroy_all = Self::spawner_ids(kind).1;
            self.sss.state.settings.push(header(title));
            self.sss.state.settings.push(button(
                Some(destroy_all),
                all_label,
                "Destroy All (HOLD)",
                2.0,
            ));
            self.sss.state.any_spawned = true;
        }
        let hint = format!(
            "{hint}\nSpawned by {} at round time {}",
            logged_names.get(&conn).cloned().unwrap_or_default(),
            crate::admin::commands::facility::format_round_time(
                self.round_length(now).unwrap_or(0.0)
            ),
        );
        let label = match kind {
            ToyKind::PrimitiveObject => format!("Primitive NetID#{net_id}"),
            _ => format!("Light NetID#{net_id}"),
        };
        self.sss
            .state
            .settings
            .push(button(Some(net_id as i32), label, "Destroy (HOLD)", 0.4).hint(hint));
        let permissions = self.sss_permissions(players);
        self.sss_resend_spawner(kind, &permissions, server, now);
    }

    /// `TryDestroy`: the button's id is a spawned toy's net id of this example's type.
    fn sss_try_destroy(
        &mut self,
        button_id: i32,
        kind: ToyKind,
        permissions: &HashMap<ConnectionId, u64>,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Ok(net_id) = u32::try_from(button_id) else {
            return false;
        };
        let matches_kind = match kind {
            ToyKind::PrimitiveObject => self.admin_toys.is_primitive(net_id),
            ToyKind::LightSource => self.admin_toys.is_light(net_id),
            _ => false,
        };
        if !matches_kind {
            return false;
        }
        self.sss
            .state
            .settings
            .retain(|s| !(matches!(s.kind, Kind::Button { .. }) && s.id == button_id));
        // The last entry being the destroy-all button means nothing is left: regenerate.
        let destroy_all = Self::spawner_ids(kind).1;
        if self
            .sss
            .state
            .settings
            .last()
            .is_some_and(|s| matches!(s.kind, Kind::Button { .. }) && s.id == destroy_all)
        {
            self.sss.state.any_spawned = false;
            self.sss.state.settings = match kind {
                ToyKind::PrimitiveObject => self.sss_primitive_settings(),
                _ => self.sss_light_settings(),
            };
        }
        self.destroy_admin_toy(net_id, world, server, now);
        self.sss_resend_spawner(kind, permissions, server, now);
        true
    }

    /// `DestroyAll`: walk the trailing buttons backwards, trying to destroy each one's toy.
    fn sss_destroy_all(
        &mut self,
        kind: ToyKind,
        permissions: &HashMap<ConnectionId, u64>,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if !self.sss.state.any_spawned {
            return;
        }
        let ids: Vec<i32> = self
            .sss
            .state
            .settings
            .iter()
            .rev()
            .take_while(|s| matches!(s.kind, Kind::Button { .. }))
            .map(|s| s.id)
            .collect();
        for id in ids {
            self.sss_try_destroy(id, kind, permissions, world, server, now);
        }
    }

    /// The RA permissions of every connected player, from the cache the main loop refreshes.
    fn sss_permissions(&self, players: &Players) -> HashMap<ConnectionId, u64> {
        players
            .connections()
            .into_iter()
            .map(|c| (c, self.sss_permission_cache.get(&c).copied().unwrap_or(0)))
            .collect()
    }

    /// The main loop keeps this in step with `ServerRoles` (the session itself has no RA view).
    pub fn set_sss_permissions(&mut self, permissions: HashMap<ConnectionId, u64>) {
        self.sss_permission_cache = permissions;
    }
}
