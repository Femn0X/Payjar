#![cfg(feature = "native-cli")]
use std::{fs, path::Path, process::Command};

fn run(root: &Path, _entry: &Path, override_script: Option<&Path>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_Payjar"));
    command.current_dir(root).arg("run").env_remove("PAYJAR_PJPM");
    if let Some(script) = override_script { command.env("PAYJAR_PJPM", script); }
    command.output().unwrap()
}

#[test]
#[cfg(not(windows))]
fn native_import_installs_declared_transitive_packages_and_reuses_cache() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\nlanguage=\"payjar\"\n[[bin]]\nname=\"app\"\npath=\"src/main.pj\"\n[dependencies]\nDemo=\"1.0.0\"\n").unwrap();
    let entry = project.join("src/main.pj");
    fs::write(&entry, "import Demo; public class main(@self) { println(answer()); }").unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pjpm_registry_fixture.py");
    let first = run(&project.join("src"), &entry, Some(&fixture));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(String::from_utf8_lossy(&first.stdout).lines().any(|line| line == "42"));
    assert!(project.join(".pjpm/packages/Demo/1.0.0/init.pj").is_file());
    assert!(project.join(".pjpm/packages/Helper/1.0.0/init.pj").is_file());
    let lock = fs::read(project.join("pjpm.lock")).unwrap();
    // Bundled real PJPM (without the fixture registry) must use cached sources.
    fs::write(project.join("pjpm.py"), "raise RuntimeError('must not run project script')").unwrap();
    let second = run(&project.join("src"), &entry, None);
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    assert_eq!(String::from_utf8_lossy(&second.stdout).trim(), "42");
    assert_eq!(fs::read(project.join("pjpm.lock")).unwrap(), lock);
    fs::remove_file(project.join(".pjpm/packages/Helper/1.0.0/init.pj")).unwrap();
    let restored = run(&project.join("src"), &entry, Some(&fixture));
    assert!(restored.status.success(), "{}", String::from_utf8_lossy(&restored.stderr));
    assert!(String::from_utf8_lossy(&restored.stdout).lines().any(|line| line == "42"));
    assert!(project.join(".pjpm/packages/Helper/1.0.0/init.pj").is_file());
    assert_eq!(fs::read(project.join("pjpm.lock")).unwrap(), lock);
}

#[test]
fn project_targets_and_direct_file_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\ndefault-run=\"first\"\n[[bin]]\nname=\"first\"\npath=\"first.pj\"\n[[bin]]\nname=\"second\"\npath=\"second.pj\"\n[lib]\nname=\"Library\"\npath=\"lib.pj\"\n").unwrap();
    fs::write(root.join("first.pj"), "public class main(@self) { println(11); }").unwrap();
    fs::write(root.join("second.pj"), "public class main(@self) { println(22); }").unwrap();
    fs::write(root.join("lib.pj"), "package Library; func answer() -> Int { return 42; }").unwrap();
    let command = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_Payjar")).current_dir(root).args(args).output().unwrap();
    let first = command(&["run"]);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert_eq!(String::from_utf8_lossy(&first.stdout).trim(), "11");
    let second = command(&["run", "--bin", "second", "--release"]);
    assert!(second.status.success());
    assert_eq!(String::from_utf8_lossy(&second.stdout).trim(), "22");
    let check = command(&["check"]);
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stdout).contains("Checked Library"));
    assert!(!command(&["first.pj"]).status.success());
    assert!(!command(&["run", "--bin", "missing"]).status.success());
    assert!(command(&["cli"]).status.success());
}
