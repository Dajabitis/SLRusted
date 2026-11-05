//! Hashes Mirror uses to identify messages and remote calls on the wire.

/// `Mirror.Extensions.GetStableHashCode`: a 31-multiplier hash over UTF-16 code units.
pub fn stable_hash(text: &str) -> i32 {
    text.encode_utf16().fold(23i32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(unit as i32)
    })
}

/// Message id: the stable hash of the message type's `System.Type.FullName`
/// (nested types are joined with `+`), truncated to 16 bits.
pub fn message_id(type_full_name: &str) -> u16 {
    stable_hash(type_full_name) as u16
}

/// Command/RPC id: the stable hash of the Weaver's method signature, e.g.
/// `System.Void Scp914.Scp914Controller::RpcPlaySound(System.Byte)`.
pub fn function_hash(signature: &str) -> u16 {
    (stable_hash(signature) & 0xFFFF) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        assert_eq!(stable_hash(""), 23);
        // Values taken from the schema extracted from the 14.2.9 build.
        assert_eq!(
            message_id("MapGeneration.SeedSynchronizer+SeedMessage"),
            64655
        );
        assert_eq!(
            function_hash("System.Void Scp914.Scp914Controller::RpcPlaySound(System.Byte)"),
            6350
        );
    }
}
