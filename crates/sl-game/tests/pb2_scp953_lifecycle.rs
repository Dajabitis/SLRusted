//! PB2 SCP-953 lifecycle wire contracts that are statically confirmed and need no
//! extracted fixture. Source of truth: PB2 build 27538155, version `78f82a89`,
//! decompiled `Northwood.SCPSL`:
//! * `Scp953GrapplePhysicsSimulator.Fate` (`.../Scp953/Scp953GrapplePhysicsSimulator.cs:20-27`)
//! * `Scp953GrapplePhysicsSynchronizer.NewConnectionSpawnMessage.Serialize`
//!   (`.../Scp953/Scp953GrapplePhysicsSynchronizer.cs:214-222`)
//! * terminal pose/quaternion extension in this repository only; native has no
//!   terminal root fields.
//!
//! These are ordinary wire/table pins, not a dynamic capture. They do not admit a
//! fixture, do not claim native terminal ordering (native carries a `HashSet`), and
//! do not prove same-tick `Abandoned` visibility. Those remain capture HOLDs.

use mirror_proto::{NetworkReader, NetworkWriter};
use sl_game::geometry::{read_low_precision_quaternion, write_low_precision_quaternion};
use sl_game::scp953::fate;
use sl_game::waypoints::{RelativePosition, Waypoints};

const NATIVE_DRAGGED_ALIVE: u8 = 1;
const NATIVE_DRAGGED_DEAD: u8 = 2;
const NATIVE_DISGUISED: u8 = 3;
const NATIVE_ABANDONED: u8 = 4;

/// Native entry header: serial u16 + fate u8 + victim ragdoll serial u16.
const NATIVE_TERMINAL_HEADER_BYTES: usize = 5;
/// Rust-only extension: relative position (1 + 6) + low-precision quaternion (4).
const TERMINAL_EXTENSION_BYTES: usize = 11;

#[test]
fn pb2_fate_bytes_match_the_decompiled_enum() {
    // Native Fate is Unknown=0, DraggedAlive=1, DraggedDead=2, Disguised=3, Abandoned=4.
    assert_eq!(fate::DRAGGED_ALIVE, NATIVE_DRAGGED_ALIVE);
    assert_eq!(fate::DRAGGED_DEAD, NATIVE_DRAGGED_DEAD);
    assert_eq!(fate::DISGUISED, NATIVE_DISGUISED);
    assert_eq!(fate::ABANDONED, NATIVE_ABANDONED);
}

#[test]
fn pb2_terminal_extension_is_eleven_bytes_for_a_nonzero_waypoint() {
    let waypoints = Waypoints::from_net_ids(vec![(19, [0.0, 0.0, 0.0])]);
    let position = [16.0 / 256.0, -1.0 / 256.0, 2.0 / 256.0];
    let relative = waypoints.relative(position);
    // `from_net_ids` ignores the supplied network id for the waypoint id and
    // assigns consecutive ids from FIRST_ID = 32, so this is waypoint 32.
    assert_eq!(relative.waypoint, 32);

    let mut extension = NetworkWriter::new();
    relative.write(&mut extension);
    assert_eq!(
        extension.as_bytes().len(),
        7,
        "waypoint id + three i16 offsets"
    );
    write_low_precision_quaternion(&mut extension, [0.0, 0.0, 0.0, 1.0]);

    assert_eq!(extension.as_bytes().len(), TERMINAL_EXTENSION_BYTES);
}

#[test]
fn pb2_terminal_extension_drops_the_offset_triplet_at_waypoint_zero() {
    let waypoints = Waypoints::from_net_ids(vec![(0, [0.0, 0.0, 0.0])]);
    let relative = RelativePosition {
        waypoint: 0,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    };
    let mut extension = NetworkWriter::new();
    relative.write(&mut extension);
    assert_eq!(extension.as_bytes().len(), 1, "waypoint id only");

    write_low_precision_quaternion(&mut extension, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(extension.as_bytes().len(), 5, "waypoint id + quaternion");

    // The world-space position of waypoint 0 is recovered without an offset triplet.
    assert_eq!(
        waypoints
            .world(&relative)
            .iter()
            .map(|v| (v * 256.0).round() as i32)
            .collect::<Vec<_>>(),
        vec![0, 0, 0]
    );
}

#[test]
fn pb2_abandoned_snapshot_entry_is_native_header_plus_rust_extension() {
    // Native writes one terminal entry as: count prefix (elsewhere), then
    // serial u16 + fate u8 + victim ragdoll serial u16. The root pose is a Rust
    // extension and must not be mistaken for a native field.
    let relative = RelativePosition {
        // First id assigned by Waypoints::from_net_ids (FIRST_ID = 32).
        waypoint: 32,
        x: 16,
        y: -1,
        z: 2,
        out_of_range: false,
    };
    let serial = 42u16;
    let mut entry = NetworkWriter::new();
    entry
        .write_u16(serial)
        .write_u8(fate::ABANDONED)
        .write_u16(serial);
    relative.write(&mut entry);
    write_low_precision_quaternion(&mut entry, [0.0, 0.0, 0.0, 1.0]);

    assert_eq!(
        entry.as_bytes().len(),
        NATIVE_TERMINAL_HEADER_BYTES + TERMINAL_EXTENSION_BYTES
    );

    // Exact little-endian bytes pin the extension order. The final four bytes are
    // the low-precision quaternion: x=0, y=0, z=0, w=127 for identity.
    assert_eq!(
        entry.as_bytes(),
        &[
            serial.to_le_bytes()[0],
            serial.to_le_bytes()[1],
            NATIVE_ABANDONED,
            serial.to_le_bytes()[0],
            serial.to_le_bytes()[1],
            32, // waypoint id (FIRST_ID)
            0x10,
            0x00, // x = 16
            0xff,
            0xff, // y = -1
            0x02,
            0x00, // z = 2
            0x00,
            0x00,
            0x00,
            0x7f, // low-precision identity quaternion
        ]
    );

    let mut reader = NetworkReader::new(entry.as_bytes());
    assert_eq!(reader.read_u16().unwrap(), serial);
    assert_eq!(reader.read_u8().unwrap(), NATIVE_ABANDONED);
    assert_eq!(reader.read_u16().unwrap(), serial);
    assert_eq!(reader.read_u8().unwrap(), 32);
    assert_eq!(reader.read_i16().unwrap(), 16);
    assert_eq!(reader.read_i16().unwrap(), -1);
    assert_eq!(reader.read_i16().unwrap(), 2);
    assert_eq!(
        read_low_precision_quaternion(&mut reader).unwrap(),
        [0.0, 0.0, 0.0, 1.0]
    );
    assert_eq!(reader.remaining(), 0);
}
