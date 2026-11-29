//! In-memory import graph for host-provided Payjar source. No OS access.
use super::{AstNode, Env, NodeType, PJObject, Parser, Scope, Value, BUILTIN_MODULE_NAMES, collect_imports, detect_package, load_builtin_package, tokenize};
use super::sdk::{self, PayjarErrorKind};
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}, rc::Rc};

const MAX_IMPORT_DEPTH: usize = 64;
const MAX_FILES: usize = 512;
const MAX_IMPORTS: usize = 512;
const MAX_PATH: usize = 1024;

fn import_error(message: impl std::fmt::Display) -> ! {
    sdk::abort(PayjarErrorKind::Unsupported, format!("Import Error: {message}"))
}

fn normalize(base: &str, requested: &str) -> Result<String, String> {
    if requested.len() > MAX_PATH { return Err("workspace path too long".into()); }
    let requested = requested.replace('\\', "/");
    if requested.is_empty() || requested.contains(':') || requested.chars().any(char::is_control) {
        return Err("invalid workspace path".into());
    }
    let mut parts: Vec<&str> = if requested.starts_with('/') || base.is_empty() {
        Vec::new()
    } else {
        base.split('/').collect()
    };
    for part in requested.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() { return Err("path escapes workspace root".into()); }
            }
            _ => parts.push(part),
        }
    }
    if parts.is_empty() { return Err("empty workspace path".into()); }
    let path = parts.join("/");
    if path.len() > MAX_PATH { return Err("workspace path too long".into()); }
    Ok(path)
}

pub(super) fn canonical_entry(entry: &str) -> Result<String, String> {
    normalize("", entry)
}

enum Import {
    Builtin(String, Option<String>),
    Library { path: String, ast: AstNode, alias: Option<String>, first: bool },
}

pub(super) struct Plan(Vec<Import>);

struct Resolver<'a> {
    files: &'a BTreeMap<String, String>,
    stack: Vec<String>,
    loaded: BTreeMap<String, (AstNode, Option<String>)>,
    imports_seen: usize,
    installed_aliases: BTreeSet<(String, Option<String>)>,
    plan: Vec<Import>,
}

impl Resolver<'_> {
    fn locate(&self, from: &str, request: &str) -> (String, Option<String>) {
        let base = from.rsplit_once('/').map_or("", |(dir, _)| dir);
        let path = normalize(base, request).unwrap_or_else(|error| import_error(error));
        let local = if path.rsplit('/').next().is_some_and(|name| name.contains('.')) {
            path
        } else {
            format!("{path}.pj")
        };
        if self.files.contains_key(&local) { return (local, None); }
        // Native folder package naming: name/init.pj in the virtual root.
        if request.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') && !request.is_empty() {
            let folder = format!("{request}/init.pj");
            if self.files.contains_key(&folder) { return (folder, Some(request.to_owned())); }
        }
        import_error(format!("cannot find {request:?} from {from:?}"))
    }

    fn walk(&mut self, from: &str, imports: Vec<(String, Option<String>)>) {
        for (request, alias) in imports {
            self.imports_seen += 1;
            if self.imports_seen > MAX_IMPORTS { import_error("workspace import count limit exceeded"); }
            if BUILTIN_MODULE_NAMES.contains(&request.as_str()) {
                self.plan.push(Import::Builtin(request, alias));
                continue;
            }
            let (path, expected_package) = self.locate(from, &request);
            if self.stack.contains(&path) {
                import_error(format!("circular import: {} -> {path}", self.stack.join(" -> ")));
            }
            // A file first imported by path must still satisfy a later named package lookup.
            if let Some((_, declared)) = self.loaded.get(&path) {
                if let Some(expected) = &expected_package {
                    if declared.as_ref() != Some(expected) {
                        import_error(format!("{path} must declare package {expected}"));
                    }
                }
            }
            if self.installed_aliases.contains(&(path.clone(), alias.clone())) { continue; }
            let first = !self.loaded.contains_key(&path);
            if first {
                if self.stack.len() >= MAX_IMPORT_DEPTH || self.loaded.len() >= MAX_FILES {
                    import_error("workspace import limit exceeded");
                }
                let source = &self.files[&path];
                sdk::stage(PayjarErrorKind::Lex);
                let tokens = tokenize(source);
                sdk::stage(PayjarErrorKind::Parse);
                let declared = detect_package(&tokens);
                if let Some(expected) = &expected_package {
                    if declared.as_ref() != Some(expected) {
                        import_error(format!("{path} must declare package {expected}"));
                    }
                }
                let dependencies = collect_imports(&tokens);
                let ast = Parser::new(tokens).parse_workspace_library();
                self.stack.push(path.clone());
                self.walk(&path, dependencies);
                self.stack.pop();
                self.loaded.insert(path.clone(), (ast, declared));
            }
            self.installed_aliases.insert((path.clone(), alias.clone()));
            self.plan.push(Import::Library {
                ast: self.loaded[&path].0.clone(), path, alias, first,
            });
        }
    }
}

pub(super) fn resolve(entry: &str, files: &BTreeMap<String, String>, imports: Vec<(String, Option<String>)>) -> Plan {
    if files.len() > MAX_FILES { import_error("too many workspace files"); }
    let mut resolver = Resolver {
        files, stack: vec![entry.to_owned()], loaded: BTreeMap::new(),
        installed_aliases: BTreeSet::new(), plan: Vec::new(), imports_seen: 0,
    };
    resolver.walk(entry, imports);
    Plan(resolver.plan)
}

pub(super) fn install(env: &mut Env, plan: Plan) {
    // All imports have already been parsed and resolved before mutating env.
    for import in plan.0 {
        match import {
            Import::Builtin(name, alias) => { load_builtin_package(env, &name, alias.as_deref(), false); }
            Import::Library { path, ast, alias, first } => {
                if first {
                    for node in &ast.body {
                        let Some(name) = node.name.clone() else { continue; };
                        match node.typ {
                            NodeType::FuncDef => { env.funcs.insert(name, node.clone()); }
                            NodeType::ClassDef => { env.classes.insert(name, node.clone()); }
                            NodeType::EnumDef => { env.enums.insert(name, node.params.clone()); }
                            _ => {}
                        }
                    }
                }
                if let Some(alias) = alias {
                    // Namespace methods are ordinary functions, as in the native
                    // folder-package loader. Classes are registered flat.
                    let mut class = AstNode::new(NodeType::ClassDef);
                    class.name = Some(path.clone());
                    for node in ast.body {
                        if node.typ == NodeType::FuncDef {
                            let mut method = node;
                            method.set_is_method(false);
                            class.methods.push(method);
                        }
                    }
                    let object = PJObject { class_name: path, fields: Vec::new(), class_def: class };
                    Scope::set_declare(&env.scope, &alias, Value::Object(Rc::new(RefCell::new(object))), false);
                }
            }
        }
    }
}
