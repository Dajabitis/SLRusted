//! Hashes used by the preauthentication challenge (`Md.Md5`, `Sha.Sha1`).

use md5::{Digest, Md5};
use sha1::Sha1;

pub fn md5(data: &[u8]) -> [u8; 16] {
    Md5::digest(data).into()
}

pub fn sha1(data: &[u8]) -> [u8; 20] {
    Sha1::digest(data).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_digests() {
        assert_eq!(super::md5(b"abc")[..4], [0x90, 0x01, 0x50, 0x98]);
        assert_eq!(super::sha1(b"abc")[..4], [0xa9, 0x99, 0x3e, 0x36]);
    }
}
