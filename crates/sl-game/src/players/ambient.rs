//! The host player's stock facility ambience. Only cue indices go on the wire.

use rand::{Rng, SeedableRng, rngs::StdRng};
use sl_proto::ObjectTemplate;

const COMPONENT: &str = "AmbientSoundPlayer";
pub(super) const PLAY_SOUND: &str = "System.Void AmbientSoundPlayer::RpcPlaySound(System.Int32)";
const FIRST_DELAY: f64 = 10.0;

pub(crate) struct AmbientSound {
    pub(super) component: u8,
    next_at: Option<f64>,
    min_delay: u32,
    max_delay: u32,
    cues: Vec<(i32, bool)>,
    // Ambient choices must not change map creation, gameplay, or role draws.
    rng: StdRng,
}

impl AmbientSound {
    pub(crate) fn from_template(template: &ObjectTemplate) -> Option<Self> {
        let component = template.behaviour_index(COMPONENT)?;
        let behaviour = &template.behaviours[component];
        if !behaviour.enabled {
            return None;
        }
        let settings = &behaviour.settings;
        let min_delay = u32::try_from(settings.get("minTime")?.as_u64()?).ok()?;
        let max_delay = u32::try_from(settings.get("maxTime")?.as_u64()?).ok()?;
        if min_delay == 0 || max_delay <= min_delay {
            return None;
        }
        let mut cues = Vec::new();
        for (index, cue) in settings.get("ambient_cues")?.as_array()?.iter().enumerate() {
            if !cue.get("played")?.as_bool()? {
                cues.push((
                    i32::try_from(index).ok()?,
                    cue.get("repeatable")?.as_bool()?,
                ));
            }
        }
        if cues.is_empty() {
            return None;
        }
        Some(Self {
            component: component.try_into().ok()?,
            next_at: None,
            min_delay,
            max_delay,
            cues,
            rng: StdRng::from_entropy(),
        })
    }

    pub(super) fn tick(&mut self, simulation_now: f64) -> Option<i32> {
        let due = *self.next_at.get_or_insert(simulation_now + FIRST_DELAY);
        if simulation_now < due || self.cues.is_empty() {
            return None;
        }
        let chosen = self.rng.gen_range(0..self.cues.len());
        let (cue, repeatable) = self.cues[chosen];
        if !repeatable {
            self.cues.remove(chosen);
        }
        // Unity's integer Range excludes the upper bound. Invoke schedules
        // from the actual callback, so a late frame never catches up in a burst.
        let delay = self.rng.gen_range(self.min_delay..self.max_delay);
        self.next_at = Some(simulation_now + f64::from(delay));
        Some(cue)
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, sync::Arc};

    use mirror_proto::{Message, RemoteCall, function_hash, unbatch};
    use rand::{SeedableRng, rngs::StdRng};
    use serde_json::json;
    use sl_net::{ConnectionId, MirrorServer, ServerConfig, world::World};
    use sl_proto::{Schema, Templates};

    use crate::{
        player::{PlayerConfig, PlayerFactory},
        players::Players,
    };

    use super::{COMPONENT, PLAY_SOUND};

    fn ambient_packets(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, RemoteCall)> {
        server.flush(now);
        let mut packets = Vec::new();
        while let Some(tx) = server.poll_transmit() {
            for message in unbatch(&tx.data).unwrap().1 {
                if let Ok(Some(Message::Rpc(call))) = Message::decode(message)
                    && call.function_hash == function_hash(PLAY_SOUND)
                {
                    packets.push((tx.conn, call));
                }
            }
        }
        packets
    }

    #[test]
    fn pb1_stock_ambient_cues_use_level_time_and_play_nonrepeatable_once() {
        let data = std::env::var_os("SLRUSTED_TEST_DATA").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
            std::path::PathBuf::from,
        );
        let schema = Arc::new(Schema::load(&data.join("schema/schema.json")).expect("PB1 schema"));
        let mut templates =
            Templates::load(&schema, &data.join("world/identities.json")).expect("PB1 identities");
        let player = templates
            .prefabs
            .values_mut()
            .find(|template| template.object == "Player")
            .unwrap();
        let component = player
            .behaviour_index(COMPONENT)
            .expect("PB1 ambient component");
        // Timing and flags of the current installed PB1 Player prefab; no client assets.
        let settings = &mut player.behaviours[component].settings;
        settings.insert("minTime".to_owned(), json!(50));
        settings.insert("maxTime".to_owned(), json!(80));
        settings.insert(
            "ambient_cues".to_owned(),
            json!(
                (0..32)
                    .map(|index| json!({"repeatable": !(5..=7).contains(&index), "played": false}))
                    .collect::<Vec<_>>()
            ),
        );
        let new_players = || {
            Players::new(
                PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
                "pb1-ambient-test".to_owned(),
            )
        };
        let mut players = new_players();
        let mut world = World::new();
        let mut server = MirrorServer::new(ServerConfig::default());
        let host = players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        players.ambient_sound.as_mut().unwrap().rng = StdRng::seed_from_u64(20261216);
        server.on_connected(1, 0.0);
        players
            .on_add_player(&mut world, &mut server, 1, 0.0)
            .unwrap()
            .unwrap();
        server.on_connected(2, 0.0); // connected, but has no ready observer identity
        assert!(server.is_ready(1));
        assert!(!server.is_ready(2));
        players.update(&mut world, 0.0).unwrap();
        players.update_ambient(&world, &mut server, 0.0, 0.0);
        players.update_ambient(&world, &mut server, 25.0, 9.99);
        assert!(ambient_packets(&mut server, 25.0).is_empty());
        players.update_ambient(&world, &mut server, 25.1, 10.0);
        let packets = ambient_packets(&mut server, 25.1);
        assert_eq!(
            packets.len(),
            1,
            "only the ready host observer is sent a cue"
        );
        let (receiver, call) = &packets[0];
        assert_eq!(*receiver, 1);
        assert_eq!(call.net_id, host.net_id);
        assert_eq!(usize::from(call.component_index), component);
        assert_eq!(call.function_hash, 44516);
        let first = i32::from_le_bytes(call.payload.as_slice().try_into().unwrap());

        let mut count = [0; 32];
        count[usize::try_from(first).unwrap()] += 1;
        let mut previous = 10.0;
        let ambient = players.ambient_sound.as_mut().unwrap();
        for _ in 0..512 {
            let at = ambient.next_at.unwrap();
            assert!((50.0..80.0).contains(&(at - previous)));
            assert_eq!(ambient.tick(at - 0.01), None);
            let cue = usize::try_from(ambient.tick(at).unwrap()).unwrap();
            count[cue] += 1;
            previous = at;
        }
        assert_eq!(count[5..=7], [1, 1, 1]);
        assert!(count[0] > 1);

        // A new facility creates a new host player and resets per-prefab one-shots.
        let mut reloaded = new_players();
        let mut new_world = World::new();
        let mut new_server = MirrorServer::new(ServerConfig::default());
        reloaded
            .spawn_host(&mut new_world, &mut new_server, 30_000.0)
            .unwrap();
        let ambient = reloaded.ambient_sound.as_mut().unwrap();
        assert_eq!(ambient.cues.len(), 32);
        assert_eq!(ambient.tick(25.0), None);
        assert_eq!(ambient.tick(34.99), None);
        assert!(ambient.tick(35.0).is_some());
    }
}
