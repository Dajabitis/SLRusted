//! The Remote Admin override password: `PBKDF2.Pbkdf2HashBytes` (`Rfc2898DeriveBytes`, which
//! uses HMAC-SHA1) and `Sha.Sha512Hmac`, as `PlayerAuthenticationManager.DerivePassword` and
//! `CmdHandlePasswordAuthentication` combine them.

use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Digest, Sha512};

/// `PlayerAuthenticationManager.DerivePassword`: 1600 iterations.
pub const PASSWORD_ITERATIONS: u32 = 1600;
/// `PlayerAuthenticationManager.DerivePassword`: 512 bytes of key.
pub const PASSWORD_KEY_LENGTH: usize = 512;

/// `Sha.Sha512` of a UTF-8 string.
pub fn sha512(data: &[u8]) -> [u8; 64] {
    Sha512::digest(data).into()
}

/// `Sha.Sha512Hmac(key, data)`.
pub fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; 64] {
    let mut mac = Hmac::<Sha512>::new_from_slice(key).expect("HMAC takes keys of any length");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

/// `new Rfc2898DeriveBytes(password, salt) { IterationCount = iterations }.GetBytes(len)`:
/// PBKDF2 with HMAC-SHA1 over the UTF-8 password.
pub fn pbkdf2_sha1(password: &str, salt: &[u8], iterations: u32, len: usize) -> Vec<u8> {
    let prf = Hmac::<Sha1>::new_from_slice(password.as_bytes()).expect("any key length");
    let mut out = Vec::with_capacity(len);
    let mut block = 1u32;
    while out.len() < len {
        let mut mac = prf.clone();
        mac.update(salt);
        mac.update(&block.to_be_bytes());
        let mut u: [u8; 20] = mac.finalize().into_bytes().into();
        let mut t = u;
        for _ in 1..iterations {
            let mut mac = prf.clone();
            mac.update(&u);
            u = mac.finalize().into_bytes().into();
            for (a, b) in t.iter_mut().zip(u) {
                *a ^= b;
            }
        }
        let take = (len - out.len()).min(t.len());
        out.extend_from_slice(&t[..take]);
        block += 1;
    }
    out
}

/// `DerivePassword(password, serverSalt, clientSalt)`: PBKDF2 of the password with
/// `SHA-512(serverSalt + "/" + clientSalt)` as the salt.
pub fn derive_password(password: &str, server_salt: &str, client_salt: &str) -> Vec<u8> {
    let salt = sha512(format!("{server_salt}/{client_salt}").as_bytes());
    pbkdf2_sha1(password, &salt, PASSWORD_ITERATIONS, PASSWORD_KEY_LENGTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn pbkdf2_rfc6070_vectors() {
        assert_eq!(
            hex(&pbkdf2_sha1("password", b"salt", 1, 20)),
            "0c60c80f961f0e71f3a9b524af6012062fe037a6"
        );
        assert_eq!(
            hex(&pbkdf2_sha1("password", b"salt", 4096, 20)),
            "4b007901b765489abead49d926f721d065a429c1"
        );
        assert_eq!(
            hex(&pbkdf2_sha1(
                "passwordPASSWORDpassword",
                b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
                4096,
                25
            )),
            "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038"
        );
    }

    #[test]
    fn hmac_sha512_rfc4231_vector() {
        // RFC 4231 test case 2.
        assert_eq!(
            hex(&hmac_sha512(b"Jefe", b"what do ya want for nothing?"))[..32],
            *"164b7a7bfcf819e2e395fbe73b56e0a3"
        );
    }

    #[test]
    fn derived_key_length() {
        assert_eq!(
            derive_password("Password1", "server", "client").len(),
            PASSWORD_KEY_LENGTH
        );
    }
}
