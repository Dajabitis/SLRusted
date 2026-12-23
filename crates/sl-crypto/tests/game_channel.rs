//! ECDH and AES-GCM against the game's own `Cryptography.ECDH` / `Cryptography.AES`, run through
//! `tools/litenet-harness`. Skipped when the harness is not built.

use std::path::PathBuf;
use std::process::Command;

use sl_crypto::{EcdhKeys, aes};

fn harness() -> Option<PathBuf> {
    let dll = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/litenet-harness/bin/Release/net10.0/litenet-harness.dll");
    dll.exists().then_some(dll)
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

#[test]
fn key_exchange_and_encryption_match_the_game() {
    let Some(dll) = harness() else {
        eprintln!("skipped: litenet-harness not built");
        return;
    };
    let ours = EcdhKeys::generate();
    let dir = std::env::temp_dir().join(format!("slrusted-channel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pem = dir.join("ours.pem");
    let out = dir.join("vectors.json");
    std::fs::write(&pem, ours.public_key_pem()).unwrap();
    let status = Command::new("dotnet")
        .arg(&dll)
        .args([
            "channel-vectors",
            pem.to_str().unwrap(),
            "64",
            out.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let vectors: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();

    // The shared x coordinate has its top bit set in about half the exchanges, where BouncyCastle's
    // ToByteArray prepends a sign byte; 64 exchanges cover that case with near certainty.
    let mut last_key = [0u8; 32];
    for (i, e) in vectors["exchanges"].as_array().unwrap().iter().enumerate() {
        let key = ours
            .derive_key(e["game_public_key_pem"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            to_hex(&key),
            e["derived_key_hex"].as_str().unwrap(),
            "exchange {i}: derived key"
        );
        let plaintext = aes::decrypt(&hex(e["ciphertext_hex"].as_str().unwrap()), &key)
            .expect("decrypts the game's ciphertext");
        assert_eq!(
            plaintext,
            hex(e["plaintext_hex"].as_str().unwrap()),
            "exchange {i}"
        );
        last_key = key;
    }
    assert_eq!(vectors["exchanges"].as_array().unwrap().len(), 64);

    // And the other way: the game decrypts ours.
    let sealed = aes::encrypt(b"message from SLRusted", &last_key);
    let decrypted = Command::new("dotnet")
        .arg(&dll)
        .args(["aes-decrypt", &to_hex(&last_key), &to_hex(&sealed)])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&decrypted.stdout).trim(),
        to_hex(b"message from SLRusted")
    );
    let _ = std::fs::remove_dir_all(dir);
}
