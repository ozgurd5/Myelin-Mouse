//! What belongs to the program file itself: icon, version, manifest, the C runtime, libraries that are loaded late, and
//! the font beside it.

use std::path::{Path, PathBuf};
use std::{env, fs};

/// Loaded when they are first used. The start needs none of them, and most runs never do.
const LATE: [&str; 5] = ["comctl32.dll", "ole32.dll", "oleaut32.dll", "uiautomationcore.dll", "uxtheme.dll"];
const FONTS: [&str; 3] = ["JetBrainsMonoNL-Regular.ttf", "JetBrainsMonoNL-Bold.ttf", "LICENSE-JetBrainsMono.txt"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    resource();
    runtime();
    for library in LATE {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    // A build that uses one of them nowhere, such as that of the unit tests, is no mistake.
    println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
    fonts(&out);
}

fn resource() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=icon.ico");
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
    let numbers = version.split(['.', '-', '+']).take(3).collect::<Vec<_>>().join(",");
    let words = [format!("VERSION_NUMBERS={numbers},0"), format!("VERSION_TEXT=\"{version}\"")];
    embed_resource::compile("app.rc", &words).manifest_required().expect("the resource compiler of the Windows SDK");
}

/// Microsoft's C runtime (`vcruntime140.dll`) is not part of Windows. Without this the program would not start on a
/// computer where nobody has installed it: the library that has that runtime in itself takes its place. The rest of the
/// C library is Windows' own (`ucrt`).
fn runtime() {
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    for library in ["msvcrt", "vcruntime", "libucrt"] {
        println!("cargo:rustc-link-arg-bins=/NODEFAULTLIB:{library}.lib");
    }
    for library in ["libcmt", "libvcruntime", "ucrt"] {
        println!("cargo:rustc-link-arg-bins=/DEFAULTLIB:{library}.lib");
    }
}

/// The program reads its font from the folder `fonts` beside itself, wherever Windows does not have it.
fn fonts(out: &Path) {
    // target/<profile>/build/<package>/out
    let beside = out.ancestors().nth(3).expect("cargo's build folder").join("fonts");
    fs::create_dir_all(&beside).expect("the build folder is writable");
    for file in FONTS {
        let from = Path::new("fonts").join(file);
        println!("cargo:rerun-if-changed={}", from.display());
        fs::copy(from, beside.join(file)).expect("the fonts lie in crates/app/fonts");
    }
}
