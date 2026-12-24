//! `Inventory.CmdConfirmAcquisition(ushort[])`: the client confirms it created the item
//! instances, and the server runs each item's `ServerConfirmAcqusition` once — the radio sends
//! its status, the SCP-330 bag refreshes (or removes itself when empty), and a firearm resends
//! its attachment code. Repeats and foreign serials do nothing; a malformed payload disconnects.
//! Needs the extracted data (skipped otherwise).

// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::firearms::Effect;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::item_states::RADIO_STATUS;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::scp330::{Candy, SYNC};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

const OWNER: ConnectionId = 1;
const OTHER: ConnectionId = 2;

struct Fixture {
    inv: Inventories,
    players: Players,
    server: MirrorServer,
    world: World,
}

impl Fixture {
    fn new() -> Option<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let schema_path = root.join("schema/schema.json");
        let identities_path = root.join("world/identities.json");
        let items_path = root.join("world/items.json");
        if !schema_path.exists() || !identities_path.exists() || !items_path.exists() {
            eprintln!("skipped: extracted data missing");
            return None;
        }
        let schema = Arc::new(sl_proto::Schema::load(&schema_path).unwrap());
        let templates = sl_proto::Templates::load(&schema, &identities_path).unwrap();
        let data = ItemData::parse(&std::fs::read_to_string(&items_path).unwrap()).unwrap();
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let mut players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
            "salt".into(),
        );
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let mut inv = Inventories::new(data);
        for conn in [OWNER, OTHER] {
            server.on_connected(conn, 0.0);
            players
                .on_add_player(&mut world, &mut server, conn, 0.0)
                .unwrap()
                .unwrap();
            inv.grant_loadout(
                conn,
                sl_game::roles::role::CLASS_D,
                &players,
                &mut world,
                &mut server,
                0.0,
            );
        }
        Some(Self {
            inv,
            players,
            server,
            world,
        })
    }

    /// The confirmation payload: an array of serials.
    fn payload(serials: &[u16]) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_array_len(Some(serials.len()));
        for &s in serials {
            w.write_u16(s);
        }
        w.into_bytes()
    }

    fn confirm(&mut self, conn: ConnectionId, serials: &[u16]) -> bool {
        self.inv.confirm_acquisition(
            conn,
            &Self::payload(serials),
            &self.players,
            &mut self.world,
            &mut self.server,
            1.0,
        )
    }

    /// Packed messages sent to `conn` since the last drain: (message id, payload).
    fn drain(&mut self, conn: ConnectionId) -> Vec<(u16, Vec<u8>)> {
        self.server.flush(1.0);
        let mut out = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            if t.conn != conn {
                continue;
            }
            for m in unbatch(&t.data).unwrap().1 {
                let (id, payload) = unpack(m).unwrap();
                out.push((id, payload.to_vec()));
            }
        }
        out
    }

    fn bag_syncs(&mut self, conn: ConnectionId) -> Vec<Vec<u8>> {
        self.drain(conn)
            .into_iter()
            .filter(|(id, _)| *id == message_id(SYNC))
            .map(|(_, p)| p)
            .collect()
    }
}

/// A radio's confirmation sends its `RadioStatusMessage` (range, battery, owner net id) exactly
/// once; a second confirmation is silent (`AcquisitionAlreadyReceived`).
#[test]
fn radio_confirmation_sends_the_status_once() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let radio = f
        .inv
        .give(
            OWNER,
            item::RADIO,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .unwrap();
    f.drain(OWNER);
    f.inv.take_item_messages();
    assert!(f.confirm(OWNER, &[radio]));
    let messages = f.inv.take_item_messages();
    let status: Vec<_> = messages
        .iter()
        .filter(|m| unpack(m).unwrap().0 == message_id(RADIO_STATUS))
        .collect();
    assert_eq!(status.len(), 1, "one RadioStatusMessage");
    let mut r = NetworkReader::new(unpack(status[0]).unwrap().1);
    assert_eq!(r.read_i8().unwrap(), 1); // enabled, medium range
    assert_eq!(r.read_u8().unwrap(), 100); // full battery
    assert_eq!(r.read_u32().unwrap(), f.players.get(OWNER).unwrap().net_id);
    // Repeat: nothing.
    assert!(f.confirm(OWNER, &[radio]));
    assert!(f.inv.take_item_messages().is_empty(), "repeat is silent");
}

/// A firearm's confirmation resends its attachment code (`AttachmentCodeSync.ServerSetCode`).
#[test]
fn firearm_confirmation_resends_the_attachment_code() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let gun = f
        .inv
        .give(
            OWNER,
            item::GUN_COM15,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .unwrap();
    // The code the firearm got on add (its attachment code message is in the outbox).
    let code = f
        .inv
        .take_outbox()
        .into_iter()
        .find_map(|o| match o.effect {
            Effect::AttachmentCode(code) if o.serial == gun => Some(code),
            _ => None,
        })
        .expect("firearm attachment code on add");
    assert!(f.confirm(OWNER, &[gun]));
    let outbox = f.inv.take_outbox();
    assert!(
        outbox.iter().any(|o| o.owner == OWNER
            && o.serial == gun
            && matches!(o.effect, Effect::AttachmentCode(c) if c == code)),
        "attachment code resent: {outbox:?}"
    );
    // Repeat: nothing.
    assert!(f.confirm(OWNER, &[gun]));
    assert!(f.inv.take_outbox().is_empty(), "repeat is silent");
}

/// An SCP-330 bag's confirmation refreshes its contents to the owner; an empty bag removes
/// itself (`ServerRefreshBag` → `ServerRemoveSelf`).
#[test]
fn scp330_bag_confirmation_refreshes_or_removes_the_bag() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let bag = f
        .inv
        .grant_candy(OWNER, Candy::Red, &f.players, &f.world, &mut f.server, 0.0)
        .expect("a bag with one candy");
    f.drain(OWNER);
    assert!(f.confirm(OWNER, &[bag]));
    let syncs = f.bag_syncs(OWNER);
    assert_eq!(syncs.len(), 1, "one SyncScp330Message");
    let mut r = NetworkReader::new(&syncs[0]);
    assert_eq!(r.read_u16().unwrap(), bag);
    assert_eq!(r.read_u8().unwrap(), 1);
    assert_eq!(r.read_u8().unwrap(), Candy::Red as u8);
    // Repeat: nothing.
    assert!(f.confirm(OWNER, &[bag]));
    assert!(f.bag_syncs(OWNER).is_empty(), "repeat is silent");
}

/// A serial the sender does not own is skipped (no state change, no message), and a confirmation
/// mixing owned and foreign serials only acts on the owned ones.
#[test]
fn foreign_serials_are_skipped() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let mine = f
        .inv
        .give(
            OWNER,
            item::RADIO,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .unwrap();
    let theirs = f
        .inv
        .give(
            OTHER,
            item::RADIO,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .unwrap();
    f.drain(OWNER);
    f.drain(OTHER);
    f.inv.take_item_messages();
    // OWNER confirms THEIR radio: nothing happens.
    assert!(f.confirm(OWNER, &[theirs]));
    assert!(f.inv.take_item_messages().is_empty());
    // The other player's radio is still unconfirmed: their own confirmation works.
    assert!(f.confirm(OTHER, &[theirs]));
    assert!(
        f.inv
            .take_item_messages()
            .iter()
            .any(|m| unpack(m).unwrap().0 == message_id(RADIO_STATUS)),
        "the owner's own confirmation works"
    );
    // Mixed: only the owned radio is confirmed.
    f.inv.take_item_messages();
    assert!(f.confirm(OWNER, &[theirs, mine]));
    let status: Vec<_> = f
        .inv
        .take_item_messages()
        .into_iter()
        .filter(|m| unpack(m).unwrap().0 == message_id(RADIO_STATUS))
        .collect();
    assert_eq!(status.len(), 1, "only the owned radio confirmed");
}

/// A malformed payload (truncated array, trailing bytes, null array, oversized count) returns
/// false so the router disconnects the sender.
#[test]
fn malformed_payloads_disconnect() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let radio = f
        .inv
        .give(
            OWNER,
            item::RADIO,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .unwrap();
    let bad: Vec<Vec<u8>> = vec![
        vec![],                                    // no array header
        vec![0x01, 0x00, 0x00, 0x00],              // count 1, no element
        vec![0x01, 0x00, 0x00, 0x00, radio as u8], // truncated element
        {
            // trailing byte after a valid array
            let mut p = Fixture::payload(&[radio]);
            p.push(0);
            p
        },
        vec![0xFF, 0xFF, 0xFF, 0xFF], // null array
        {
            // count larger than an inventory can hold
            let mut w = NetworkWriter::new();
            w.write_array_len(Some(9));
            for _ in 0..9 {
                w.write_u16(radio);
            }
            w.into_bytes()
        },
    ];
    for payload in bad {
        assert!(
            !f.inv.confirm_acquisition(
                OWNER,
                &payload,
                &f.players,
                &mut f.world,
                &mut f.server,
                1.0,
            ),
            "malformed payload accepted: {payload:?}"
        );
    }
    // The radio was never confirmed by the bad payloads: a valid one still works.
    f.inv.take_item_messages();
    assert!(f.confirm(OWNER, &[radio]));
    assert!(
        f.inv
            .take_item_messages()
            .iter()
            .any(|m| unpack(m).unwrap().0 == message_id(RADIO_STATUS)),
        "valid confirmation after malformed ones"
    );
}

/// An empty array is a valid no-op.
#[test]
fn empty_array_is_a_noop() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    f.inv.take_item_messages();
    f.inv.take_outbox();
    assert!(f.confirm(OWNER, &[]));
    assert!(f.inv.take_item_messages().is_empty());
    assert!(f.inv.take_outbox().is_empty());
}
