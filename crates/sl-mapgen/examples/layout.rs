//! Prints the facility layout for a seed.
//!
//! cargo run -p sl-mapgen --example layout -- <seed> [data/world/mapgen.json]

use sl_mapgen::{MapGenData, MapGenerator};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let seed: i32 = args
        .next()
        .ok_or("usage: layout <seed> [mapgen.json]")?
        .parse()?;
    let path = args
        .next()
        .unwrap_or_else(|| "data/world/mapgen.json".into());

    let data = MapGenData::load(&path)?;
    let facility = MapGenerator::new(&data)?.generate(seed);
    for room in &facility.rooms {
        let coords = room
            .coords
            .map_or(String::from("-"), |[x, y]| format!("{x},{y}"));
        println!(
            "zone {} {:<32} grid {:>6}  pos {:>8.2} {:>8.2} {:>8.2}  dup {}  net ids {}",
            room.zone,
            room.prefab,
            coords,
            room.position[0],
            room.position[1],
            room.position[2],
            room.duplicate_id,
            room.identities
                .iter()
                .map(|i| i.asset_id.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    for c in &facility.connectors {
        let unseeded = c
            .unseeded_candidates
            .as_ref()
            .map_or(String::new(), |t| format!("  (unseeded, one of {t:?})"));
        println!(
            "connector {:<36} pos {:>8.2} {:>8.2} {:>8.2}{}{unseeded}",
            c.prefab,
            c.position[0],
            c.position[1],
            c.position[2],
            c.nametag
                .as_ref()
                .map_or(String::new(), |n| format!("  nametag {n}"))
        );
    }
    for warning in &facility.warnings {
        eprintln!("warning: {warning}");
    }
    eprintln!(
        "{} rooms, {} connectors for seed {seed}",
        facility.rooms.len(),
        facility.connectors.len()
    );
    Ok(())
}
