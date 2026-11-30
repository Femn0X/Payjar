#![cfg(feature = "native-cli")]
use std::{fs, path::Path, process::Command};

fn run(root: &Path, _entry: &Path, override_script: Option<&Path>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_Payjar"));
    command.current_dir(root).arg("run").env_remove("PAYJAR_PJPM").env("PAYJAR_PYTHON", "python");
    if let Some(script) = override_script { command.env("PAYJAR_PJPM", script); }
    command.output().unwrap()
}

#[test]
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

#[test]
fn native_config_path_dependencies_follow_nested_libraries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for folder in ["app", "Lib/src", "Helper"] { fs::create_dir_all(root.join(folder)).unwrap(); }
    fs::write(root.join("app/config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\n[bin]\nname=\"app\"\npath=\"main.pj\"\n[dependencies]\nLib={path=\"../Lib\",version=\"^1.0.0\"}\n").unwrap();
    fs::write(root.join("app/main.pj"), "import Lib; public class main(@self) { println(answer()); }").unwrap();
    fs::write(root.join("Lib/config.toml"), "[package]\nname=\"Lib\"\nversion=\"1.0.0\"\n[lib]\nname=\"Lib\"\npath=\"src/lib.pj\"\n[dependencies]\nHelper={path=\"../Helper\"}\n").unwrap();
    fs::write(root.join("Lib/src/lib.pj"), "package Lib; import Helper; func answer() -> Int { return helper(); }").unwrap();
    fs::write(root.join("Helper/config.toml"), "[package]\nname=\"Helper\"\nversion=\"1.0.0\"\n[lib]\nname=\"Helper\"\npath=\"helper.pj\"\n").unwrap();
    fs::write(root.join("Helper/helper.pj"), "package Helper; func helper() -> Int { return 42; }").unwrap();
    let result = run(&root.join("app"), &root.join("app/main.pj"), None);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(String::from_utf8_lossy(&result.stdout).trim(), "42");
    assert!(!root.join("app/.pjpm").exists());
    fs::remove_file(root.join("Helper/helper.pj")).unwrap();
    let result = run(&root.join("app"), &root.join("app/main.pj"), None);
    assert!(!result.status.success());
}

#[test]
fn native_project_creation_uses_only_config_and_preserves_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let binary = env!("CARGO_BIN_EXE_Payjar");
    let new = |args: &[&str]| Command::new(binary).current_dir(root).env("PAYJAR_PYTHON", "python").args(args).output().unwrap();
    let created = new(&["new", "demo", "--bin"]);
    assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));
    let project = root.join("demo");
    assert!(project.join("config.toml").is_file());
    assert!(!project.join("pjpackage.toml").exists());
    let run = Command::new(binary).current_dir(&project).arg("run").output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(String::from_utf8_lossy(&run.stdout).contains("Hello from demo!"));
    let before = fs::read(project.join("config.toml")).unwrap();
    assert!(!new(&["new", "demo"]).status.success());
    assert_eq!(fs::read(project.join("config.toml")).unwrap(), before);
    let library = new(&["new", "DemoLib", "--lib"]);
    assert!(library.status.success(), "{}", String::from_utf8_lossy(&library.stderr));
    let result = Command::new(binary).current_dir(root.join("DemoLib")).arg("check").output().unwrap();
    assert!(result.status.success());
}

#[test]
fn build_test_check_and_clean_use_configured_targets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\n[bin]\nname=\"app\"\npath=\"main.pj\"\n[lib]\nname=\"Library\"\npath=\"lib.pj\"\n[[test]]\nname=\"smoke\"\npath=\"test.pj\"\n").unwrap();
    fs::write(root.join("main.pj"), "import Library; public class main(@self) { println(answer()); }").unwrap();
    fs::write(root.join("lib.pj"), "package Library; func answer() -> Int { return 42; }").unwrap();
    fs::write(root.join("test.pj"), "public class main(@self) { println(73); }").unwrap();
    let command = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_Payjar")).current_dir(root)
        .env("PAYJAR_PYTHON", "python").env_remove("PAYJAR_PJPM").args(args).output().unwrap();
    let built = command(&["build", "--release"]);
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let path = root.join("target/payjar/release-app.workspace.json");
    let bundle: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let files: std::collections::BTreeMap<String, String> = serde_json::from_value(bundle["files"].clone()).unwrap();
    let mut engine = payjar::Payjar::new();
    assert_eq!(engine.run_workspace(bundle["entry"].as_str().unwrap(), &files).unwrap().stdout, "42\n");
    assert!(command(&["build", "--release"]).status.success());
    let tests = command(&["test"]);
    assert!(tests.status.success());
    assert!(String::from_utf8_lossy(&tests.stdout).contains("1 passed; 0 failed"));
    fs::write(root.join("test.pj"), "public class main(@self) { system.exit(1); }").unwrap();
    assert!(!command(&["test"]).status.success());
    fs::write(root.join("main.pj"), "import Missing; public class main(@self) {}").unwrap();
    assert!(!command(&["check"]).status.success());
    let keep = root.join("target/payjar/keep.txt");
    fs::write(&keep, "keep").unwrap();
    fs::remove_file(root.join("test.pj")).unwrap();
    assert!(command(&["clean"]).status.success());
    assert!(!path.exists());
    assert!(keep.is_file());
    assert!(root.join("main.pj").is_file());
}

#[test]
fn build_and_clean_reject_unowned_output_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\n[bin]\nname=\"app\"\npath=\"main.pj\"\n").unwrap();
    fs::write(root.join("main.pj"), "public class main(@self) {}").unwrap();
    fs::create_dir_all(root.join("target/payjar")).unwrap();
    let sentinel = root.join("target/payjar/dev-unrelated.workspace.json");
    fs::write(&sentinel, "not generated").unwrap();
    let command = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_Payjar")).current_dir(root)
        .env("PAYJAR_PYTHON", "python").args(args).output().unwrap();
    assert!(!command(&["clean"]).status.success());
    assert!(!command(&["build"]).status.success());
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "not generated");
    fs::remove_dir_all(root.join("target")).unwrap();
    assert!(command(&["clean"]).status.success());
}

#[test]
#[cfg(unix)]
fn clean_rejects_redirected_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("config.toml"), "[package]\nname=\"app\"\nversion=\"1.0.0\"\n").unwrap();
    fs::create_dir_all(root.join("outside/payjar")).unwrap();
    fs::write(root.join("outside/payjar/.payjar-generated"), "Payjar workspace build output v1\n").unwrap();
    let sentinel = root.join("outside/payjar/dev-keep.workspace.json");
    fs::write(&sentinel, "keep").unwrap();
    std::os::unix::fs::symlink(root.join("outside"), root.join("target")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_Payjar")).current_dir(root).arg("clean").output().unwrap();
    assert!(!output.status.success());
    assert!(sentinel.is_file());
}
