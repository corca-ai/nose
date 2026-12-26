//! What separates the cached data of one build of nose from that of another.

use super::digest::ContentDigest;

/// Digest of the sources this program is built from, see `build/engine.rs`. All cache keys hold
/// it, so a build never reuses what another engine computed.
pub(super) const DIGEST: &str = env!("NOSE_ENGINE_DIGEST");

/// Identity of the state that this engine keeps for `workspace`.
pub(super) fn workspace(workspace: [u8; 32]) -> [u8; 32] {
    *ContentDigest::derive(
        b"nose.engine-workspace.v1",
        &[DIGEST.as_bytes(), &workspace],
    )
    .as_bytes()
}

#[cfg(test)]
#[path = "../../build/engine.rs"]
mod build;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn the_program_knows_the_sources_it_is_built_from() {
        let (root, inputs) = build::inputs(Path::new(env!("CARGO_MANIFEST_DIR")));
        for input in ["Cargo.lock", "vendor", "crates/nose-normalize/src"] {
            assert!(inputs.contains(&PathBuf::from(input)), "{input}");
        }
        assert_eq!(build::digest(&root, &inputs).unwrap(), DIGEST);
    }

    #[test]
    fn every_change_of_the_sources_changes_the_engine() {
        let root = std::env::temp_dir().join(format!("nose_engine_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        let digest = || build::digest(&root, &["src".into()]).unwrap();
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        write("src/deep/a.rs", "one");
        let first = digest();
        write("src/deep/a.rs", "two");
        let edited = digest();
        write("src/b.rs", "");
        let added = digest();
        std::fs::rename(root.join("src/b.rs"), root.join("src/c.rs")).unwrap();
        let renamed = digest();
        write("src/.hidden", "left by an editor");
        assert_eq!(renamed, digest());
        std::fs::remove_file(root.join("src/c.rs")).unwrap();
        assert_eq!(edited, digest());
        write("src/deep/a.rs", "one");
        assert_eq!(first, digest());
        let different = std::collections::BTreeSet::from([first, edited, added, renamed]);
        assert_eq!(different.len(), 4);
        let _ = std::fs::remove_dir_all(root);
    }
}
