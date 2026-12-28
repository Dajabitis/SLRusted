//! The map editor's ToolGun in players' hands: the pistol, its settings and its HUD.

use std::collections::{HashMap, HashSet};

use sl_map_editor::{Hud, Mode, SCHEMATIC_SETTING};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::Session;
use crate::displaykit::{
    Element, Length, ObserverStatus, StyleColor, StyleEnum, StyleFloat, StyleLength,
};
use crate::inventory::item;
use crate::players::Players;
use crate::sss::{Kind, Setting, UserValue};

/// `ToolGunItem`: the attachments, a flashlight among them.
const ATTACHMENTS: u32 = 454;
/// `ToolGunUI`'s coroutine.
const REFRESH: f64 = 0.1;

const SHOWN: StyleEnum = StyleEnum::value(0);
const HIDDEN: StyleEnum = StyleEnum::value(1);
const TEXT: [f32; 4] = [0.95, 0.95, 0.95, 1.0];
const MUTED: [f32; 4] = [0.54, 0.54, 0.54, 1.0];
const ACCENT: [f32; 3] = [0.353, 0.784, 0.98];
const TABS: [(Mode, &str, [f32; 3]); 3] = [
    (Mode::Create, "CREATE", [0.298, 0.851, 0.392]),
    (Mode::Select, "SELECT", [1.0, 0.8, 0.0]),
    (Mode::Delete, "DELETE", [1.0, 0.231, 0.188]),
];

#[derive(Default)]
pub(super) struct ToolGuns {
    /// Players carrying a ToolGun.
    holders: HashMap<ConnectionId, Holder>,
    rights: HashMap<ConnectionId, EditorRights>,
    huds: HashMap<ConnectionId, Screen>,
    actions: Vec<(ConnectionId, Action)>,
    refreshed: Option<f64>,
}

/// What a player may do with the map editor besides its commands.
#[derive(Clone, Copy, Debug, Default)]
pub struct EditorRights {
    /// The Tool Gun with all it does, and its keys.
    pub tool_gun: bool,
    /// Any command, for the HUD and for dragging an object.
    pub any: bool,
}

#[derive(Default)]
struct Holder {
    /// The dropdown's entries as this player has them.
    schematics: Vec<String>,
    schematic: Option<usize>,
}

enum Action {
    Shot(u16),
    Key(i32),
}

/// A player's canvas and the elements that change.
struct Screen {
    canvas: i32,
    bar: i32,
    tabs: [i32; 3],
    target: i32,
    card: i32,
    controls: i32,
    object: i32,
    status: i32,
    toast: i32,
    shown: Option<Hud>,
}

impl ToolGuns {
    pub(super) fn shot(&mut self, conn: ConnectionId, serial: u16) {
        self.actions.push((conn, Action::Shot(serial)));
    }

    /// A value from a holder's Server-specific settings.
    pub(super) fn setting(&mut self, conn: ConnectionId, id: i32, value: &UserValue) {
        match value {
            UserValue::Selection(index) if id == SCHEMATIC_SETTING => {
                if let Some(holder) = self.holders.get_mut(&conn) {
                    holder.schematic = usize::try_from(*index)
                        .ok()
                        .filter(|index| *index < holder.schematics.len());
                }
            }
            UserValue::Bool(true) => self.actions.push((conn, Action::Key(id))),
            _ => {}
        }
    }

    pub(super) fn forget(&mut self, conn: ConnectionId) {
        self.holders.remove(&conn);
        self.rights.remove(&conn);
        self.huds.remove(&conn);
        self.actions.retain(|(user, _)| *user != conn);
    }

    fn schematic(&self, conn: ConnectionId) -> Option<String> {
        let holder = self.holders.get(&conn)?;
        holder.schematics.get(holder.schematic?).cloned()
    }
}

impl Session {
    /// `mp toolgun`.
    pub fn toggle_tool_gun(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<String, String> {
        let inv = self.inventories.as_mut().ok_or("There are no items.")?;
        let guns: Vec<u16> = inv
            .items(conn)
            .into_iter()
            .map(|(serial, _)| serial)
            .filter(|serial| self.map_editor.is_gun(*serial))
            .collect();
        if !guns.is_empty() {
            for serial in guns {
                self.map_editor.remove_gun(serial);
                inv.remove_item_by_serial(conn, serial, players, world, server, now);
            }
            return Ok("You no longer have a Tool Gun!".to_owned());
        }
        let serial = inv
            .give(conn, item::GUN_COM18, 0, players, world, server, now)
            .filter(|serial| *serial != 0)
            .ok_or("You have a full inventory!")?;
        if !inv.make_tool_gun(conn, serial, ATTACHMENTS) {
            inv.remove_item_by_serial(conn, serial, players, world, server, now);
            return Err("The Tool Gun can't be made from this game data.".to_owned());
        }
        // The client only asks to reload, which changes the object, with ammo to reload.
        inv.give(conn, item::AMMO_9, 1, players, world, server, now);
        self.map_editor.add_gun(serial);
        Ok(
            "You now have the Tool Gun!\nFlashlight on: create. Flashlight on and aiming: select. \
             Flashlight off: delete.\nReload and drop change the object. Pick a schematic and bind \
             the other keys in Settings → Server-specific → Map editor.\nNo HUD? Turn on Settings \
             → Interface → Custom DisplayKit Elements."
                .to_owned(),
        )
    }

    /// The settings a ToolGun adds to its holder's Server-specific tab.
    pub(super) fn tool_gun_settings(&self, conn: ConnectionId) -> Vec<Setting> {
        let Some(holder) = self.tool_guns.holders.get(&conn) else {
            return Vec::new();
        };
        let mut out = vec![
            Setting::new(
                None,
                "Map editor",
                Kind::GroupHeader {
                    reduced_padding: false,
                },
            ),
            Setting::new(
                Some(SCHEMATIC_SETTING),
                "Schematic Name",
                Kind::Dropdown {
                    options: holder.schematics.clone(),
                    default_index: 0,
                    entry_type: 0,
                },
            ),
        ];
        out.extend(sl_map_editor::settings().map(|key| {
            let kind = Kind::Keybind {
                prevent_gui: true,
                allow_spectator: false,
                suggested_key: 0,
            };
            Setting::new(Some(key.id), key.label, kind).hint(key.hint)
        }));
        out
    }

    /// Everybody whose [`EditorRights`] are needed.
    pub fn map_editor_users(&self) -> HashSet<ConnectionId> {
        self.order
            .iter()
            .copied()
            .filter(|conn| {
                self.tool_guns.holders.contains_key(conn)
                    || self.tool_guns.huds.contains_key(conn)
                    || self.map_editor.has_hud(*conn)
            })
            .collect()
    }

    /// The main loop keeps this in step with `perm`.
    pub fn set_map_editor_rights(&mut self, rights: HashMap<ConnectionId, EditorRights>) {
        self.tool_guns.rights = rights;
    }

    fn editor_rights(&self, conn: ConnectionId) -> EditorRights {
        self.tool_guns
            .rights
            .get(&conn)
            .copied()
            .unwrap_or_default()
    }

    /// The ToolGun in a player's hands, and what it does right now.
    fn tool_gun_in_hand(&self, conn: ConnectionId) -> Option<(u16, Mode)> {
        let inv = self.inventories.as_ref()?;
        let (serial, _) = inv.current(conn)?;
        if !self.map_editor.is_gun(serial) {
            return None;
        }
        let aiming = inv.firearms.get(serial)?.inaccuracy.ads_target();
        let light = inv.firearms.is_emitting_light(serial);
        Some((serial, Mode::new(light, aiming)))
    }

    pub(super) fn update_tool_guns(&mut self, server: &mut MirrorServer, now: f64) {
        self.update_plugin_texts(server, now);
        self.update_plugin_screens(server, now);
        for (conn, action) in std::mem::take(&mut self.tool_guns.actions) {
            if !self.editor_rights(conn).tool_gun {
                continue;
            }
            let Some(look) = self.editor_look(conn) else {
                continue;
            };
            match action {
                Action::Shot(serial) => {
                    let Some((held, mode)) = self.tool_gun_in_hand(conn) else {
                        continue;
                    };
                    if held == serial {
                        let schematic = self.tool_guns.schematic(conn);
                        let editor = self.map_editor();
                        editor.shoot(conn, serial, mode, schematic.as_deref(), &look, now);
                    }
                }
                Action::Key(id) => self.map_editor().press(conn, id, &look, now),
            }
        }
        if self
            .tool_guns
            .refreshed
            .is_some_and(|at| (at..at + REFRESH).contains(&now))
        {
            return;
        }
        self.tool_guns.refreshed = Some(now);
        self.update_holders(server, now);

        for conn in self.map_editor_users() {
            let hud = match self
                .editor_look(conn)
                .filter(|_| self.editor_rights(conn).any)
            {
                Some(look) => {
                    let gun = self.tool_gun_in_hand(conn);
                    let schematic = self.tool_guns.schematic(conn);
                    let editor = self.map_editor();
                    if editor.is_grabbing(conn) {
                        editor.drag(conn, &look);
                    }
                    editor.hud(conn, gun, schematic.as_deref(), &look, now)
                }
                None => Hud::default(),
            };
            self.show_hud(conn, hud, server, now);
        }
    }

    /// Sends the ToolGun's settings to players who got one and takes them back afterwards.
    fn update_holders(&mut self, server: &mut MirrorServer, now: f64) {
        let holding: HashSet<ConnectionId> = match &self.inventories {
            Some(inv) => self
                .order
                .iter()
                .copied()
                .filter(|conn| {
                    let items = inv.items(*conn);
                    items
                        .iter()
                        .any(|(serial, _)| self.map_editor.is_gun(*serial))
                })
                .collect(),
            None => HashSet::new(),
        };
        let had: Vec<ConnectionId> = self.tool_guns.holders.keys().copied().collect();
        for conn in had.into_iter().filter(|conn| !holding.contains(conn)) {
            self.tool_guns.holders.remove(&conn);
            self.sss_resend(conn, server, now);
        }
        for conn in holding {
            if !self.tool_guns.holders.contains_key(&conn) {
                let mut schematics = self.map_editor.schematic_names();
                // A dropdown's count and its choice are bytes.
                schematics.truncate(usize::from(u8::MAX));
                let holder = Holder {
                    schematic: (!schematics.is_empty()).then_some(0),
                    schematics,
                };
                self.tool_guns.holders.insert(conn, holder);
                self.sss_resend(conn, server, now);
            }
        }
    }

    fn show_hud(&mut self, conn: ConnectionId, hud: Hud, server: &mut MirrorServer, now: f64) {
        if hud.is_empty() {
            if let Some(screen) = self.tool_guns.huds.remove(&conn) {
                self.display_canvas_destroy(server, now, screen.canvas);
            }
            return;
        }
        let known = self.tool_guns.huds.remove(&conn);
        let is_new = known.is_none();
        let Some(mut screen) = known.or_else(|| self.build_screen(server, now)) else {
            return;
        };
        if screen.shown.as_ref() != Some(&hud) {
            self.fill_screen(&screen, &hud);
            screen.shown = Some(hud);
        }
        let canvas = screen.canvas;
        self.tool_guns.huds.insert(conn, screen);
        if is_new {
            self.display_canvas_spawn_to(server, now, canvas, conn);
        }
        // Flushing earlier would lose what changed since the canvas was sent.
        if self.display_canvases.observer_status(canvas, conn) == Some(ObserverStatus::Constructed)
        {
            self.display_canvas_flush(server, now, canvas);
        }
    }

    fn fill_screen(&mut self, screen: &Screen, hud: &Hud) {
        let mut edit = |id: i32, change: &dyn Fn(&mut Element)| {
            if let Some(element) = self.display_canvas_element_mut(screen.canvas, id) {
                change(element);
            }
        };
        let mut text = |id: i32, text: Option<&String>| {
            edit(id, &|e| {
                e.set_display_display(if text.is_some() { SHOWN } else { HIDDEN });
                if let Some(text) = text {
                    e.set_content(Some(text.clone()));
                }
            });
        };
        text(screen.target, hud.mode.as_ref().map(|(_, target)| target));
        text(screen.controls, hud.controls.as_ref());
        text(screen.object, hud.object.as_ref());
        text(screen.status, hud.status.as_ref());
        text(screen.toast, hud.toast.as_ref());
        let shown = |on: bool| if on { SHOWN } else { HIDDEN };
        edit(screen.bar, &|e| {
            e.set_display_display(shown(hud.mode.is_some()));
        });
        edit(screen.card, &|e| {
            e.set_display_display(shown(hud.controls.is_some() || hud.object.is_some()));
        });
        let mode = hud.mode.as_ref().map(|(mode, _)| *mode);
        for (id, (tab, _, [r, g, b])) in screen.tabs.into_iter().zip(TABS) {
            let active = mode == Some(tab);
            edit(id, &|e| {
                let color = if active { [r, g, b, 1.0] } else { MUTED };
                let alpha = |on: f32| [r, g, b, if active { on } else { 0.0 }];
                e.set_text_color(StyleColor::value(color));
                e.set_background_color(StyleColor::value(alpha(0.22)));
                border(e, 1.0, alpha(0.8));
            });
        }
    }

    /// `ToolGunHud`'s layout.
    fn build_screen(&mut self, server: &mut MirrorServer, now: f64) -> Option<Screen> {
        let canvas = self.display_canvas_create();
        // The canvas itself has to fill the screen: without a height of its own, every vertical
        // percentage below is a percentage of nothing.
        let root = self.display_canvas_element_mut(canvas, canvas)?;
        root.set_position_position(StyleEnum::value(1));
        root.set_position_top(percent(0.0));
        root.set_position_left(percent(0.0));
        root.set_size_width(percent(100.0));
        root.set_size_height(percent(100.0));
        let mut add = |parent: i32, text: bool, style: &dyn Fn(&mut Element)| {
            let id = if text {
                self.display_canvas_add_text(server, now, canvas, parent, "")
            } else {
                self.display_canvas_add_element(server, now, canvas, parent)
            }?;
            style(self.display_canvas_element_mut(canvas, id)?);
            Some(id)
        };
        // `Position`, `FlexDirection`, `Align` and `Justify`.
        let absolute = StyleEnum::value(1);
        let (column, row) = (StyleEnum::value(0), StyleEnum::value(2));
        let (align_center, justify_center) = (StyleEnum::value(2), StyleEnum::value(1));

        let top = add(canvas, false, &|e| {
            e.set_position_position(absolute);
            e.set_position_top(percent(2.4));
            e.set_position_left(percent(0.0));
            e.set_position_right(percent(0.0));
            e.set_flex_direction(row);
            e.set_align_justify_content(justify_center);
        })?;
        let bar = add(top, false, &|e| {
            panel(e, [0.04, 0.05, 0.07, 0.8]);
            padding(e, 4.0, 6.0);
            e.set_flex_direction(row);
            e.set_align_items(align_center);
        })?;
        let mut tabs = [0; 3];
        for (id, (_, name, _)) in tabs.iter_mut().zip(TABS) {
            *id = add(bar, true, &|e| {
                e.set_content(Some(name.to_owned()));
                label(e, 17.0, MUTED);
                e.set_text_font_style(StyleEnum::value(1));
                padding(e, 4.0, 12.0);
                radius(e, 5.0);
                e.set_spacing_margin_right(pixels(4.0));
            })?;
        }
        let target = add(bar, true, &|e| {
            label(e, 17.0, TEXT);
            e.set_text_font_style(StyleEnum::value(1));
            padding(e, 4.0, 10.0);
            e.set_spacing_margin_left(pixels(10.0));
            e.set_border_left_width(StyleFloat::value(1.0));
            e.set_border_left_color(StyleColor::value([1.0, 1.0, 1.0, 0.09]));
        })?;
        let card = add(canvas, false, &|e| {
            panel(e, [0.02, 0.03, 0.04, 0.93]);
            padding(e, 9.0, 13.0);
            e.set_position_position(absolute);
            e.set_position_left(percent(1.5));
            // Below the client's noclip hints, which end at a fifth of the screen.
            e.set_position_top(percent(22.0));
            e.set_size_min_width(pixels(220.0));
            e.set_size_max_width(percent(26.0));
        })?;
        let controls = add(card, true, &|e| label(e, 15.0, TEXT))?;
        let object = add(card, true, &|e| {
            label(e, 15.0, TEXT);
            e.set_spacing_margin_top(pixels(9.0));
        })?;
        let bottom = add(canvas, false, &|e| {
            e.set_position_position(absolute);
            e.set_position_bottom(percent(1.2));
            e.set_position_left(percent(0.0));
            e.set_position_right(percent(0.0));
            e.set_flex_direction(column);
            e.set_align_items(align_center);
        })?;
        let toast = add(bottom, true, &|e| {
            panel(e, [0.04, 0.05, 0.07, 0.8]);
            padding(e, 10.0, 14.0);
            let [r, g, b] = ACCENT;
            border(e, 1.0, [r, g, b, 0.55]);
            label(e, 20.0, TEXT);
            // `TextAnchor.UpperCenter`.
            e.set_text_align(StyleEnum::value(1));
            e.set_size_max_width(percent(55.0));
            e.set_spacing_margin_bottom(pixels(6.0));
        })?;
        let status = add(bottom, true, &|e| {
            panel(e, [0.04, 0.05, 0.07, 0.8]);
            padding(e, 5.0, 14.0);
            label(e, 17.0, MUTED);
        })?;
        Some(Screen {
            canvas,
            bar,
            tabs,
            target,
            card,
            controls,
            object,
            status,
            toast,
            shown: None,
        })
    }
}

/// `LengthUnit.Pixel` and `Percent`.
fn pixels(value: f32) -> StyleLength {
    StyleLength::value(Length { value, unit: 0 })
}

fn percent(value: f32) -> StyleLength {
    StyleLength::value(Length { value, unit: 1 })
}

fn padding(e: &mut Element, vertical: f32, horizontal: f32) {
    e.set_spacing_padding_top(pixels(vertical));
    e.set_spacing_padding_bottom(pixels(vertical));
    e.set_spacing_padding_left(pixels(horizontal));
    e.set_spacing_padding_right(pixels(horizontal));
}

fn radius(e: &mut Element, value: f32) {
    e.set_border_top_left_radius(pixels(value));
    e.set_border_top_right_radius(pixels(value));
    e.set_border_bottom_left_radius(pixels(value));
    e.set_border_bottom_right_radius(pixels(value));
}

fn border(e: &mut Element, width: f32, color: [f32; 4]) {
    e.set_border_top_width(StyleFloat::value(width));
    e.set_border_bottom_width(StyleFloat::value(width));
    e.set_border_left_width(StyleFloat::value(width));
    e.set_border_right_width(StyleFloat::value(width));
    e.set_border_top_color(StyleColor::value(color));
    e.set_border_bottom_color(StyleColor::value(color));
    e.set_border_left_color(StyleColor::value(color));
    e.set_border_right_color(StyleColor::value(color));
}

fn panel(e: &mut Element, background: [f32; 4]) {
    e.set_background_color(StyleColor::value(background));
    border(e, 1.0, [1.0, 1.0, 1.0, 0.09]);
    radius(e, 8.0);
}

fn label(e: &mut Element, size: f32, color: [f32; 4]) {
    // `FontType.LiberationSans`.
    e.set_text_font(1);
    e.set_text_font_size(pixels(size));
    e.set_text_color(StyleColor::value(color));
    // `WhiteSpace.Normal`.
    e.set_text_wrap(StyleEnum::value(0));
}
