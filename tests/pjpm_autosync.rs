#![cfg(feature = "native-cli")]
use std::{fs, path::Path, process::Command};

fn run(root: &Path, entry: &Path, override_script: Option<&Path>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_Payjar"));
    command.current_dir(root).arg(entry).env_remove("PAYJAR_PJPM");
    if let Some(script) = override_script { command.env("PAYJAR_PJPM", script); }
    command.output().unwrap()
}

#[test]
#[cfg(not(windows))]
fn native_import_installs_declared_transitive_packages_and_reuses_cache() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("pjpackage.toml"), "[package]\nschema=2\nname=\"app\"\nversion=\"1.0.0\"\nlanguage=\"payjar\"\n[dependencies]\nDemo=\"1.0.0\"\n").unwrap();
    let entry = project.join("src/main.pj");
    fs::write(&entry, "import Demo; public class main(@self) { println(answer()); }").unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pjpm_registry_fixture.py");
    let first = run(temp.path(), &entry, Some(&fixture));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(String::from_utf8_lossy(&first.stdout).lines().any(|line| line == "42"));
    assert!(project.join(".pjpm/packages/Demo/1.0.0/init.pj").is_file());
    assert!(project.join(".pjpm/packages/Helper/1.0.0/init.pj").is_file());
    let lock = fs::read(project.join("pjpm.lock")).unwrap();
    // Bundled real PJPM (without the fixture registry) must use cached sources.
    fs::write(project.join("pjpm.py"), "raise RuntimeError('must not run project script')").unwrap();
    let second = run(temp.path(), &entry, None);
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    assert_eq!(String::from_utf8_lossy(&second.stdout).trim(), "42");
    assert_eq!(fs::read(project.join("pjpm.lock")).unwrap(), lock);
    fs::remove_file(project.join(".pjpm/packages/Helper/1.0.0/init.pj")).unwrap();
    let restored = run(temp.path(), &entry, Some(&fixture));
    assert!(restored.status.success(), "{}", String::from_utf8_lossy(&restored.stderr));
    assert!(String::from_utf8_lossy(&restored.stdout).lines().any(|line| line == "42"));
    assert!(project.join(".pjpm/packages/Helper/1.0.0/init.pj").is_file());
    assert_eq!(fs::read(project.join("pjpm.lock")).unwrap(), lock);
}
