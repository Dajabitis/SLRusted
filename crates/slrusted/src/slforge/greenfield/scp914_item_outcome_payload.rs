//! Pure bounded values from the committed per-source SCP-914 outcome.
//! No ABI layout, allocated transport storage, player lookup or registration.
use sl_plugin_api::{Scp914ItemOutcome, Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource};

pub(super) const MAX_OUTPUTS: usize = 4096;
const WORLD: u8 = 0;
const INVENTORY: u8 = 1;
const RESERVE_AMMO: u8 = 2;
const HAS_POSITION: u8 = 1;
const HAS_AMMO_ROUNDS: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ProjectionError {
    TooManyOutputs,
    Unrepresentable,
}

#[derive(Clone, Copy)]
pub(super) struct OutcomeHeader {
    pub(super) scene: u64,
    pub(super) setting: u8,
    pub(super) source_kind: u8,
    pub(super) source_item_type: i32,
    pub(super) source_serial: u16,
    pub(super) source_net_id: u32,
    pub(super) source_was_held: u8,
}

#[derive(Clone, Copy)]
pub(super) struct OutcomeRow {
    pub(super) kind: u8,
    pub(super) flags: u8,
    pub(super) serial: u16,
    pub(super) item_type: i32,
    pub(super) net_id: u32,
    pub(super) position: [f32; 3],
    pub(super) rounds: u16,
}

pub(super) struct ProjectedOutcome<'a> {
    pub(super) header: OutcomeHeader,
    outputs: &'a [Scp914ItemOutput],
}

impl ProjectedOutcome<'_> {
    /// Caller may collect these in the single existing transport buffer.
    /// Abort the whole outcome on the first Err; never emit a partial prefix.
    pub(super) fn rows(
        &self,
    ) -> impl ExactSizeIterator<Item = Result<OutcomeRow, ProjectionError>> + '_ {
        self.outputs.iter().map(encode_row)
    }
}

pub(super) fn project_outcome(
    fact: &Scp914ItemOutcome,
) -> Result<ProjectedOutcome<'_>, ProjectionError> {
    let outputs = fact.outputs();
    if outputs.len() > MAX_OUTPUTS {
        return Err(ProjectionError::TooManyOutputs);
    }
    let setting = match fact.setting() {
        Scp914ItemSetting::Rough => 0,
        Scp914ItemSetting::Coarse => 1,
        Scp914ItemSetting::OneToOne => 2,
        Scp914ItemSetting::Fine => 3,
        Scp914ItemSetting::VeryFine => 4,
        _ => return Err(ProjectionError::Unrepresentable),
    };
    let (source_kind, source_item_type, source_serial, source_net_id, source_was_held) =
        match fact.source() {
            Scp914ItemSource::WorldPickup {
                item_type,
                serial,
                net_id,
                ..
            } => (WORLD, item_type, serial, net_id, 0),
            Scp914ItemSource::InventoryItem {
                item_type,
                serial,
                was_held,
                ..
            } => (INVENTORY, item_type, serial, 0, u8::from(was_held)),
            _ => return Err(ProjectionError::Unrepresentable),
        };
    Ok(ProjectedOutcome {
        header: OutcomeHeader {
            scene: fact.scene(),
            setting,
            source_kind,
            source_item_type,
            source_serial,
            source_net_id,
            source_was_held,
        },
        outputs,
    })
}

fn encode_row(output: &Scp914ItemOutput) -> Result<OutcomeRow, ProjectionError> {
    Ok(match *output {
        Scp914ItemOutput::WorldPickup {
            item_type,
            serial,
            net_id,
            position,
            ammo_rounds,
            ..
        } => {
            let flags = (u8::from(position.is_some()) * HAS_POSITION)
                | (u8::from(ammo_rounds.is_some()) * HAS_AMMO_ROUNDS);
            OutcomeRow {
                kind: WORLD,
                flags,
                item_type,
                serial,
                net_id,
                position: position.unwrap_or_default(),
                rounds: ammo_rounds.unwrap_or_default(),
            }
        }
        Scp914ItemOutput::InventoryItem {
            item_type, serial, ..
        } => OutcomeRow {
            kind: INVENTORY,
            flags: 0,
            item_type,
            serial,
            net_id: 0,
            position: [0.0; 3],
            rounds: 0,
        },
        Scp914ItemOutput::ReserveAmmo {
            item_type, rounds, ..
        } => OutcomeRow {
            kind: RESERVE_AMMO,
            flags: 0,
            item_type,
            serial: 0,
            net_id: 0,
            position: [0.0; 3],
            rounds,
        },
        _ => return Err(ProjectionError::Unrepresentable),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> Scp914ItemSource {
        Scp914ItemSource::InventoryItem {
            item_type: -42,
            serial: 0,
            was_held: true,
        }
    }

    #[test]
    fn bounded_outcome_distinguishes_empty_included_and_over_limit() {
        let row = Scp914ItemOutput::ReserveAmmo {
            item_type: 9,
            rounds: 0,
        };
        for size in [0, 1, MAX_OUTPUTS] {
            let fact = Scp914ItemOutcome::new(
                u64::MAX,
                Scp914ItemSetting::Fine,
                source(),
                vec![row; size],
            );
            let p = project_outcome(&fact).unwrap();
            assert_eq!(p.header.scene, u64::MAX);
            assert_eq!(p.header.setting, 3);
            assert_eq!(p.header.source_kind, INVENTORY);
            assert_eq!(p.header.source_item_type, -42);
            assert_eq!(p.header.source_serial, 0);
            assert_eq!(p.header.source_net_id, 0);
            assert_eq!(p.header.source_was_held, 1);
            let mut rows = p.rows();
            assert_eq!(rows.len(), size);
            assert_eq!(
                rows.next().map(|r| r.unwrap().rounds),
                (size != 0).then_some(0)
            );
            assert_eq!(rows.len(), size.saturating_sub(1));
        }
        let fact = Scp914ItemOutcome::new(
            1,
            Scp914ItemSetting::VeryFine,
            source(),
            vec![row; MAX_OUTPUTS + 1],
        );
        assert!(matches!(
            project_outcome(&fact),
            Err(ProjectionError::TooManyOutputs)
        ));
    }

    #[test]
    fn bounded_outcome_keeps_copied_order_presence_and_f32_bits() {
        let position = [-0.0, f32::from_bits(0x7FC0_1234), f32::INFINITY];
        let source = Scp914ItemSource::WorldPickup {
            item_type: i32::MIN,
            serial: u16::MAX,
            net_id: 0,
        };
        let fact = Scp914ItemOutcome::new(
            8,
            Scp914ItemSetting::Rough,
            source,
            vec![
                Scp914ItemOutput::WorldPickup {
                    item_type: -1,
                    serial: 0,
                    net_id: 0,
                    position: Some(position),
                    ammo_rounds: Some(0),
                },
                Scp914ItemOutput::InventoryItem {
                    item_type: -2,
                    serial: 811,
                },
                Scp914ItemOutput::WorldPickup {
                    item_type: -3,
                    serial: 12,
                    net_id: u32::MAX,
                    position: None,
                    ammo_rounds: None,
                },
                Scp914ItemOutput::ReserveAmmo {
                    item_type: -4,
                    rounds: u16::MAX,
                },
            ],
        );
        let outcome = project_outcome(&fact).unwrap();
        assert_eq!((outcome.header.scene, outcome.header.setting), (8, 0));
        assert_eq!(
            (
                outcome.header.source_kind,
                outcome.header.source_item_type,
                outcome.header.source_serial,
                outcome.header.source_net_id,
                outcome.header.source_was_held
            ),
            (WORLD, i32::MIN, u16::MAX, 0, 0)
        );
        let rows = outcome.rows().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(
            rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
            [WORLD, INVENTORY, WORLD, RESERVE_AMMO]
        );
        assert_eq!(
            rows.iter().map(|row| row.item_type).collect::<Vec<_>>(),
            [-1, -2, -3, -4]
        );
        assert_eq!(rows[0].flags, HAS_POSITION | HAS_AMMO_ROUNDS);
        assert_eq!(
            rows[0].position.map(f32::to_bits),
            position.map(f32::to_bits)
        );
        assert_eq!((rows[0].serial, rows[0].net_id, rows[0].rounds), (0, 0, 0));
        assert_eq!((rows[1].serial, rows[1].rounds), (811, 0));
        assert_eq!(
            (
                rows[2].flags,
                rows[2].net_id,
                rows[2].position,
                rows[2].rounds
            ),
            (0, u32::MAX, [0.0; 3], 0)
        );
        assert_eq!(
            (
                rows[3].flags,
                rows[3].serial,
                rows[3].net_id,
                rows[3].rounds
            ),
            (0, 0, 0, u16::MAX)
        );
    }
}
