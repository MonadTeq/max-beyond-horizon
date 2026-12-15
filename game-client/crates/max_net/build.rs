//! Build script for `max_net`.
//!
//! Compiles the vendored ENet 1.3.18 sources into a static library linked into
//! the crate. No system ENet, no apt package.

use std::path::PathBuf;

fn main() {
    compile_enet();
}

/// Compiles the vendored ENet 1.3.18 sources (static library `enet`).
fn compile_enet() {
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let enet_dir = manifest_dir.join("vendor/enet");
    let include_dir = enet_dir.join("include");
    assert!(
        include_dir.join("enet/enet.h").is_file(),
        "max_net: vendored ENet not found at {} (expected a copy of enet-1.3.18)",
        enet_dir.display()
    );

    // ENet 1.3.18 is a plain C library. The exact same sources are pinned by
    // the C++ port (`CMakeLists.txt` -> `include(enet)` from
    // `dependencies/enet-1.3.18.tar.gz`), so both ends speak the same 1.3.18
    // wire protocol checked in the TP 00 handshake (`ENET_VERSION=0x010312`).
    let mut build = cc::Build::new();
    build
        .include(&include_dir)
        .warnings(false)
        .file(enet_dir.join("callbacks.c"))
        .file(enet_dir.join("compress.c"))
        .file(enet_dir.join("host.c"))
        .file(enet_dir.join("list.c"))
        .file(enet_dir.join("packet.c"))
        .file(enet_dir.join("peer.c"))
        .file(enet_dir.join("protocol.c"));

    // The platform backend MUST be chosen by the *target* OS, not by the host:
    // `cfg!(target_os = ...)` inside a build script expands for the host that
    // compiles the script, which silently picks `unix.c` when cross-compiling
    // to Windows (unix.c is wrapped in `#ifndef _WIN32` and win32.c in
    // `#ifdef _WIN32`, so the wrong choice yields an empty object file and
    // linker errors: undefined reference to `enet_socket_create` etc.).
    // `CARGO_CFG_TARGET_OS` is set by Cargo for the crate's target.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").expect("CARGO_CFG_TARGET_OS");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");
    if target_os == "windows" {
        build.file(enet_dir.join("win32.c"));
        // ENet needs WinSock 2 and the multimedia timer.
        println!("cargo:rustc-link-lib=winmm");
        println!("cargo:rustc-link-lib=ws2_32");
    } else {
        build.file(enet_dir.join("unix.c"));
    }

    build.compile("enet");

    println!(
        "cargo:rerun-if-changed={}",
        enet_dir.join("include/enet/enet.h").display()
    );
    for file in [
        "callbacks.c",
        "compress.c",
        "host.c",
        "list.c",
        "packet.c",
        "peer.c",
        "protocol.c",
        "unix.c",
        "win32.c",
    ] {
        println!("cargo:rerun-if-changed={}", enet_dir.join(file).display());
    }
}
