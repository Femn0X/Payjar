//! Native project command selection. TOML is never interpreted as shell code.
use std::{env, fs, path::{Path, PathBuf}, process::{Command, Stdio}, io::Write};
use toml::Value;

#[derive(Clone, Debug)]
pub struct Target { pub name: String, pub path: PathBuf, pub library: bool }
pub struct Project { pub root: PathBuf, pub targets: Vec<Target>, pub tests: Vec<Target>, pub default_run: Option<String>, pub debug: bool }

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing or invalid {key}"))
}

fn target(root: &Path, value: &Value, library: bool) -> Result<Target, String> {
    let name = string(value, "name")?;
    if !name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')) {
        return Err(format!("invalid target name {name:?}"));
    }
    let raw = Path::new(string(value, "path")?);
    if raw.is_absolute() || raw.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err("target path must be relative to the project without parent traversal".into());
    }
    let path = root.join(raw).canonicalize().map_err(|e| format!("target {name}: {e}"))?;
    if !path.starts_with(root) || !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("pj") {
        return Err(format!("target {name}: expected a .pj file inside the project"));
    }
    Ok(Target { name: name.into(), path, library })
}

pub fn project_root() -> Result<PathBuf, String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    cwd.ancestors().find(|p| p.join("config.toml").is_file())
        .ok_or("no config.toml found; run PJC init in a project directory")?
        .canonicalize().map_err(|e| e.to_string())
}

impl Project {
    pub fn load(release: bool) -> Result<Self, String> {
        let root = project_root()?;
        let raw = fs::read_to_string(root.join("config.toml")).map_err(|e| e.to_string())?;
        let data: Value = toml::from_str(&raw).map_err(|e| format!("invalid config.toml: {e}"))?;
        let package = data.get("package").ok_or("config.toml needs [package]")?;
        string(package, "name")?;
        string(package, "version")?;
        if package.get("language").and_then(Value::as_str).is_some_and(|s| s != "payjar") {
            return Err("PJC requires a Payjar project; use pjpm for other languages".into());
        }
        let backend = data.get("build").and_then(|v| v.get("backend")).or_else(|| data.get("backend"));
        if backend.is_some_and(|v| v.as_str() != Some("interpreter")) {
            return Err("only the interpreter project backend is currently supported".into());
        }
        let profile_name = if release { "release" } else { "dev" };
        let profile = data.get("profile").and_then(|v| v.get(profile_name));
        let build_debug = data.get("build").and_then(|v| v.get("debug"))
            .map(|v| v.as_bool().ok_or("build.debug must be boolean")).transpose()?;
        let profile_debug = profile.and_then(|v| v.get("debug"))
            .map(|v| v.as_bool().ok_or("profile.debug must be boolean")).transpose()?;
        // An explicit project-wide setting takes precedence over profile defaults.
        let debug = build_debug.or(profile_debug).unwrap_or(false);
        let mut targets = Vec::new();
        if let Some(bins) = data.get("bin") {
            if let Some(list) = bins.as_array() {
                for item in list { targets.push(target(&root, item, false)?); }
            } else if bins.is_table() {
                targets.push(target(&root, bins, false)?);
            } else { return Err("bin must be a [bin] table or [[bin]] array".into()); }
        }
        if let Some(lib) = data.get("lib") { targets.push(target(&root, lib, true)?); }
        if targets.is_empty() { return Err("config.toml must declare [lib], [bin] or [[bin]]".into()); }
        let mut tests = Vec::new();
        if let Some(value) = data.get("test") {
            if let Some(list) = value.as_array() {
                for item in list { tests.push(target(&root, item, false)?); }
            } else if value.is_table() {
                tests.push(target(&root, value, false)?);
            } else { return Err("test must be a [test] table or [[test]] array".into()); }
        }
        let mut test_names = std::collections::BTreeSet::new();
        if tests.iter().any(|t| !test_names.insert(t.name.to_ascii_lowercase())) { return Err("duplicate test name".into()); }
        let mut names = std::collections::BTreeSet::new();
        if targets.iter().any(|t| !names.insert(t.name.to_ascii_lowercase())) { return Err("duplicate target name".into()); }
        let default_run = package.get("default-run").map(|v| v.as_str().map(str::to_owned)
            .ok_or("package.default-run must be a string")).transpose()?;
        if let Some(name) = &default_run {
            if !targets.iter().any(|t| !t.library && &t.name == name) { return Err("default-run must name a binary".into()); }
        }
        Ok(Self { root, targets, tests, default_run, debug })
    }

    pub fn binary(&self, requested: Option<&str>) -> Result<&Target, String> {
        let requested = requested.or(self.default_run.as_deref());
        if let Some(name) = requested {
            return self.targets.iter().find(|t| !t.library && t.name == name)
                .ok_or_else(|| format!("unknown binary {name:?}"));
        }
        let mut binaries = self.targets.iter().filter(|t| !t.library);
        let first = binaries.next().ok_or("project has no executable target")?;
        if binaries.next().is_some() { return Err("multiple binaries: use --bin NAME or set package.default-run".into()); }
        Ok(first)
    }
}

pub fn scaffold(command: &str, args: &[String]) -> Result<(), String> {
    let mut translated = vec![command.to_owned()];
    let mut kind = None;
    for arg in args {
        match arg.as_str() {
            "--lib" | "--bin" => {
                if kind.is_some() { return Err("choose --lib or --bin, not both".into()); }
                kind = Some(if arg == "--lib" { "library" } else { "executable" });
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ => translated.push(arg.clone()),
        }
    }
    if let Some(kind) = kind { translated.extend(["--kind".into(), kind.into()]); }
    if command == "init" { translated.push("--scaffold".into()); }
    bundled_pjpm(&env::current_dir().map_err(|e| e.to_string())?, &translated)
}

pub fn bundled_pjpm(root: &Path, args: &[String]) -> Result<(), String> {
    let python = env::var_os("PAYJAR_PYTHON").unwrap_or_else(|| if cfg!(windows) { "python".into() } else { "python3".into() });
    let mut child = Command::new(python).current_dir(root).args(["-I", "-"]).args(args).stdin(Stdio::piped()).spawn()
        .map_err(|e| format!("cannot launch bundled PJPM: {e}"))?;
    let result = child.stdin.take().ok_or("PJPM stdin unavailable")?.write_all(include_str!("../pjpm.py").as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    result.map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("bundled PJPM exited with status {status}")) }
}

const GENERATED_MARKER: &str = ".payjar-generated";
const GENERATED_CONTENT: &str = "Payjar workspace build output v1\n";

// Check each directory before descending into it. Windows directory
// junctions are reparse points even when they are not classified as symlinks.
fn is_redirected(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() { return true; }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 { return true; }
    }
    false
}

fn ordinary_directory(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_redirected(&meta) || !meta.is_dir() =>
            Err(format!("unsafe build directory: {}", path.display())),
        Ok(_) => {
            let actual = path.canonicalize().map_err(|e| e.to_string())?;
            if actual != path { return Err(format!("redirected build directory: {}", path.display())); }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn output_directory(root: &Path, create: bool) -> Result<Option<PathBuf>, String> {
    let target = root.join("target");
    if !ordinary_directory(&target)? {
        if !create { return Ok(None); }
        fs::create_dir(&target).map_err(|e| e.to_string())?;
        ordinary_directory(&target)?;
    }
    let output = target.join("payjar");
    if !ordinary_directory(&output)? {
        if !create { return Ok(None); }
        fs::create_dir(&output).map_err(|e| e.to_string())?;
        ordinary_directory(&output)?;
        let mut marker = fs::OpenOptions::new().write(true).create_new(true)
            .open(output.join(GENERATED_MARKER)).map_err(|e| e.to_string())?;
        marker.write_all(GENERATED_CONTENT.as_bytes()).map_err(|e| e.to_string())?;
        marker.sync_all().map_err(|e| e.to_string())?;
    }
    let marker = output.join(GENERATED_MARKER);
    let meta = fs::symlink_metadata(&marker).map_err(|_| "refusing to use unmarked target/payjar directory")?;
    if !meta.is_file() || is_redirected(&meta) || meta.len() != GENERATED_CONTENT.len() as u64
        || fs::read_to_string(&marker).map_err(|e| e.to_string())? != GENERATED_CONTENT {
        return Err("refusing to use unmarked target/payjar directory".into());
    }
    Ok(Some(output))
}

pub fn build_workspace(project: &Project, targets: &[&Target], release: bool) -> Result<(), String> {
    let output = output_directory(&project.root, true)?.ok_or("missing output directory")?;
    let profile = if release { "release" } else { "dev" };
    for target in targets {
        let entry = target.path.strip_prefix(&project.root).map_err(|_| "target escapes project")?;
        let entry = entry.to_str().ok_or("target path is not UTF-8")?.replace('\\', "/");
        let filename = format!("{profile}-{}.workspace.json", target.name);
        let final_path = output.join(&filename);
        if let Ok(meta) = fs::symlink_metadata(&final_path) {
            if !meta.is_file() || is_redirected(&meta) {
                return Err(format!("unsafe output file: {filename}"));
            }
        }
        let staging = tempfile::tempdir_in(&output).map_err(|e| e.to_string())?;
        let bundle = staging.path().join("workspace.json");
        bundled_pjpm(&project.root, &[
            "export-workspace".into(), entry, "--output".into(),
            bundle.to_str().ok_or("output path is not UTF-8")?.into(),
        ])?;
        let mut temporary = tempfile::NamedTempFile::new_in(&output).map_err(|e| e.to_string())?;
        let mut source = fs::File::open(&bundle).map_err(|e| e.to_string())?;
        std::io::copy(&mut source, &mut temporary).map_err(|e| e.to_string())?;
        temporary.as_file().sync_all().map_err(|e| e.to_string())?;
        temporary.persist(&final_path).map_err(|e| e.to_string())?;
        println!("Built {} (portable source bundle, not native executable)", final_path.display());
    }
    Ok(())
}

pub fn clean(root: &Path) -> Result<(), String> {
    let Some(output) = output_directory(root, false)? else { return Ok(()); };
    for entry in fs::read_dir(&output).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if (name.starts_with("dev-") || name.starts_with("release-")) && name.ends_with(".workspace.json") {
            if entry.file_type().map_err(|e| e.to_string())?.is_file() {
                fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
            }
        }
    }
    println!("Cleaned generated Payjar workspace bundles");
    Ok(())
}
