//! Connects runtime imports to the pjpm project lockfile.
//! Packages remain source files: downloading them does not transpile other languages.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BUNDLED_PJPM: &str = include_str!("../../pjpm.py");

fn is_project(root: &Path) -> bool {
    root.join("pjpackage.toml").is_file() || root.join("package.toml").is_file()
        || root.join("config.toml").is_file() || root.join("pjforeign.json").is_file()
}

pub fn project_root_for_script(script_path: &Path) -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let absolute = if script_path.is_absolute() { script_path.to_path_buf() } else { cwd.join(script_path) };
    let absolute = absolute.canonicalize().unwrap_or(absolute);
    absolute.parent().and_then(|parent| parent.ancestors().find(|candidate| is_project(candidate)))
        .map(|root| root.canonicalize().unwrap_or_else(|_| root.to_path_buf())).unwrap_or(cwd)
}

fn has_declared_config_dependencies(project_root: &Path) -> Result<bool, String> {
    let config = project_root.join("config.toml");
    if config.is_file() {
        let data = fs::read_to_string(&config).map_err(|error| format!("Cannot read {}: {error}", config.display()))?;
        let data: toml::Value = toml::from_str(&data).map_err(|error| format!("Invalid config.toml: {error}"))?;
        if let Some(dependencies) = data.get("dependencies") {
            return dependencies.as_table().map(|table| !table.is_empty() || project_root.join("pjpm.lock").is_file())
                .ok_or_else(|| "[dependencies] must be a table".into());
        }
        if data.get("package").is_some() { return Ok(project_root.join("pjpm.lock").is_file()); }
    }
    Ok(project_root.join("pjpackage.toml").is_file())
}

fn sync_with(project_root: &Path, python: &std::ffi::OsStr, override_path: Option<&Path>) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut command = Command::new(python);
    command.arg("-I").current_dir(project_root);
    if let Some(script) = override_path {
        if !script.is_absolute() || !script.is_file() {
            return Err("PAYJAR_PJPM must point to an absolute, trusted pjpm.py file".into());
        }
        let status = command.arg(script).arg("sync").status()
            .map_err(|error| format!("Unable to run PJPM: {error}"))?;
        if status.success() { return Ok(()); }
        return Err(format!("pjpm sync failed in {} (exit code {:?})", project_root.display(), status.code()));
    }
    // Embed the matching client rather than running arbitrary project scripts.
    // stdin avoids platform command-line length limits; isolated Python mode
    // ignores PYTHONPATH and the project directory during module imports.
    let mut child = command.arg("-").arg("sync").stdin(Stdio::piped()).spawn()
        .map_err(|error| format!("Unable to run bundled PJPM: {error}. Install Python 3.11+ or set PAYJAR_PYTHON."))?;
    let write = child.stdin.take().ok_or("PJPM stdin unavailable")
        .and_then(|mut input| input.write_all(BUNDLED_PJPM.as_bytes()).map_err(|_| "Could not send bundled PJPM client"));
    let status = child.wait().map_err(|error| format!("Unable to wait for PJPM: {error}"))?;
    write.map_err(str::to_owned)?;
    if status.success() { Ok(()) } else {
        Err(format!("pjpm sync failed in {} (exit code {:?})", project_root.display(), status.code()))
    }
}

/// Synchronize explicitly declared project dependencies before native execution.
/// This never runs package build scripts. A complete lock/cache stays offline.
pub fn sync_config_dependencies(project_root: &Path) -> Result<(), String> {
    if !has_declared_config_dependencies(project_root)? && !project_root.join("pjforeign.json").is_file() { return Ok(()); }
    let python = env::var_os("PAYJAR_PYTHON")
        .unwrap_or_else(|| if cfg!(windows) { "python".into() } else { "python3".into() });
    let override_path = env::var_os("PAYJAR_PJPM").map(PathBuf::from);
    sync_with(project_root, &python, override_path.as_deref())
}

fn safe_lock_version(version: &str) -> bool {
    !version.is_empty()
        && !matches!(version, "." | "..")
        && version.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'+'))
}

fn config_value(root: &Path) -> Result<Option<toml::Value>, String> {
    let path = root.join("config.toml");
    if !path.is_file() { return Ok(None); }
    let raw = fs::read_to_string(path).map_err(|error| error.to_string())?;
    toml::from_str(&raw).map(Some).map_err(|error| format!("invalid config.toml: {error}"))
}

fn library_entry(root: &Path, name: &str) -> Result<PathBuf, String> {
    let mut entry = "init.pj".to_owned();
    if let Some(config) = config_value(root)? {
        if let Some(package) = config.get("package") {
            if package.get("name").and_then(toml::Value::as_str) != Some(name) {
                return Err(format!("library manifest name does not match {name}"));
            }
            if package.get("language").and_then(toml::Value::as_str).is_some_and(|s| s != "payjar") {
                return Err(format!("{name}: direct import requires a Payjar library"));
            }
            let lib = config.get("lib").ok_or_else(|| format!("{name}: config.toml needs [lib]"))?;
            entry = lib.get("path").and_then(toml::Value::as_str)
                .ok_or("lib.path must be a string")?.to_owned();
        }
    }
    checked_library_path(root, name, &entry)
}

fn checked_library_path(root: &Path, name: &str, entry: &str) -> Result<PathBuf, String> {
    let relative = Path::new(entry);
    if relative.is_absolute() || relative.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err("invalid library entry path".into());
    }
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    let path = root.join(relative).canonicalize().map_err(|error| format!("{name}: missing library entry: {error}"))?;
    if !path.starts_with(&root) || !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("pj") {
        return Err("library entry must be a .pj file inside its package".into());
    }
    Ok(path)
}

fn explicit_local_packages(root: &Path, found: &mut std::collections::BTreeMap<String, PathBuf>, stack: &mut Vec<PathBuf>) -> Result<(), String> {
    if stack.len() >= 64 { return Err("local dependency depth exceeded".into()); }
    let Some(config) = config_value(root)? else { return Ok(()); };
    let Some(deps) = config.get("dependencies").and_then(toml::Value::as_table) else { return Ok(()); };
    for (name, spec) in deps {
        let Some(path) = spec.get("path").and_then(toml::Value::as_str) else { continue; };
        if Path::new(path).is_absolute() { return Err("local dependency path must be relative".into()); }
        let folder = root.join(path).canonicalize().map_err(|error| format!("{name}: {error}"))?;
        if stack.contains(&folder) { return Err(format!("local dependency cycle: {name}")); }
        if let Some(previous) = found.get(name) {
            if previous != &folder { return Err(format!("conflicting local paths for {name}")); }
            continue;
        }
        library_entry(&folder, name)?;
        found.insert(name.clone(), folder.clone());
        stack.push(folder.clone());
        explicit_local_packages(&folder, found, stack)?;
        stack.pop();
    }
    Ok(())
}

/// Only a missing package (or an explicitly foreign registry package) may
/// fall through to a foreign adapter. Invalid native manifests are errors.
#[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
pub fn foreign_fallback_allowed(error: &str) -> bool {
    error.contains("not found locally") || error.contains("has no Payjar init.pj")
        || error.contains("direct import requires a Payjar library")
}

pub fn package_init_path(project_root: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return Err("invalid package name".into());
    }
    if let Some(config) = config_value(project_root)? {
        if let Some(lib) = config.get("lib") {
            if lib.get("name").and_then(toml::Value::as_str) == Some(name) {
                let entry = lib.get("path").and_then(toml::Value::as_str).ok_or("lib.path must be a string")?;
                return checked_library_path(project_root, name, entry);
            }
        }
    }
    let mut paths = std::collections::BTreeMap::new();
    explicit_local_packages(project_root, &mut paths, &mut vec![project_root.to_path_buf()])?;
    if let Some(folder) = paths.get(name) { return library_entry(folder, name); }
    // Explicit local package sources win over anything from the package manager.
    let local = project_root.join(name).join("init.pj");
    if local.is_file() {
        return Ok(local);
    }
    let lock_path = project_root.join("pjpm.lock");
    if !lock_path.is_file() {
        return Err(format!("package '{}' not found locally and {} does not exist; add it under [dependencies] in config.toml",
                           name, lock_path.display()));
    }
    let lock: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&lock_path)
            .map_err(|err| format!("Cannot read {}: {}", lock_path.display(), err))?
    ).map_err(|err| format!("Invalid {}: {}", lock_path.display(), err))?;
    let record = lock.get("packages").and_then(|packages| packages.as_array())
        .and_then(|packages| packages.iter().find(|entry| entry.get("name").and_then(|s| s.as_str()) == Some(name)))
        .ok_or_else(|| format!("package '{}' not found locally or in {}", name, lock_path.display()))?;
    let version = record.get("version").and_then(|value| value.as_str())
        .filter(|version| safe_lock_version(version))
        .ok_or_else(|| format!("Invalid locked version for package '{}'", name))?;
    let folder = project_root.join(".pjpm").join("packages").join(name).join(version);
    let installed = folder.join("init.pj");
    if folder.join("config.toml").is_file() { return library_entry(&folder, name); }
    if installed.is_file() {
        return Ok(installed);
    }
    Err(format!("package '{}' is installed as {} but has no Payjar init.pj; direct import requires Payjar source (other languages need a runtime bridge)",
                name, project_root.join(".pjpm/packages").join(name).join(version).display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn local_package_has_priority() {
        let dir = tempdir().unwrap();
        let local = dir.path().join("Demo/init.pj");
        fs::create_dir_all(local.parent().unwrap()).unwrap();
        fs::write(&local, "package Demo;").unwrap();
        assert_eq!(package_init_path(dir.path(), "Demo").unwrap(), local);
    }

    #[test]
    fn finds_installed_package_by_locked_version() {
        let dir = tempdir().unwrap();
        let installed = dir.path().join(".pjpm/packages/Demo/1.2.3/init.pj");
        fs::create_dir_all(installed.parent().unwrap()).unwrap();
        fs::write(&installed, "package Demo;").unwrap();
        fs::write(dir.path().join("pjpm.lock"),
                  r#"{"packages":[{"name":"Demo","version":"1.2.3"}]}"#).unwrap();
        assert_eq!(package_init_path(dir.path(), "Demo").unwrap(), installed);
    }

    #[test]
    fn interpreter_loads_a_pjpm_installed_payjar_module() {
        let dir = tempdir().unwrap();
        let installed = dir.path().join(".pjpm/packages/Geometry/1.0.1/init.pj");
        fs::create_dir_all(installed.parent().unwrap()).unwrap();
        fs::write(&installed, "package Geometry;\nfunc hypot(a:Float,b:Float)->Float { let left:Float = a*a; let right:Float = b*b; return math.sqrt(left+right); }\n").unwrap();
        fs::write(dir.path().join("pjpm.lock"),
                  r#"{"packages":[{"name":"Geometry","version":"1.0.1"}]}"#).unwrap();
        let mut env = super::super::Env::new();
        env.package_root = dir.path().to_path_buf();
        super::super::load_folder_package(&mut env, "Geometry", None, false).unwrap();
        assert!(env.funcs.contains_key("hypot"));
    }

    #[test]
    fn prevents_unsafe_version_paths() {
        assert!(!safe_lock_version("../outside"));
        assert!(!safe_lock_version("1/../../bad"));
        assert!(!safe_lock_version(".."));
        assert!(safe_lock_version("1.2.3-rc.1+build"));
    }

    #[test]
    fn prefers_the_script_project_config_over_cwd() {
        let dir = tempdir().unwrap();
        let project = dir.path().join("other-project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("config.toml"), "[dependencies]\nGeometry = \"1.0.1\"").unwrap();
        assert_eq!(project_root_for_script(&project.join("main.pj")), project.canonicalize().unwrap());
    }

    #[test]
    fn finds_manifest_above_nested_source() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src/nested")).unwrap();
        fs::write(root.join("pjpackage.toml"), "[dependencies]\nDemo = \"1.0.0\"\n").unwrap();
        let script = root.join("src/nested/main.pj");
        fs::write(&script, "").unwrap();
        assert_eq!(project_root_for_script(&script), root.canonicalize().unwrap());
        assert!(has_declared_config_dependencies(root).unwrap());
    }

    #[test]
    #[cfg(not(windows))]
    fn bundled_sync_ignores_project_pjpm_script() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("config.toml"), "[dependencies]\nDemo = \"1.0.0\"\n").unwrap();
        fs::create_dir(dir.path().join("Demo")).unwrap();
        fs::write(dir.path().join("Demo/init.pj"), "package Demo;").unwrap();
        fs::write(dir.path().join("pjpm.py"), "raise RuntimeError('untrusted project script')\n").unwrap();
        sync_with(dir.path(), std::ffi::OsStr::new("python3"), None).unwrap();
    }

    #[test]
    fn ignores_runtime_config_without_dependencies() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("config.toml"), "backend = \"interpreter\"\n").unwrap();
        assert!(!has_declared_config_dependencies(dir.path()).unwrap());
        sync_config_dependencies(dir.path()).unwrap();
    }
}
