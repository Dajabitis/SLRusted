//! The ToolGun: a pistol that creates, deletes and selects, its keys and its HUD.

use super::edit::{Look, size_text};
use super::fields::{self, STEP_NAMES};
use super::{MapEditor, UNTITLED, User};
use crate::files::map::CREATABLE;
use crate::files::values;
use crate::files::yaml::Yaml;

const MUTED: &str = "#8A8A8A";
const ACCENT: &str = "#5AC8FA";
const HEADER: &str = "#FF9F0A";

/// ProjectMER's setting ids: the schematic list and the keys count down from the largest.
pub const SCHEMATIC_SETTING: i32 = i32::MAX;
const UNDO: i32 = i32::MAX - 1;
const REDO: i32 = i32::MAX - 2;
const COPY: i32 = i32::MAX - 3;
const PASTE: i32 = i32::MAX - 4;
const PREVIOUS_FIELD: i32 = i32::MAX - 5;
const NEXT_FIELD: i32 = i32::MAX - 6;
const DECREASE: i32 = i32::MAX - 7;
const INCREASE: i32 = i32::MAX - 8;
const STEP: i32 = i32::MAX - 9;
const SNAP: i32 = i32::MAX - 10;
const GRID: i32 = i32::MAX - 11;
const GRAB: i32 = i32::MAX - 12;

/// A key players can bind in Server-specific settings.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    pub id: i32,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const fn settings() -> [Setting; 12] {
    const fn key(id: i32, label: &'static str, hint: &'static str) -> Setting {
        Setting { id, label, hint }
    }
    [
        key(
            UNDO,
            "Undo",
            "Reverts your last create, delete or modify (same as mp undo).",
        ),
        key(
            REDO,
            "Redo",
            "Re-applies the change you've just undone (same as mp redo).",
        ),
        key(
            COPY,
            "Copy",
            "Copies the selected object, or the one you look at (same as mp copy).",
        ),
        key(
            PASTE,
            "Paste",
            "Pastes the copied object where you are looking (same as mp paste).",
        ),
        key(
            PREVIOUS_FIELD,
            "Edit: previous field",
            "Selects the previous field of the selected object for editing.",
        ),
        key(
            NEXT_FIELD,
            "Edit: next field",
            "Selects the next field of the selected object for editing.",
        ),
        key(
            DECREASE,
            "Edit: decrease",
            "Lowers the edited field by the current step (or toggles / cycles it).",
        ),
        key(
            INCREASE,
            "Edit: increase",
            "Raises the edited field by the current step (or toggles / cycles it).",
        ),
        key(
            STEP,
            "Edit: change step",
            "Switches between small, medium and large steps.",
        ),
        key(
            SNAP,
            "Snap: on / off",
            "Snaps created, pasted and grabbed objects to a grid (same as mp snap).",
        ),
        key(
            GRID,
            "Snap: grid size",
            "Switches the grid size: 0.05, 0.1, 0.25, 0.5, 1 m.",
        ),
        key(
            GRAB,
            "Grab",
            "Grabs the selected object so it follows your aim; press again to drop it.",
        ),
    ]
}

/// What a shot does: the flashlight and aiming choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Flashlight on.
    Create,
    /// Flashlight on, aiming.
    Select,
    /// Flashlight off.
    Delete,
    /// Flashlight off, aiming: nothing.
    None,
}

impl Mode {
    pub fn new(flashlight: bool, aiming: bool) -> Self {
        match (flashlight, aiming) {
            (true, false) => Self::Create,
            (true, true) => Self::Select,
            (false, false) => Self::Delete,
            (false, true) => Self::None,
        }
    }
}

/// What one player's HUD shows, in TextMeshPro markup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hud {
    /// The mode bar and what the mode acts on; only with the gun in hand.
    pub mode: Option<(Mode, String)>,
    pub controls: Option<String>,
    pub object: Option<String>,
    pub status: Option<String>,
    pub toast: Option<String>,
}

impl Hud {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl MapEditor {
    pub fn schematic_names(&self) -> Vec<String> {
        self.library.schematic_names()
    }

    pub fn add_gun(&mut self, serial: u16) {
        self.guns.insert(serial, 0);
    }

    pub fn remove_gun(&mut self, serial: u16) {
        self.guns.remove(&serial);
    }

    pub fn is_gun(&self, serial: u16) -> bool {
        self.guns.contains_key(&serial)
    }

    /// Switches what a gun creates: schematics, then every object type.
    pub fn next_object(&mut self, serial: u16, forward: bool) {
        let count = CREATABLE.len() + 1;
        if let Some(object) = self.guns.get_mut(&serial) {
            *object = (*object + if forward { 1 } else { count - 1 }) % count;
        }
    }

    /// Shows a message over the HUD.
    pub fn toast(&mut self, user: User, text: String, duration: Option<f64>, now: f64) {
        let lines = text.matches('\n').count() as f64;
        let until = now + duration.unwrap_or(2.0 + 1.5 * lines);
        self.user(user).toast = Some((text, until));
    }

    /// `ToolGunItem.Shot`.
    pub fn shoot(
        &mut self,
        user: User,
        serial: u16,
        mode: Mode,
        schematic: Option<&str>,
        look: &Look,
        now: f64,
    ) {
        let result = match mode {
            Mode::Create => {
                let object = self.guns.get(&serial).copied().unwrap_or(0);
                let what = match (object, schematic) {
                    (0, None) => {
                        let text = "No schematic is selected. Pick one in Settings → \
                                    Server-specific → Map editor (it lists the schematics in the \
                                    server's Schematics folder).";
                        return self.toast(user, text.to_owned(), Some(5.0), now);
                    }
                    (0, Some(name)) => name.to_owned(),
                    (object, _) => CREATABLE[object - 1].0.to_owned(),
                };
                let Some(at) = look.hit else { return };
                self.create(Some(user), &what, &at).map(|_| ())
            }
            Mode::Delete => match self.target(look) {
                Some(id) => self.delete(Some(user), &id).map(|_| ()),
                None => Ok(()),
            },
            // Selecting nothing clears the selection.
            Mode::Select => {
                let _ = self.select(user, None, look);
                Ok(())
            }
            Mode::None => Ok(()),
        };
        if let Err(error) = result {
            self.toast(user, format!("<color=red>{error}</color>"), None, now);
        }
    }

    /// A press of one of the [`settings`] keys.
    pub fn press(&mut self, user: User, id: i32, look: &Look, now: f64) {
        let result = match id {
            UNDO => self.undo(user),
            REDO => self.redo(user),
            COPY => self.copy(user, look),
            PASTE => self.paste(user, look),
            PREVIOUS_FIELD => self.next_field(user, false),
            NEXT_FIELD => self.next_field(user, true),
            DECREASE => self.step_field(user, false),
            INCREASE => self.step_field(user, true),
            STEP => Ok(self.next_step(user)),
            SNAP => Ok(self.toggle_snap(user)),
            GRID => Ok(self.next_grid_size(user)),
            GRAB => self.grab(user, look),
            _ => return,
        };
        match result {
            // Quick edit shows on the object card.
            Ok(text) if text.is_empty() => {}
            Ok(text) => self.toast(user, text, None, now),
            Err(error) => self.toast(user, format!("<color=red>{error}</color>"), None, now),
        }
    }

    /// Whether a user's HUD has anything to show without the gun.
    pub fn has_hud(&self, user: User) -> bool {
        self.selected(user).is_some() || self.users.get(&user).is_some_and(|u| u.toast.is_some())
    }

    /// `gun` is the ToolGun in the player's hands and its mode.
    pub fn hud(
        &mut self,
        user: User,
        gun: Option<(u16, Mode)>,
        schematic: Option<&str>,
        look: &Look,
        now: f64,
    ) -> Hud {
        let state = self.user(user);
        if state.toast.as_ref().is_some_and(|(_, until)| *until <= now) {
            state.toast = None;
        }
        let toast = state.toast.as_ref().map(|(text, _)| text.clone());
        let selected = self.selected(user).map(str::to_owned);
        let object = selected.as_deref().and_then(|id| self.card(user, id));
        let Some((serial, mode)) = gun else {
            return Hud {
                object,
                toast,
                ..Hud::default()
            };
        };
        let target = match mode {
            Mode::None => format!("<color={MUTED}>turn on flashlight</color>"),
            Mode::Create => match (self.guns.get(&serial).copied().unwrap_or(0), schematic) {
                (0, Some(name)) => format!("SCHEMATIC: {}", name.to_uppercase()),
                (0, None) => "SCHEMATIC: <color=red>select one in settings</color>".to_owned(),
                (object, _) => CREATABLE[object - 1].0.to_uppercase(),
            },
            Mode::Select | Mode::Delete => self
                .target(look)
                .and_then(|id| self.object_name(&id))
                .unwrap_or_else(|| format!("<color={MUTED}>no target</color>")),
        };
        Hud {
            mode: Some((mode, target)),
            controls: Some(self.controls(user, selected.as_deref())),
            object,
            status: Some(self.status(user, look)),
            toast,
        }
    }

    fn controls(&mut self, user: User, selected: Option<&str>) -> String {
        let section = selected.and_then(|id| self.object(id)).map(|(_, s, _)| s);
        let field = section.and_then(|section| self.edited_field(user, section));
        let state = self.user(user);
        let snap = if state.snap {
            format!("<color={ACCENT}>{} m</color>", size_text(state.grid))
        } else {
            format!("<color={MUTED}>off</color>")
        };
        let step = match (selected, field) {
            (None, _) => "Step".to_owned(),
            (_, Some(field)) => {
                format!(
                    "Step <color={ACCENT}>{}</color>",
                    field.step_text(state.step)
                )
            }
            (_, None) => format!("Step <color={ACCENT}>{}</color>", STEP_NAMES[state.step]),
        };
        let snap = format!("Snap {snap}");
        let rows: [(&str, &[&str]); 11] = [
            ("Use tool", &["Shoot"]),
            ("Create / delete", &["Flashlight"]),
            ("Select", &["Aim"]),
            ("Change object", &["Reload", "Drop"]),
            ("Undo / redo", &["Undo", "Redo"]),
            ("Copy / paste", &["Copy", "Paste"]),
            ("Grab / drop", &["Grab"]),
            ("Edit field", &["Prev", "Next"]),
            ("Change value", &["-", "+"]),
            (&step, &["Step"]),
            (&snap, &["Snap", "Grid"]),
        ];
        let mut out = format!("<color={HEADER}><b>CONTROLS</b></color>");
        for (action, keys) in rows {
            let keys: Vec<_> = keys.iter().map(|key| format!("[{key}]")).collect();
            out.push_str(&format!(
                "\n{action}  <color={ACCENT}>{}</color>",
                keys.join(" ")
            ));
        }
        out
    }

    /// The selected object's card.
    fn card(&self, user: User, id: &str) -> Option<String> {
        let (map, section, entry) = self.object(id)?;
        let name = self.object_name(id)?;
        let map_text = if map == UNTITLED {
            format!("<color=grey><b><i>{map}</i></b></color>")
        } else if self.maps[map].dirty {
            format!("<b><i>{map}</i></b>")
        } else {
            format!("<b>{map}</b>")
        };
        let mut out = format!(
            "<b>{name}</b>  <color={MUTED}>#{id}</color>\n<color={MUTED}>map</color>  {map_text}\
             \n\n<color={HEADER}><b>TRANSFORM</b></color>"
        );
        for (label, key, default) in [
            ("pos", "position", 0.0),
            ("rot", "rotation", 0.0),
            ("sca", "scale", 1.0),
        ] {
            let [x, y, z] = entry
                .get(key)
                .and_then(Yaml::text)
                .and_then(values::vector)
                .unwrap_or([default; 3]);
            out.push_str(&format!(
                "\n<color={MUTED}>{label}</color>  <color=yellow>{x:.2}   {y:.2}   {z:.2}</color>"
            ));
        }
        out.push_str(&format!("\n\n<color={HEADER}><b>PROPERTIES</b></color>"));
        let edited = self.edited_field(user, section).map(|field| field.key);
        for field in fields::of(section).iter().chain(&fields::PLACE) {
            out.push('\n');
            if edited == Some(field.key) {
                out.push_str(&format!("<color={ACCENT}><b>»</b></color> "));
            }
            out.push_str(&field.line(entry));
        }
        Some(out)
    }

    fn status(&mut self, user: User, look: &Look) -> String {
        let [x, y, z] = look.position;
        let mut out = format!("{}   ·   {x:.2}  {y:.2}  {z:.2}", self.room_text(look.room));
        if let Some(name) = self.clipboard(user) {
            out.push_str(&format!("   ·   clipboard: {name}"));
        }
        let state = self.user(user);
        if state.snap {
            out.push_str(&format!("   ·   snap: {} m", size_text(state.grid)));
        }
        if state.align {
            out.push_str("   ·   align");
        }
        out
    }
}
