//! Value-only projections for two committed facts. No registration, gating, or wire layout.
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::{CassieAnnouncementQueued, RadioToggled};

// This is the existing Named ingress limit, in UTF-8 bytes, not characters.
pub(super) const CASSIE_MAX_UTF8_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CassieMode {
    None,
    Automatic,
    Custom,
    Translation,
}

impl CassieMode {
    pub(super) const fn as_i32(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Automatic => 1,
            Self::Custom => 2,
            Self::Translation => 3,
        }
    }

    fn from_i32(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::None),
            1 => Some(Self::Automatic),
            2 => Some(Self::Custom),
            3 => Some(Self::Translation),
            _ => None,
        }
    }
}

pub(super) struct CassiePost<'a> {
    /// Borrows the native event for only the lifetime of a synchronous callback.
    pub(super) content: &'a str,
    pub(super) background: bool,
    pub(super) subtitles_mode: CassieMode,
    pub(super) priority: f32,
}

pub(super) fn project_cassie(fact: &CassieAnnouncementQueued) -> Option<CassiePost<'_>> {
    if fact.content.len() > CASSIE_MAX_UTF8_BYTES || !fact.priority.is_finite() {
        return None;
    }
    Some(CassiePost {
        content: &fact.content,
        background: fact.background,
        subtitles_mode: CassieMode::from_i32(fact.subtitles_mode)?,
        priority: fact.priority,
    })
}

pub(super) struct RadioPost {
    pub(super) connection_id: i32,
    pub(super) net_id: u32,
    pub(super) player_id: i32,
    pub(super) incarnation: u64,
    pub(super) serial: u16,
    pub(super) enabled: bool,
    // Preserve the engine's full byte. Stock PB1 uses 0/1; other catalog data can
    // use more ranges, and the engine has a 4-range fallback when none are loaded.
    pub(super) range: u8,
}

pub(super) fn project_radio(fact: &RadioToggled) -> Option<RadioPost> {
    if fact.connection_id == NO_CONNECTION {
        return None;
    }
    // Session already handled stale pending facts before dispatch. This projector
    // must not identify, resolve, replace, or infer the live state of the actor.
    Some(RadioPost {
        connection_id: fact.connection_id,
        net_id: fact.net_id,
        player_id: fact.player_id,
        incarnation: fact.player_incarnation,
        serial: u16::try_from(fact.serial).ok()?,
        enabled: fact.enabled,
        range: u8::try_from(fact.range).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cassie_projection_preserves_accepted_snapshot_without_reencoding() {
        let mut fact = CassieAnnouncementQueued {
            content: " A\0ё🙂 ".into(),
            background: true,
            subtitles_mode: 0,
            priority: -0.0,
        };
        for mode in 0..=3 {
            fact.subtitles_mode = mode;
            let p = project_cassie(&fact).unwrap();
            assert_eq!(p.content.as_bytes(), fact.content.as_bytes());
            assert_eq!(p.content.as_ptr(), fact.content.as_ptr());
            assert!(p.background);
            assert_eq!(p.subtitles_mode.as_i32(), mode);
            assert_eq!(p.priority.to_bits(), (-0.0f32).to_bits());
        }
        fact.content.clear();
        fact.priority = -1.0;
        fact.background = false;
        let p = project_cassie(&fact).unwrap();
        assert_eq!(p.content, "");
        assert!(!p.background);
        assert_eq!(p.subtitles_mode, CassieMode::Translation);
        assert_eq!(p.priority.to_bits(), (-1.0f32).to_bits());
    }

    #[test]
    fn cassie_projection_checks_utf8_byte_cap_finite_priority_and_mode() {
        let mut fact = CassieAnnouncementQueued {
            content: "é".repeat(CASSIE_MAX_UTF8_BYTES / 2),
            background: false,
            subtitles_mode: 1,
            priority: f32::MAX,
        };
        assert_eq!(project_cassie(&fact).unwrap().content.len(), 65_536);
        fact.content.push('a');
        assert!(project_cassie(&fact).is_none());
        fact.content.clear();
        for priority in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            fact.priority = priority;
            assert!(project_cassie(&fact).is_none());
        }
        fact.priority = 0.0;
        for mode in [-1, 4, i32::MAX] {
            fact.subtitles_mode = mode;
            assert!(project_cassie(&fact).is_none());
        }
    }

    #[test]
    fn radio_projection_preserves_sparse_actor_serial_and_full_range_byte() {
        let mut fact = RadioToggled {
            connection_id: 0,
            net_id: 0,
            player_id: -7,
            player_incarnation: 0,
            serial: 0,
            enabled: false,
            range: 0,
        };
        for range in [0, 1, 2, 3, 255] {
            for serial in [0, 42, u32::from(u16::MAX)] {
                fact.range = range;
                fact.serial = serial;
                fact.enabled = range & 1 != 0;
                let p = project_radio(&fact).unwrap();
                assert_eq!(
                    (p.connection_id, p.net_id, p.player_id, p.incarnation),
                    (0, 0, -7, 0)
                );
                assert_eq!(u32::from(p.serial), serial);
                assert_eq!(i32::from(p.range), range);
                assert_eq!(p.enabled, fact.enabled);
            }
        }
        // Separate delivered replacement fact; do not infer equality from a reused slot.
        fact.net_id = 88;
        fact.player_incarnation = 92;
        let p = project_radio(&fact).unwrap();
        assert_eq!((p.connection_id, p.net_id, p.incarnation), (0, 88, 92));
        for range in [-1, 256, i32::MAX] {
            fact.range = range;
            assert!(project_radio(&fact).is_none());
        }
        fact.range = 0;
        for serial in [u32::from(u16::MAX) + 1, u32::MAX] {
            fact.serial = serial;
            assert!(project_radio(&fact).is_none());
        }
        fact.serial = 1;
        fact.connection_id = -1;
        assert!(project_radio(&fact).is_none());
    }
}
