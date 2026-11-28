//! `DecalCleanupMessage` for the `cleanup blood` and `cleanup bulletholes` commands.

use mirror_proto::{NetworkWriter, message_id, pack};

/// `Decals.DecalPoolType`, mirrored in the message's first byte.
pub mod pool {
    pub const BULLET: u8 = 1;
    pub const BLOOD: u8 = 2;
    pub const BUCKSHOT: u8 = 3;
    pub const GLASS_CRACK: u8 = 4;
}

/// `CommandSystem.Commands.RemoteAdmin.Cleanup.DecalCleanupMessage(DecalPoolType, Amount)`.
pub fn cleanup_packet(pool: u8, amount: i32) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer.write_u8(pool).write_i32(amount);
    pack(
        message_id("CommandSystem.Commands.RemoteAdmin.Cleanup.DecalCleanupMessage"),
        writer.as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_message_carries_the_pool_and_amount() {
        let packet = cleanup_packet(pool::BLOOD, 7);
        assert_eq!(
            &packet[..2],
            &message_id("CommandSystem.Commands.RemoteAdmin.Cleanup.DecalCleanupMessage")
                .to_le_bytes()
        );
        assert_eq!(packet[2], pool::BLOOD);
        assert_eq!(&packet[3..], &7i32.to_le_bytes());
    }
}
