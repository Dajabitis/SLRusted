//! Screens that plugins build for one player: a DisplayKit canvas with a tree of elements, each
//! with styles of its own. Also the game's own hints.

use std::collections::HashMap;

use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer};

use crate::displaykit::{
    Element, Length, ObserverStatus, StyleColor, StyleEnum, StyleFloat, StyleLength, StyleRotate,
    StyleScale, StyleTextShadow, StyleTranslate,
};
use crate::session::Session;

/// Screens of one player, and elements of one screen. Far more than a player can read.
const MAX_SCREENS: usize = 64;
const MAX_ELEMENTS: usize = 1024;

#[derive(Default)]
pub(in crate::session) struct PluginScreens(HashMap<i32, Screen>);

struct Screen {
    conn: ConnectionId,
    elements: usize,
    changed: bool,
}

/// The numbers of one style. How many count, and what for, is up to the property.
pub type StyleValues = [f32; 7];

/// Sets one style of an element. The numbers of the properties are those of `StyleProperty` in the
/// SDK. False when the property is unknown or does not take such values.
fn set_style(element: &mut Element, property: u8, values: &StyleValues) -> bool {
    let [a, b, c, d, e, f, g] = *values;
    if values.iter().any(|value| !value.is_finite()) {
        return false;
    }
    match property {
        0..=26 => {
            let Some(length) = length(a, b).map(StyleLength::value) else {
                return false;
            };
            match property {
                0 => element.set_position_top(length),
                1 => element.set_position_right(length),
                2 => element.set_position_bottom(length),
                3 => element.set_position_left(length),
                4 => element.set_size_width(length),
                5 => element.set_size_height(length),
                6 => element.set_size_min_width(length),
                7 => element.set_size_min_height(length),
                8 => element.set_size_max_width(length),
                9 => element.set_size_max_height(length),
                10 => element.set_spacing_margin_top(length),
                11 => element.set_spacing_margin_right(length),
                12 => element.set_spacing_margin_bottom(length),
                13 => element.set_spacing_margin_left(length),
                14 => element.set_spacing_padding_top(length),
                15 => element.set_spacing_padding_right(length),
                16 => element.set_spacing_padding_bottom(length),
                17 => element.set_spacing_padding_left(length),
                18 => element.set_text_font_size(length),
                19 => element.set_text_letter_spacing(length),
                20 => element.set_text_word_spacing(length),
                21 => element.set_text_paragraph_spacing(length),
                22 => element.set_flex_basis(length),
                23 => element.set_border_top_left_radius(length),
                24 => element.set_border_top_right_radius(length),
                25 => element.set_border_bottom_right_radius(length),
                _ => element.set_border_bottom_left_radius(length),
            }
        }
        30 => element.set_display_opacity(StyleFloat::value(a)),
        31 => element.set_flex_shrink(StyleFloat::value(a)),
        32 => element.set_flex_grow(StyleFloat::value(a)),
        33 => element.set_border_top_width(StyleFloat::value(a)),
        34 => element.set_border_right_width(StyleFloat::value(a)),
        35 => element.set_border_bottom_width(StyleFloat::value(a)),
        36 => element.set_border_left_width(StyleFloat::value(a)),
        37 => element.set_text_outline_width(StyleFloat::value(a)),
        40 => element.set_background_color(StyleColor::value([a, b, c, d])),
        41 => element.set_border_top_color(StyleColor::value([a, b, c, d])),
        42 => element.set_border_right_color(StyleColor::value([a, b, c, d])),
        43 => element.set_border_bottom_color(StyleColor::value([a, b, c, d])),
        44 => element.set_border_left_color(StyleColor::value([a, b, c, d])),
        45 => element.set_text_color(StyleColor::value([a, b, c, d])),
        46 => element.set_text_outline_color(StyleColor::value([a, b, c, d])),
        50..=64 => {
            // How many values Unity's enum has.
            let count = match property {
                50..=53 | 63 => 2,
                54 | 60 | 62 => 4,
                55 => 3,
                56 | 58 | 59 => 5,
                57 => 6,
                61 => 9,
                _ => 22,
            };
            let Some(value) = (0..count).find(|&value| value as f32 == a) else {
                return false;
            };
            let choice = StyleEnum::value(value);
            match property {
                50 => element.set_position_position(choice),
                51 => element.set_display_display(choice),
                52 => element.set_display_visibility(choice),
                53 => element.set_display_overflow(choice),
                54 => element.set_flex_direction(choice),
                55 => element.set_flex_wrap(choice),
                56 => element.set_align_items(choice),
                57 => element.set_align_justify_content(choice),
                58 => element.set_align_align_self(choice),
                59 => element.set_align_align_content(choice),
                60 => element.set_text_font_style(choice),
                61 => element.set_text_align(choice),
                62 => element.set_text_wrap(choice),
                63 => element.set_text_overflow(choice),
                _ => element.set_text_font(value as u8),
            }
        }
        70 | 71 => {
            let (Some(x), Some(y)) = (length(a, b), length(c, d)) else {
                return false;
            };
            let point = StyleTranslate::value(x, y, 0.0);
            if property == 70 {
                element.set_transform_translate(point);
            } else {
                element.set_transform_origin(point);
            }
        }
        72 => element.set_transform_scale(StyleScale::value([a, b])),
        // Degrees.
        73 => element.set_transform_rotate(StyleRotate::value(a, 0)),
        74 => element.set_text_shadow(StyleTextShadow::value([a, b, c, d], e, [f, g])),
        _ => return false,
    }
    true
}

/// Pixels, or percents with a `unit` of 1.
fn length(value: f32, unit: f32) -> Option<Length> {
    matches!(unit, 0.0 | 1.0).then_some(Length {
        value,
        unit: unit as u8,
    })
}

impl Session {
    /// Starts a screen, which the player sees after [`Self::plugin_show_screen`]. The id is also
    /// that of its root element.
    pub fn plugin_open_screen(
        &mut self,
        conn: ConnectionId,
        sort_order: Option<i32>,
    ) -> Option<i32> {
        let screens = &self.plugin_screens.0;
        if screens
            .values()
            .filter(|screen| screen.conn == conn)
            .count()
            >= MAX_SCREENS
        {
            return None;
        }
        let canvas = self.display_canvas_create();
        if sort_order.is_some() {
            self.display_canvas_element_mut(canvas, canvas)?
                .set_sort_order(sort_order);
        }
        let screen = Screen {
            conn,
            elements: 0,
            changed: false,
        };
        self.plugin_screens.0.insert(canvas, screen);
        Some(canvas)
    }

    /// Adds a text, or a box without one. As in the game, a player who has the screen already does
    /// not get what is added later.
    pub fn plugin_add_to_screen(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        parent: i32,
        text: Option<&str>,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<i32> {
        if self.plugin_screen(conn, canvas)?.elements >= MAX_ELEMENTS {
            return None;
        }
        let element = match text {
            Some(text) => self.display_canvas_add_text(server, now, canvas, parent, text),
            None => self.display_canvas_add_element(server, now, canvas, parent),
        }?;
        self.plugin_screen(conn, canvas)?.elements += 1;
        Some(element)
    }

    /// False when the element is not there or a style is not possible; the styles before it count.
    pub fn plugin_style_screen(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        element: i32,
        styles: impl IntoIterator<Item = (u8, StyleValues)>,
    ) -> bool {
        let Some(screen) = self.plugin_screen(conn, canvas) else {
            return false;
        };
        screen.changed = true;
        self.display_canvas_element_mut(canvas, element)
            .is_some_and(|element| {
                styles
                    .into_iter()
                    .all(|(property, values)| set_style(element, property, &values))
            })
    }

    pub fn plugin_write_on_screen(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        element: i32,
        text: &str,
    ) -> bool {
        let Some(screen) = self.plugin_screen(conn, canvas) else {
            return false;
        };
        screen.changed = true;
        let element = self.display_canvas_element_mut(canvas, element);
        element
            .map(|element| element.set_content(Some(text.to_owned())))
            .is_some()
    }

    pub fn plugin_show_screen(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if self.plugin_screen(conn, canvas).is_none() {
            return false;
        }
        self.display_canvas_spawn_to(server, now, canvas, conn);
        true
    }

    pub fn plugin_close_screen(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if self.plugin_screen(conn, canvas).is_none() {
            return false;
        }
        self.plugin_screens.0.remove(&canvas);
        self.display_canvas_destroy(server, now, canvas);
        true
    }

    fn plugin_screen(&mut self, conn: ConnectionId, canvas: i32) -> Option<&mut Screen> {
        let screen = self.plugin_screens.0.get_mut(&canvas);
        screen.filter(|screen| screen.conn == conn)
    }

    /// Sends what changed. A client that is still building its canvas gets it afterwards.
    pub(in crate::session) fn update_plugin_screens(
        &mut self,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut ready = Vec::new();
        for (&canvas, screen) in &mut self.plugin_screens.0 {
            let status = self.display_canvases.observer_status(canvas, screen.conn);
            if screen.changed && status == Some(ObserverStatus::Constructed) {
                screen.changed = false;
                ready.push(canvas);
            }
        }
        for canvas in ready {
            self.display_canvas_flush(server, now, canvas);
        }
    }

    pub(in crate::session) fn forget_plugin_screens(&mut self, conn: ConnectionId) {
        let canvases = &mut self.display_canvases;
        self.plugin_screens.0.retain(|&canvas, screen| {
            let stays = screen.conn != conn;
            if !stays {
                // Nobody else sees it, so there is nobody to tell.
                canvases.destroy(canvas);
            }
            stays
        });
    }

    /// `HintDisplay.Show(new TextHint(text, [new StringHintParameter("")], null, duration))`.
    pub fn plugin_hint(
        &self,
        conn: ConnectionId,
        text: &str,
        duration: f32,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        server.is_ready(conn)
            && server.send_packed(conn, &hint_message(text, duration), RELIABLE, now)
    }
}

fn hint_message(text: &str, duration: f32) -> Vec<u8> {
    /// `HintMessageTypes.TextHint`.
    const TEXT_HINT: u8 = 1;
    /// `HintParameterType.Text`.
    const TEXT_PARAMETER: u8 = 0;
    let mut w = NetworkWriter::new();
    w.write_u8(TEXT_HINT).write_f32(duration);
    // No array of effects, and one empty parameter.
    w.write_i32(-1).write_i32(1);
    w.write_u8(TEXT_PARAMETER).write_string(Some(""));
    w.write_string(Some(text));
    pack(message_id("Hints.HintMessage"), w.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::displaykit::ElementKind;

    #[test]
    fn styles_take_only_values_they_can_have() {
        let mut element = Element::new(ElementKind::Plain);
        let style = |a, b| [a, b, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!(set_style(&mut element, 4, &style(50.0, 1.0)));
        let half = Length {
            value: 50.0,
            unit: 1,
        };
        assert_eq!(element.size.width, StyleLength::value(half));
        // No such unit, no such `Position`, half a choice, no such property, no number.
        assert!(!set_style(&mut element, 4, &style(50.0, 2.0)));
        assert!(!set_style(&mut element, 50, &style(2.0, 0.0)));
        assert!(!set_style(&mut element, 57, &style(1.5, 0.0)));
        assert!(!set_style(&mut element, 27, &style(1.0, 0.0)));
        assert!(!set_style(&mut element, 30, &style(f32::NAN, 0.0)));
    }

    #[test]
    fn a_hint_is_a_text_with_one_empty_parameter() {
        let message = hint_message("Hi", 3.0);
        let mut expected = vec![1, 0, 0, 0x40, 0x40, 0xFF, 0xFF, 0xFF, 0xFF, 1, 0, 0, 0];
        expected.extend([0, 1, 0, 3, 0, b'H', b'i']);
        assert_eq!(message, pack(message_id("Hints.HintMessage"), &expected));
    }
}
