//! Facility generation that reproduces the client's layout bit-exactly from a seed.
//!
//! The server sends only the seed (`SeedSynchronizer.SeedMessage`); every client runs the same
//! generator locally. Input data comes from `tools/asset-extract` (`data/world/mapgen.json`).

pub mod atlas;
pub mod connectors;
pub mod curve;
pub mod data;
pub mod dotnet_random;
pub mod generator;
pub mod hazards;
mod math;
pub mod pickups;
pub mod structures;

pub use connectors::SpawnedConnector;
pub use data::{Holiday, MapGenData};
pub use dotnet_random::DotNetRandom;
pub use generator::{Facility, MapGenerator, SpawnedIdentity, SpawnedRoom};
pub use hazards::{SpawnedHazard, distribute_hazards};
pub use pickups::{
    LockerInstance, SpawnedPickup, distribute_items, fill_lockers, locker_instances,
};
pub use structures::{SpawnedStructure, UnityRandom, distribute_structures};
