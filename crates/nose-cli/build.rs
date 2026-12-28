//! Give the program the identity of the engine it is built from, for the keys of its cache.

#[path = "build/engine.rs"]
mod engine;

use std::path::Path;

fn main() {
    let package = std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo names the package");
    let (root, inputs) = engine::inputs(Path::new(&package));
    for input in &inputs {
        println!("cargo::rerun-if-changed={}", root.join(input).display());
    }
    let digest = engine::digest(&root, &inputs).expect("read the sources of the engine");
    println!("cargo::rustc-env=NOSE_ENGINE_DIGEST={digest}");
}
