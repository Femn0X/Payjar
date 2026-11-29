//! Native project command selection. TOML is never interpreted as shell code.
use std::{env, fs, path::{Path, PathBuf}, process::{Command, Stdio}, io::Write};
use toml::Value;

#[derive(Clone, Debug)]
pub struct Target { pub name: String, pub path: PathBuf, pub library: bool }
pub struct Project { pub root: PathBuf, pub targets: Vec<Target>, pub default_run: Option<String>, pub debug: bool }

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

impl Project {
    pub fn load(release: bool) -> Result<Self, String> {
        let cwd = env::current_dir().map_err(|e| e.to_string())?;
        let root = cwd.ancestors().find(|p| p.join("config.toml").is_file())
            .ok_or("no config.toml found; run PJC init in a project directory")?
            .canonicalize().map_err(|e| e.to_string())?;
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
        let debug = match profile.and_then(|v| v.get("debug")) {
            Some(v) => v.as_bool().ok_or("profile.debug must be boolean")?,
            None => false,
        };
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
        let mut names = std::collections::BTreeSet::new();
        if targets.iter().any(|t| !names.insert(&t.name)) { return Err("duplicate target name".into()); }
        let default_run = package.get("default-run").map(|v| v.as_str().map(str::to_owned)
            .ok_or("package.default-run must be a string")).transpose()?;
        if let Some(name) = &default_run {
            if !targets.iter().any(|t| !t.library && &t.name == name) { return Err("default-run must name a binary".into()); }
        }
        Ok(Self { root, targets, default_run, debug })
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
    let python = env::var_os("PAYJAR_PYTHON").unwrap_or_else(|| if cfg!(windows) { "python".into() } else { "python3".into() });
    let mut child = Command::new(python).args(["-I", "-"]).args(translated).stdin(Stdio::piped()).spawn()
        .map_err(|e| format!("cannot launch bundled PJPM: {e}"))?;
    let result = child.stdin.take().ok_or("PJPM stdin unavailable")?.write_all(include_str!("../pjpm.py").as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    result.map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("project creation failed".into()) }
}
