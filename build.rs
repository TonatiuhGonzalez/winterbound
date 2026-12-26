//! Incrusta las imágenes que haya en `assets/sprites`.

use std::{env, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/sprites");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    let entries: String = files
        .iter()
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy();
            format!("    ({name:?}, include_bytes!({:?})),\n", path.display())
        })
        .collect();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("sprites.rs");
    fs::write(out, format!("&[\n{entries}]\n")).unwrap();
}
