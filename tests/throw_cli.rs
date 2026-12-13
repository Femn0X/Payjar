#![cfg(feature = "native-cli")]
use std::{fs, process::Command};

#[test]
fn uncaught_match_throw_exits_and_colors_only_when_enabled() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\n[bin]\nname=\"app\"\npath=\"main.pj\"\n").unwrap();
    fs::write(dir.path().join("main.pj"), r#"public class main(@self) {
        println("before");
        match 1 { _ => throw "boom" }
        println("after");
    }"#).unwrap();
    for no_color in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_Payjar"));
        command.current_dir(dir.path()).arg("run").env("FORCE_COLOR", "1").env_remove("NO_COLOR");
        if no_color { command.env("NO_COLOR", "1"); }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "before");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("boom"));
        assert_eq!(stderr.contains("\x1b[31mboom\x1b[0m"), !no_color);
    }
}
