//! Regression coverage for the Linux updater's staged-binary `--version` probe.
//!
//! `rune-update` runs the staged binary with `RUNE_STAGE_WARM=1` and no display server. The app
//! must print the exact version banner and exit before Rune tries to open a window.

#[test]
fn linux_stage_warm_version_probe_matches_updater_expectation() {
    if !cfg!(target_os = "linux") {
        return;
    }

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_co-learn"))
        .arg("--version")
        .env("RUNE_STAGE_WARM", "1")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("spawn co-learn --version");

    assert!(
        output.status.success(),
        "status: {}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.trim(),
        format!("co-learn {} (stable)", env!("CARGO_PKG_VERSION")),
        "banner must match rune-update's Linux version probe"
    );
}
