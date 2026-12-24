//! Data-independent PB2 historical contract checks.
//!
//! These pin values that are fully determined by the PB2 decompilation and do not
//! need a fixture root.  A static match is not an execution result: the rows stay
//! `HOLD` / `NOT RUN` until a PB2 run produces evidence.

use mirror_proto::{function_hash, stable_hash};
use sl_game::scp2536::{GiftKind, SpecialGift, gift_table, urgency};

/// Row 25. PB2 `AmbientSoundPlayer.RpcPlaySound(int)`:
/// `Northwood.SCPSL\AmbientSoundPlayer.cs:71-75` calls
/// `RpcPlaySound` with the signed method hash `-1494438428`; the RPC/message id
/// used on the wire is the low 16 bits, `44516`, exactly as for PB1.  Only the
/// payload type is pinned here; authored cue inventory, timing and delivery stay
/// HOLD.
#[test]
fn pb2_ambient_play_sound_rpc_hash_is_44516() {
    const SIGNATURE: &str = "System.Void AmbientSoundPlayer::RpcPlaySound(System.Int32)";
    assert_eq!(stable_hash(SIGNATURE), -1_494_438_428);
    assert_eq!(function_hash(SIGNATURE), 44_516);
}

/// Row 9 (registration level). PB2 `TemporaryFocus` is registered in the
/// ordinary SCP-2536 gift table with `UrgencyLevel.Three`, as an
/// anomalous/SCP-only class, and is not ignored by randomness.  SCP-939 is the
/// grant condition, not the meaning of the `anomalous` class flag.  The
/// command-level named grant is intentionally not added: PB1's existing command
/// test keeps its "Named gift grants are not supported." expectation.  The 40 s
/// `FocusedVision` grant and the SCP-939-only eligibility are exercised through
/// the existing ordinary gift path; seasonal selection/registration remains
/// HOLD.
#[test]
fn pb2_temporary_focus_registered_as_anomalous_urgency_three_gift() {
    let matching: Vec<_> = gift_table()
        .into_iter()
        .filter(|gift| gift.kind == GiftKind::Special(SpecialGift::TemporaryFocus))
        .collect();
    assert_eq!(matching.len(), 1, "exactly one TemporaryFocus definition");
    let focus = matching[0];
    assert_eq!(focus.urgency, urgency::THREE);
    assert!(
        focus.anomalous,
        "anomalous/SCP-only class; SCP-939 is the grant condition"
    );
    assert!(!focus.ignored_by_randomness);
    assert_eq!(focus.time_limited, None);
}
