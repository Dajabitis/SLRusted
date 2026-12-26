//! Texts, hints and DisplayKit screens that plugins show to one player.

use sl_game::displaykit::Length;
use sl_game::session::plugins::players::TextPlace;
use slforge_host::game::Handle;

use super::super::{resolve_player_v1, with_player_api};
use super::{accepted, broadcast_text};

/// `top, right, bottom, left, translate x, translate y, font size` as value and
/// `UnityEngine.UIElements.LengthUnit`, then `TextAnchor` and `FontType`, the left margin, a color
/// and a scale. NaN is unset.
const TEXT_PLACE_VALUES: usize = 23;

fn text_place(values: &[f32; TEXT_PLACE_VALUES]) -> Option<TextPlace> {
    let mut lengths = [None; 8];
    let pairs = values[..14]
        .as_chunks::<2>()
        .0
        .iter()
        .chain(values[16..18].as_chunks::<2>().0);
    for (length, pair) in lengths.iter_mut().zip(pairs) {
        if pair[0].is_nan() {
            continue;
        }
        if !pair[0].is_finite() || !matches!(pair[1], 0.0 | 1.0) {
            return None;
        }
        *length = Some(Length {
            value: pair[0],
            unit: pair[1] as u8,
        });
    }
    let whole = |value: f32, count: i32| {
        (value.fract() == 0.0 && (0.0..count as f32).contains(&value)).then_some(value as i32)
    };
    // `TextAnchor` has 9 values and `FontType` 22.
    let align = match values[14] {
        value if value.is_nan() => None,
        value => Some(whole(value, 9)?),
    };
    let [top, right, bottom, left, x, y, font_size, margin_left] = lengths;
    let color: [f32; 4] = values[18..22].try_into().ok()?;
    let color = (!color[0].is_nan()).then_some(color);
    let scale = Some(values[22]).filter(|scale| !scale.is_nan());
    if color.is_some_and(|c| c.iter().any(|part| !(0.0..=1.0).contains(part)))
        || scale.is_some_and(|scale| !scale.is_finite())
    {
        return None;
    }
    Some(TextPlace {
        top,
        right,
        bottom,
        left,
        translate: x.zip(y),
        font_size,
        align,
        font: whole(values[15], 22)? as u8,
        margin_left,
        color,
        scale,
    })
}

pub(super) unsafe extern "C" fn player_show_text(
    ctx: *mut (),
    handle: Handle,
    text: *const u8,
    text_len: i32,
    place: *const f32,
    place_len: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if place.is_null() || out.is_null() || place_len != TEXT_PLACE_VALUES as i32 {
            return 3;
        }
        let (Some(text), Some(place)) = (
            broadcast_text(text, text_len),
            text_place(&place.cast::<[f32; TEXT_PLACE_VALUES]>().read_unaligned()),
        ) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        let Some(id) = session.plugin_show_text(conn, &text, &place, &mut *api.server, api.now)
        else {
            return 2;
        };
        out.write(id);
        0
    })
}

pub(super) unsafe extern "C" fn player_change_text(
    ctx: *mut (),
    handle: Handle,
    id: i32,
    text: *const u8,
    text_len: i32,
    place: *const f32,
    place_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if place.is_null() || place_len != TEXT_PLACE_VALUES as i32 {
            return 3;
        }
        let (Some(text), Some(place)) = (
            broadcast_text(text, text_len),
            text_place(&place.cast::<[f32; TEXT_PLACE_VALUES]>().read_unaligned()),
        ) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_change_text(conn, id, &text, Some(&place)))
    })
}

pub(super) unsafe extern "C" fn player_hide_text(ctx: *mut (), handle: Handle, id: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_hide_text(conn, id, &mut *api.server, api.now))
    })
}

/// Hints on the screen for this long, in seconds, are as good as forever.
const MAX_HINT_DURATION: f32 = 3600.0;

pub(super) unsafe extern "C" fn player_hint(
    ctx: *mut (),
    handle: Handle,
    text: *const u8,
    text_len: i32,
    duration: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(text) = screen_content(text, text_len) else {
            return 3;
        };
        if !(0.0..=MAX_HINT_DURATION).contains(&duration) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&*api.session).plugin_hint(conn, &text, duration, &mut *api.server, api.now))
    })
}

/// As [`broadcast_text`], but a text on the screen may be empty.
unsafe fn screen_content(text: *const u8, len: i32) -> Option<String> {
    if len == 0 && !text.is_null() {
        return Some(String::new());
    }
    unsafe { broadcast_text(text, len) }
}

pub(super) unsafe extern "C" fn screen_open(
    ctx: *mut (),
    handle: Handle,
    has_sort_order: i32,
    sort_order: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let sort_order = (has_sort_order != 0).then_some(sort_order);
        let Some(id) = resolve_player_v1(api, handle)
            .and_then(|conn| (&mut *api.session).plugin_open_screen(conn, sort_order))
        else {
            return 2;
        };
        out.write(id);
        0
    })
}

/// A null text adds a box.
pub(super) unsafe extern "C" fn screen_add(
    ctx: *mut (),
    handle: Handle,
    screen: i32,
    parent: i32,
    text: *const u8,
    text_len: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let content = screen_content(text, text_len);
        if out.is_null() || (content.is_none() && !text.is_null()) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(element) = (&mut *api.session).plugin_add_to_screen(
            conn,
            screen,
            parent,
            content.as_deref(),
            &mut *api.server,
            api.now,
        ) else {
            return 2;
        };
        out.write(element);
        0
    })
}

/// A property and its values.
const STYLE_VALUES: usize = 8;

/// More than there are properties.
const MAX_STYLES: usize = 64;

pub(super) unsafe extern "C" fn screen_style(
    ctx: *mut (),
    handle: Handle,
    screen: i32,
    element: i32,
    styles: *const f32,
    count: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(count) = usize::try_from(count)
            .ok()
            .filter(|count| (1..=MAX_STYLES).contains(count) && !styles.is_null())
        else {
            return 3;
        };
        // SAFETY: the caller gives `count` styles that live until this returns.
        let styles = std::slice::from_raw_parts(styles.cast::<[f32; STYLE_VALUES]>(), count);
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let styles = styles.iter().map(|&[property, ref values @ ..]| {
            // 255 is no property.
            let whole = property.fract() == 0.0 && (0.0..255.0).contains(&property);
            (if whole { property as u8 } else { u8::MAX }, *values)
        });
        accepted((&mut *api.session).plugin_style_screen(conn, screen, element, styles))
    })
}

pub(super) unsafe extern "C" fn screen_text(
    ctx: *mut (),
    handle: Handle,
    screen: i32,
    element: i32,
    text: *const u8,
    text_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(text) = screen_content(text, text_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_write_on_screen(conn, screen, element, &text))
    })
}

pub(super) unsafe extern "C" fn screen_show(ctx: *mut (), handle: Handle, screen: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        accepted(session.plugin_show_screen(conn, screen, &mut *api.server, api.now))
    })
}

pub(super) unsafe extern "C" fn screen_close(ctx: *mut (), handle: Handle, screen: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        accepted(session.plugin_close_screen(conn, screen, &mut *api.server, api.now))
    })
}
