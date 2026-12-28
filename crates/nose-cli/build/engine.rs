//! The identity of the engine: a digest of everything its results can depend on.

use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

/// The files and directories that decide what the engine reports, and the directory they are in.
///
/// A package outside of the workspace, as `cargo install` unpacks it, holds only its own sources.
/// Its lock file names the other crates.
pub(crate) fn inputs(package: &Path) -> (PathBuf, Vec<PathBuf>) {
    let root = package.join("../..");
    let crates = root.join("crates");
    if !root.join("Cargo.lock").is_file() || !crates.join("nose-il").is_dir() {
        let own = ["Cargo.toml", "Cargo.lock", "src"].map(PathBuf::from);
        return (package.to_owned(), present(package, own));
    }
    let mut inputs = ["Cargo.toml", "Cargo.lock", "vendor"]
        .map(PathBuf::from)
        .to_vec();
    let members = std::fs::read_dir(&crates).expect("list the crates");
    for member in members {
        let member = Path::new("crates").join(member.expect("list the crates").file_name());
        inputs.extend(["Cargo.toml", "build.rs", "src"].map(|name| member.join(name)));
    }
    let inputs = present(&root, inputs);
    (root, inputs)
}

fn present(root: &Path, inputs: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut inputs: Vec<_> = inputs
        .into_iter()
        .filter(|input| root.join(input).exists())
        .collect();
    inputs.sort();
    inputs
}

/// Digest the paths and contents of all files under `inputs`, which are relative to `root`.
pub(crate) fn digest(root: &Path, inputs: &[PathBuf]) -> io::Result<String> {
    let mut files = Vec::new();
    for input in inputs {
        collect(root, input, &mut files)?;
    }
    files.sort();
    let mut all = Sha256::new();
    for file in files {
        // Both parts have a fixed length, so that no two lists of files read alike.
        let name = file.to_string_lossy().replace('\\', "/");
        all.update(Sha256::digest(name.as_bytes()));
        all.update(Sha256::digest(std::fs::read(root.join(&file))?));
    }
    Ok(format!("{:x}", all.finalize()))
}

fn collect(root: &Path, path: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if !root.join(path).is_dir() {
        files.push(path.to_owned());
        return Ok(());
    }
    for entry in std::fs::read_dir(root.join(path))? {
        let name = entry?.file_name();
        // Editors and Finder leave hidden files behind.
        if !name.to_string_lossy().starts_with('.') {
            collect(root, &path.join(name), files)?;
        }
    }
    Ok(())
}
