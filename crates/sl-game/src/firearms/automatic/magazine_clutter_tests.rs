use std::collections::BTreeSet;
use std::path::PathBuf;

use super::*;
use crate::firearms::attachments::slot;
use crate::firearms::types::RawItems;
use crate::firearms::{ArchetypeState, FirearmTemplates, Firearms};

#[derive(Clone, Copy, Debug)]
struct Call {
    item: i32,
    sync: u8,
    clip: &'static str,
    frame: u16,
    fps: u8,
    drop_call: usize,
}

// Independent projection of the 22 raw Unity RuntimeOnly invocations in the pinned PB1 assets.
// Not derived from the runtime's selected reload state or the extracted policy list.
const CALLS: &[Call] = &[
    Call::new(13, 5, "reload_empty", 31, 60, 1),
    Call::new(13, 6, "reload_extendedMag_empty", 29, 60, 1),
    Call::new(20, 5, "reload_shortMag_combat", 37, 60, 1),
    Call::new(20, 6, "reload_combat", 38, 60, 1),
    Call::new(20, 7, "reload_extMag_combat", 40, 60, 1),
    Call::new(21, 5, "VEC_RIG_reload_empty", 63, 60, 1),
    Call::new(23, 5, "Fsp9_RIG_reload_combat", 17, 60, 1),
    Call::new(24, 5, "reload", 43, 24, 0),
    Call::new(30, 5, "reload_empty", 33, 60, 1),
    Call::new(30, 6, "extMag_reload_empty", 34, 60, 1),
    Call::new(39, 7, "ReloadFromUnload_Stock", 107, 60, 0),
    Call::new(39, 7, "ReloadFromUnload", 108, 60, 0),
    Call::new(39, 7, "Reload_Rare", 135, 60, 0),
    Call::new(39, 7, "Reload_Stock", 142, 60, 0),
    Call::new(39, 7, "Reload_M", 146, 60, 0),
    Call::new(39, 7, "Reload", 147, 60, 0),
    Call::new(40, 5, "reload_combat", 62, 60, 1),
    Call::new(40, 6, "reload_combat_extMag", 55, 60, 1),
    Call::new(48, 5, "reloadEmpty", 31, 60, 1),
    Call::new(52, 5, "ReloadEmptyAR", 45, 60, 1),
    Call::new(52, 6, "ReloadEmptyBetaC", 56, 60, 1),
    Call::new(53, 6, "reloadEmpty", 57, 60, 1),
];

impl Call {
    const fn new(
        item: i32,
        sync: u8,
        clip: &'static str,
        frame: u16,
        fps: u8,
        drop_call: usize,
    ) -> Self {
        Self {
            item,
            sync,
            clip,
            frame,
            fps,
            drop_call,
        }
    }

    fn seconds(self) -> f32 {
        f32::from(self.frame) / f32::from(self.fps)
    }

    fn pin(self) -> (i32, u8, &'static str, u32, u32, usize) {
        (
            self.item,
            self.sync,
            self.clip,
            f32::from(self.frame).to_bits(),
            f32::from(self.fps).to_bits(),
            self.drop_call,
        )
    }
}

fn items() -> String {
    let path = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .join("world/items.json");
    std::fs::read_to_string(path).expect("exact PB1 magazine fixture, no synthetic fallback")
}

#[test]
#[ignore = "requires exact authored PB1 magazine clutter metadata"]
fn pb1_authored_magazine_clutter_metadata_matches_all_stock_rows() {
    let raw: RawItems = serde_json::from_str(&items()).unwrap();
    let mut actual = Vec::new();
    let mut policies = Vec::new();
    for item in &raw.items {
        let Some(firearm) = &item.firearm else {
            continue;
        };
        for (index, module) in firearm.subcomponents.iter().enumerate() {
            if let Some(empty) = module.fields["server_magazine_drop"]["requires_empty"].as_bool() {
                assert!(module.script.ends_with(".ClutterDroppingModule"));
                policies.push((item.item_type, u8::try_from(index).unwrap(), empty));
                if item.item_type == 21 && index == 5 {
                    let overrides = module.fields["_attachmentOverrides"].as_array().unwrap();
                    assert_eq!(overrides.len(), 1);
                }
            }
        }
        for event in &firearm.events {
            for (index, call) in event.calls.iter().enumerate() {
                if call.method != "ServerDropClutter" {
                    continue;
                }
                let target = call.target.as_ref().unwrap();
                assert!(target.script.ends_with(".ClutterDroppingModule"));
                let sync = u8::try_from(target.index.unwrap()).unwrap();
                let clip = event.clip.as_ref().unwrap();
                let methods: Vec<_> = event
                    .calls
                    .iter()
                    .map(|call| call.method.as_str())
                    .collect();
                match item.item_type {
                    24 => assert_eq!(methods, ["ServerDropClutter", "ServerRemoveMagazine"]),
                    39 => assert_eq!(methods, ["ServerDropClutter"]),
                    _ => assert_eq!(methods, ["ServerRemoveMagazine", "ServerDropClutter"]),
                }
                actual.push((
                    item.item_type,
                    sync,
                    clip.name.as_str(),
                    event.frame.to_bits(),
                    clip.sample_rate.to_bits(),
                    index,
                ));
            }
        }
    }
    let mut expected = CALLS.iter().map(|call| call.pin()).collect::<Vec<_>>();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(actual, expected);
    let known_policies: BTreeSet<_> = CALLS
        .iter()
        .map(|call| (call.item, call.sync, call.item == 24))
        .collect();
    policies.sort_unstable();
    assert_eq!(policies, known_policies.into_iter().collect::<Vec<_>>());
    assert_eq!(policies.len(), 17);
}

struct Bank {
    kind: i32,
    rounds: u16,
}

impl AmmoBank for Bank {
    fn ammo(&self, kind: i32) -> u16 {
        assert_eq!(kind, self.kind);
        self.rounds
    }
    fn add_ammo(&mut self, kind: i32, count: i32) {
        assert_eq!(kind, self.kind);
        self.rounds = u16::try_from(i32::from(self.rounds) + count).expect("ammo conservation");
    }
}

fn drops(effects: &[Effect]) -> Vec<u8> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::DropMagazineClutter { sync_id } => Some(*sync_id),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Empty,
    Partial,
    ChamberOnly,
    Full,
    CancelBefore,
    CancelAfter,
}

#[test]
#[ignore = "requires exact authored PB1 magazine clutter metadata"]
fn pb1_all_detachable_clutter_routes_and_cancellations() {
    let templates = FirearmTemplates::parse(&items()).unwrap();
    // Ammo-slot animator ordinals, not component IDs. Crossvec ordinals 0/1 exercise the
    // stock/default and alternate template that agree on exactly the same server gate.
    let variants: &[(i32, &[u8])] = &[
        (13, &[5, 6]),
        (20, &[6, 7, 5, 5]),
        (21, &[5, 5]),
        (23, &[5]),
        (24, &[5]),
        (30, &[5, 5, 6, 6]),
        (40, &[5, 5, 6, 6]),
        (48, &[5]),
        (52, &[6, 5]),
        (53, &[6]),
    ];
    let scenarios = [
        Scenario::Empty,
        Scenario::Partial,
        Scenario::ChamberOnly,
        Scenario::Full,
        Scenario::CancelBefore,
        Scenario::CancelAfter,
    ];
    let mut covered = BTreeSet::new();
    let mut crossvec_codes = BTreeSet::new();
    for &(kind, ordinals) in variants {
        let template = templates.get(kind).expect("authored magazine weapon");
        let choices: Vec<_> = template
            .attachment_table
            .attachments
            .iter()
            .enumerate()
            .filter(|(_, attachment)| attachment.slot == slot::AMMUNITION)
            .map(|(bit, _)| 1u32.checked_shl(u32::try_from(bit).unwrap()).unwrap())
            .collect();
        assert_eq!(ordinals.len(), choices.len().max(1));
        for (ordinal, &sync) in ordinals.iter().enumerate() {
            let code = choices.get(ordinal).copied().unwrap_or(0);
            let validated = template.validate_code(code);
            if code != 0 && validated & code == 0 {
                continue; // the original firearm blacklists this attachment
            }
            if kind == 21 {
                crossvec_codes.insert(validated);
            }
            let call = CALLS
                .iter()
                .copied()
                .find(|call| (call.item, call.sync) == (kind, sync))
                .unwrap();
            covered.insert((kind, sync));
            for scenario in scenarios {
                let serial = 128;
                let mut firearms = Firearms::new(templates.clone());
                let mut bank = Bank {
                    kind: template.ammo_type,
                    rounds: 300,
                };
                let limit = template.ammo_max(validated);
                assert!(limit > 3);
                let rounds = match scenario {
                    Scenario::Partial => 3,
                    Scenario::Full => limit,
                    _ => 0,
                };
                let chamber = i32::from(scenario == Scenario::ChamberOnly);
                let label = format!("{call:?} ordinal {ordinal} {scenario:?}");
                firearms.on_added(serial, kind, AddReason::AdminCommand, code, &mut bank);
                firearms.on_equipped(serial, 0.0);
                firearms.update(serial, &mut bank, 10.0);
                let firearm = firearms.get_mut(serial).unwrap();
                assert_eq!(firearm.code, validated, "{label}");
                let ArchetypeState::Automatic(state) = &mut firearm.state else {
                    panic!("{label}: not detachable")
                };
                assert!(!state.busy());
                // Set only the precondition of interest (magazine inserted, exact rounds,
                // or chamber only). The real reload command selects and runs the animation.
                state.magazine = rounds + 1;
                state.chambered = chamber;
                state.cocked = true;
                let total = rounds + chamber + i32::from(bank.rounds);
                let now = 12.0;
                let effects = firearms
                    .on_command(serial, &[template.reloader_sync_id(), 0], &mut bank, now)
                    .unwrap();
                assert!(drops(&effects).is_empty(), "{label} ejected at admission");
                let firearm = firearms.get(serial).unwrap();
                if scenario == Scenario::Full {
                    assert!(!firearm.busy(), "{label} full reload must be refused");
                    assert!(
                        drops(&firearms.update(serial, &mut bank, now + 15.0)).is_empty(),
                        "{label}"
                    );
                } else {
                    let ArchetypeState::Automatic(state) = &firearm.state else {
                        unreachable!()
                    };
                    let job = state.job.as_ref().expect(&label);
                    let actual: Vec<_> = job
                        .sequence
                        .events
                        .iter()
                        .filter_map(|&(at, op)| {
                            if let Op::DropMagazineClutter(id) = op {
                                Some((at, id))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let has_drop = chamber == 0 || kind == 24;
                    if has_drop {
                        assert_eq!(
                            actual,
                            [(call.seconds(), sync)],
                            "{label} wrong authoritative clip"
                        );
                        let order: Vec<_> = job
                            .sequence
                            .events
                            .iter()
                            .filter_map(|&(at, op)| {
                                (at == call.seconds()
                                    && matches!(
                                        op,
                                        Op::DropMagazineClutter(_) | Op::RemoveMagazine
                                    ))
                                .then_some(op)
                            })
                            .collect();
                        let expected = if kind == 24 {
                            [Op::DropMagazineClutter(sync), Op::RemoveMagazine]
                        } else {
                            [Op::RemoveMagazine, Op::DropMagazineClutter(sync)]
                        };
                        assert_eq!(order, expected, "{label} same-frame authored order");
                        assert_eq!(
                            matches!(job.rate_parameter, RateParameter::Constant),
                            (kind, sync) == (30, 6),
                            "{label} authored clock"
                        );
                    } else {
                        assert!(actual.is_empty(), "{label} tactical has no authored Drop");
                    }
                    // Measure the event boundary on the actual job clock, not a delayed effect
                    // inserted by the test. A non-Drop tactical branch uses its normal tick.
                    let event_time = now + f64::from(call.seconds() / job.speed);
                    let epsilon = 0.002;
                    assert!(
                        drops(&firearms.update(serial, &mut bank, event_time - epsilon)).is_empty(),
                        "{label} early ejection"
                    );
                    if scenario == Scenario::CancelBefore {
                        assert!(
                            drops(&firearms.on_holstered_with_bank(serial, &mut bank)).is_empty(),
                            "{label}"
                        );
                    }
                    let actual = drops(&firearms.update(serial, &mut bank, event_time + epsilon));
                    let expected = has_drop
                        && scenario != Scenario::CancelBefore
                        && (kind != 24 || rounds == 0);
                    assert_eq!(
                        actual,
                        if expected { vec![sync] } else { Vec::new() },
                        "{label} wrong event, cancel, or stored-ammo gate"
                    );
                    if scenario == Scenario::CancelAfter {
                        assert!(
                            drops(&firearms.on_holstered_with_bank(serial, &mut bank)).is_empty(),
                            "{label}"
                        );
                    }
                    assert!(
                        drops(&firearms.update(serial, &mut bank, now + 15.0)).is_empty(),
                        "{label} duplicate"
                    );
                }
                let after = firearms.get(serial).unwrap();
                assert_eq!(
                    after.magazine_ammo() + after.chambered() + i32::from(bank.rounds),
                    total,
                    "{label}"
                );
            }
        }
    }
    // The six authored item-39 invocations are proven as raw rows above, but this
    // implementation deliberately leaves the separate revolver/cylinder lifecycle unchanged.
    let intended: BTreeSet<_> = CALLS
        .iter()
        .filter(|call| call.item != 39)
        .map(|call| (call.item, call.sync))
        .collect();
    assert_eq!(covered, intended);
    assert_eq!(covered.len(), 16);
    assert_eq!(
        crossvec_codes.len(),
        2,
        "both stock client template selections"
    );
    println!("PB1_DETACHABLE_MAGAZINE_BINDINGS_VERIFIED=16");
}
