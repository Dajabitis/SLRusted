//! Static identity check only. No server execution or implicit trust in files
//! found in a shared target. Dependency closure needs its own build receipt.
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct Receipt {
    git: String,
    tree: String,
    native_src: PathBuf,
    exe: PathBuf,
    embedded_version: String,
    sha256: String,
}

fn pinned(bytes: &[u8], expected: &str) -> bool {
    format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected)
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .arg("--no-optional-locks")
        .args(args)
        .output()
        .expect("Git is required for strict release checks");
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8(output.stdout)
        .expect("Git output")
        .trim()
        .to_owned()
}

fn absolute(path: &Path) -> PathBuf {
    assert!(
        path.is_absolute(),
        "expected an absolute path: {}",
        path.display()
    );
    path.canonicalize()
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn check_image(
    image: &[u8],
    head: &str,
    tree: &str,
    receipt: &Receipt,
) -> Result<(), &'static str> {
    if receipt.git != head || receipt.tree != tree {
        return Err("wrong Git revision or tree");
    }
    let marker = format!("{} ({head})", env!("CARGO_PKG_VERSION"));
    if receipt.embedded_version != marker
        || !image.windows(marker.len()).any(|s| s == marker.as_bytes())
    {
        return Err("wrong embedded release version");
    }
    if !pinned(image, &receipt.sha256) {
        return Err("release SHA-256 mismatch");
    }
    Ok(())
}

pub fn verify(root: &Path) {
    // A libtest binary from another worktree still contains *its*
    // CARGO_MANIFEST_DIR even if Cargo launches it in this checkout.
    let actual = std::env::current_dir().expect("working directory");
    assert_eq!(
        absolute(&actual),
        absolute(&root.join("crates/sl-proto")),
        "stale test worktree"
    );
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let target = absolute(&target);
    assert!(
        absolute(&std::env::current_exe().expect("test binary")).starts_with(&target),
        "test binary not in the selected Cargo target"
    );
    let exe = absolute(
        &target
            .join("release")
            .join(format!("slrusted{}", std::env::consts::EXE_SUFFIX)),
    );
    assert!(
        exe.starts_with(&target),
        "release path leaves selected Cargo target"
    );
    let receipt_path = PathBuf::from(
        std::env::var_os("SLRUSTED_RELEASE_RECEIPT")
            .expect("set SLRUSTED_RELEASE_RECEIPT to the verified native release JSON"),
    );
    let expected = std::env::var("SLRUSTED_RELEASE_RECEIPT_SHA256")
        .expect("pin SLRUSTED_RELEASE_RECEIPT_SHA256 from the independent release manifest");
    let bytes = std::fs::read(absolute(&receipt_path)).expect("read release receipt");
    assert!(
        pinned(&bytes, &expected),
        "release receipt SHA-256 mismatch"
    );
    let receipt: Receipt = serde_json::from_slice(&bytes).expect("invalid release receipt");
    assert_eq!(
        absolute(&receipt.native_src),
        absolute(&root.join("crates/slrusted/src/main.rs")),
        "wrong native worktree"
    );
    assert_eq!(absolute(&receipt.exe), exe, "wrong release binary");
    assert!(
        git(root, &["status", "--porcelain", "--untracked-files=normal"]).is_empty(),
        "dirty release worktree"
    );
    let head = git(root, &["rev-parse", "--verify", "HEAD"]);
    let tree = git(root, &["rev-parse", "--verify", "HEAD^{tree}"]);
    let image = std::fs::read(&exe).expect("read native release");
    check_image(&image, &head, &tree, &receipt).expect("unverified release");
    assert_eq!(
        git(root, &["rev-parse", "--verify", "HEAD"]),
        head,
        "HEAD changed during verification"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_head_tree_bytes_and_stamp() {
        let marker = format!("{} (rev-A)", env!("CARGO_PKG_VERSION"));
        let image = format!("prefix{marker}suffix");
        let mut receipt = Receipt {
            git: "rev-A".into(),
            tree: "tree-A".into(),
            native_src: PathBuf::new(),
            exe: PathBuf::new(),
            embedded_version: marker,
            sha256: format!("{:x}", Sha256::digest(image.as_bytes())),
        };
        let verify = |r: &Receipt| check_image(image.as_bytes(), "rev-A", "tree-A", r);
        assert_eq!(verify(&receipt), Ok(()));
        assert_eq!(
            check_image(image.as_bytes(), "rev-B", "tree-A", &receipt),
            Err("wrong Git revision or tree")
        );
        assert_eq!(
            check_image(image.as_bytes(), "rev-A", "tree-B", &receipt),
            Err("wrong Git revision or tree")
        );
        assert_eq!(
            check_image(b"wrong marker", "rev-A", "tree-A", &receipt),
            Err("wrong embedded release version")
        );
        receipt.sha256 = "0".repeat(64);
        assert_eq!(verify(&receipt), Err("release SHA-256 mismatch"));
    }

    #[test]
    fn rejects_unpinned_receipt() {
        const ABC: &str = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        assert!(pinned(b"abc", ABC));
        assert!(!pinned(b"abc ", ABC));
        assert!(!pinned(b"abc", ""));
    }
}
