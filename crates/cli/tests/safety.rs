//! End-to-end: `vx scan` rates artifacts and `vx clean` refuses `keep` (issue #54).
//! Everything lives in a tempdir; config, data and cargo homes point there too.

use std::path::Path;
use std::process::{Command, Output};

fn cargo_project(dir: &Path) {
    std::fs::create_dir_all(dir.join("target")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "").unwrap();
    std::fs::write(dir.join("target").join("CACHEDIR.TAG"), "").unwrap();
}

fn vx(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vx"))
        .args(args)
        .env("VIXIST_DATA_DIR", home.join("data"))
        .env("VIXIST_CONFIG_DIR", home.join("config"))
        .env("CARGO_HOME", home.join("cargo-home"))
        .env("RUSTUP_HOME", home.join("rustup-home"))
        .output()
        .unwrap()
}

#[test]
fn scan_rates_and_clean_refuses_keep() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("work");
    let kept = root.join("Claude Backup").join("snapshot-x").join("app");
    cargo_project(&root.join("app"));
    cargo_project(&kept);
    let root_s = root.to_str().unwrap();

    let out = vx(
        tmp.path(),
        &["scan", root_s, "--provider", "cargo", "--json"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let arts: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rating = |dir: &Path| {
        let a = arts
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["path"] == dir.join("target").to_str().unwrap())
            .unwrap();
        (a["safety"].clone(), a["safety_reason"].clone())
    };
    assert_eq!(
        rating(&root.join("app")),
        ("safe".into(), "Rebuilt by cargo build".into())
    );
    assert_eq!(
        rating(&kept),
        ("keep".into(), "Inside a backup folder".into())
    );

    let out = vx(
        tmp.path(),
        &["scan", root_s, "--provider", "cargo", "--safety", "keep"],
    );
    let table = String::from_utf8_lossy(&out.stdout);
    assert!(table.contains("SAFETY") && table.contains("keep") && !table.contains("safe "));

    let target = kept.join("target");
    let out = vx(
        tmp.path(),
        &[
            "clean",
            target.to_str().unwrap(),
            "--provider",
            "cargo",
            "--yes",
        ],
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("kept: Inside a backup folder"));
    assert!(target.exists());

    let out = vx(tmp.path(), &["clean", "--safe", "--dry-run"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(listed.contains(root.join("app").join("target").to_str().unwrap()));
    assert!(!listed.contains(target.to_str().unwrap()));
    assert!(String::from_utf8_lossy(&out.stderr).contains("would move to trash 1 items"));
}
