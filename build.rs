use std::{env, path::Path, process::Command};

fn main() {
    let companion_dir = Path::new("crates/companion");
    println!("cargo:rerun-if-changed={}", companion_dir.join("src").display());
    println!("cargo:rerun-if-changed={}", companion_dir.join("Cargo.toml").display());
    println!("cargo:rerun-if-changed={}", companion_dir.join("Cargo.lock").display());

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR must be set"));
    let target_dir = out_dir.join("companion-target");

    let mut cmd = Command::new(env::var_os("CARGO").expect("CARGO must be set"));
    cmd.args(["build", "--release", "--manifest-path"])
        .arg(companion_dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target_dir)
        .env_remove("CARGO_BUILD_TARGET");

    if companion_dir.join("Cargo.lock").is_file() {
        cmd.arg("--locked");
    }

    let status = cmd.status().expect("failed to invoke cargo for companion");
    assert!(status.success(), "building booty-bang-buzz-companion failed");

    let bin_path = target_dir.join("release/booty-bang-buzz-companion");
    println!(
        "cargo:rustc-env=BOOTY_BANG_BUZZ_COMPANION={}",
        bin_path.display()
    );
}

use std::path::PathBuf;
