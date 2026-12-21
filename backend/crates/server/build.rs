//! Builds the stylesheet with the Tailwind CLI that package-lock.json names.

use std::process::Command;

#[cfg(windows)]
const NPM: &str = "npm.cmd";
#[cfg(not(windows))]
const NPM: &str = "npm";

#[cfg(windows)]
const TAILWIND: &str = "node_modules/.bin/tailwindcss.cmd";
#[cfg(not(windows))]
const TAILWIND: &str = "node_modules/.bin/tailwindcss";

/// Whether `node_modules` holds what package-lock.json names: npm writes
/// `node_modules/.package-lock.json` when it installs.
fn installed() -> bool {
    let modified = |path: &str| {
        std::fs::metadata(path)
            .and_then(|file| file.modified())
            .ok()
    };
    match (
        modified("node_modules/.package-lock.json"),
        modified("package-lock.json"),
    ) {
        (Some(installed), Some(lock)) => installed >= lock,
        _ => false,
    }
}

fn run(command: &mut Command, name: &str) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("Failed to run {name}: {error}"));
    assert!(status.success(), "{name} exited with: {status:?}");
}

fn main() {
    println!("cargo::rerun-if-changed=css");
    println!("cargo::rerun-if-changed=src");
    println!("cargo::rerun-if-changed=public");
    println!("cargo::rerun-if-changed=package-lock.json");

    // Exactly the packages the lockfile names, without running their install
    // scripts, and nothing at all when they are already there.
    if !installed() {
        run(Command::new(NPM).args(["ci", "--ignore-scripts"]), "npm ci");
    }

    // The installed CLI itself: a missing install fails the build instead of
    // being fetched from the registry.
    run(
        Command::new(TAILWIND)
            .args(["-i", "./css/app.css"])
            .args(["-o", "./public/css/app.css"])
            .args(["--minify"]),
        "tailwindcss",
    );
}
