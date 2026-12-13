#![cfg(feature = "native-cli")]
use std::{fs, process::Command};

#[test]
fn build_debug_controls_project_execution() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("main.pj"), "public class main(@self) { println(42); }").unwrap();
    let base = "[package]\nname=\"app\"\nversion=\"1.0.0\"\n[bin]\nname=\"app\"\npath=\"main.pj\"\n[[test]]\nname=\"smoke\"\npath=\"main.pj\"\n";
    let cases: &[(&str, &[&str], bool)] = &[
        ("", &["run"], false),
        ("[build]\ndebug=true\n", &["run"], true),
        ("[build]\ndebug=true\n[profile.dev]\ndebug=false\n", &["run"], true),
        ("[build]\ndebug=true\n[profile.release]\ndebug=false\n", &["run", "--release"], true),
        ("[build]\ndebug=false\n[profile.dev]\ndebug=true\n", &["run"], false),
        ("[profile.dev]\ndebug=true\n", &["run"], true),
        ("[profile.dev]\ndebug=true\n", &["run", "--release"], false),
        ("[profile.release]\ndebug=true\n", &["run", "--release"], true),
        ("[build]\ndebug=true\n", &["test", "--test", "smoke"], true),
        ("[build]\ndebug=true\n", &["test"], true),
    ];
    for (settings, args, expected) in cases {
        fs::write(root.join("config.toml"), format!("{base}{settings}")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_Payjar"))
            .current_dir(root).args(*args).output().unwrap();
        assert!(output.status.success(), "{settings}: {}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.lines().any(|line| line.trim() == "42"), "{stdout}");
        assert_eq!(stdout.contains("=== TOKENS ==="), *expected, "{settings} {args:?}: {stdout}");
        assert_eq!(stdout.contains("=== Parse OK ==="), *expected, "{settings} {args:?}: {stdout}");
    }
    fs::write(root.join("config.toml"), format!("{base}[build]\ndebug=\"true\"\n")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_Payjar"))
        .current_dir(root).arg("run").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("build.debug must be boolean"));
}
