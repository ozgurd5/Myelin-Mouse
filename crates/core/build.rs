//! Embeds every mouse description in `devices/`, and every drawing, into the build, so finding a mouse never names one
//! in code and a new mouse is a new file. Validation is done by the crate itself (`mouse::embedded`), tested by
//! `cargo test`.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let devices = manifest.join("..").join("..").join("devices");
    println!("cargo:rerun-if-changed={}", devices.display());

    let mut files: Vec<PathBuf> = fs::read_dir(&devices)
        .expect("the devices folder exists at the repository root")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    files.sort();

    let mut code = String::new();
    for (name, extension, doc) in [
        ("FILES", "toml", "Every mouse description in `devices/`: file name and contents."),
        ("DRAWINGS", "svg", "Every drawing in `devices/`: file name and contents."),
    ] {
        writeln!(code, "/// {doc}\npub static {name}: &[(&str, &str)] = &[").expect("writing to a String cannot fail");
        for path in files.iter().filter(|path| path.extension().is_some_and(|ext| ext == extension)) {
            println!("cargo:rerun-if-changed={}", path.display());
            let file = path.file_name().expect("a file has a name").to_string_lossy();
            let full = path.canonicalize().expect("a listed file can be resolved");
            writeln!(code, "    ({file:?}, include_str!({:?})),", full.display().to_string())
                .expect("writing to a String cannot fail");
        }
        code.push_str("];\n");
    }

    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("devices.rs");
    fs::write(out, code).expect("the build folder is writable");
}
