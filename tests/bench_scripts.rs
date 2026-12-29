//! Runs the PowerShell benchmark script self-tests through `cargo test`.
//!
//! This runs the script checks inside the existing CI `cargo test` jobs on
//! Windows (using Windows PowerShell 5.1, which is always present on Windows)
//! without modifying workflow files or requiring extra CI steps.

#[cfg(windows)]
#[test]
fn benchmark_powershell_script_self_tests_pass() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scripts")
        .join("test-bench-scripts.ps1");
    assert!(script.is_file(), "missing script {}", script.display());

    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .output()
        .expect("failed to launch powershell.exe for benchmark script self-tests");

    assert!(
        output.status.success(),
        "benchmark script self-tests failed (status {:?})\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("benchmark script self-tests passed"),
        "unexpected self-test output: {stdout}"
    );
}
