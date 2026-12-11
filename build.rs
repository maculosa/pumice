//! Links Pumice's Rust code against libghostty-vt, the Ghostty terminal core.
//!
//! The library is built by `scripts/build-ghostty-vt.sh`, which pins the
//! version and verifies the release tarball's SHA-256 sum. This script runs it
//! when the static library is missing, so a plain `cargo build` works on a
//! fresh checkout (a Zig 0.17.x toolchain is required). Set
//! `PUMICE_GHOSTTY_VT_DIR` to link a libghostty-vt installed elsewhere
//! (`<dir>/lib` and `<dir>/include`).

use std::{env, path::PathBuf, process::Command};

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let prefix = match env::var_os("PUMICE_GHOSTTY_VT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
            let prefix = root.join("vendor/ghostty-vt/out");
            let lib = prefix.join("lib/libghostty-vt.a");
            if !lib.exists() {
                let script = root.join("scripts/build-ghostty-vt.sh");
                println!("cargo:warning=building libghostty-vt (first build only)");
                let status = Command::new("bash")
                    .arg(&script)
                    .status()
                    .expect("run scripts/build-ghostty-vt.sh");
                if !status.success() {
                    panic!(
                        "scripts/build-ghostty-vt.sh failed; libghostty-vt is required to build \
                         Pumice (set PUMICE_GHOSTTY_VT_DIR to use an existing install)"
                    );
                }
            }
            println!("cargo:rerun-if-changed=scripts/build-ghostty-vt.sh");
            prefix
        }
    };

    let lib = prefix.join("lib");
    println!("cargo:rustc-link-search=native={}", lib.display());

    let static_lib = lib.join("libghostty-vt.a");
    if static_lib.exists() {
        // `link-lib` rather than `link-arg`: the flag must reach tools that
        // link the app's library too (`nsh check`'s describe binary), and
        // only `link-lib` is carried across dependencies. The build script
        // leaves no dylib beside the archive, so this links the static one.
        println!("cargo:rustc-link-lib=static=ghostty-vt");
    } else {
        // A system install: link the dylib and let the loader find it.
        println!("cargo:rustc-link-lib=dylib=ghostty-vt");
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib.display());
    }

    // Bindgen-free FFI: the bindings in src/ghostty/ffi.rs mirror the C
    // headers; the include path is exported for anything that wants them.
    let include = prefix.join("include");
    let _ = out;
    println!("cargo:include={}", include.display());
    println!("cargo:rerun-if-env-changed=PUMICE_GHOSTTY_VT_DIR");
}
