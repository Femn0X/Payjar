// src/payjar/mod.rs
// Sub-modules

 // Route interpreter output through the active embedded session, or the native terminal.
macro_rules! pj_print { ($($arg:tt)*) => { $crate::payjar::sdk::emit(false, format_args!($($arg)*), false) }; }
macro_rules! pj_eprint { ($($arg:tt)*) => { $crate::payjar::sdk::emit(true, format_args!($($arg)*), false) }; }
macro_rules! pj_println {
    () => { $crate::payjar::sdk::emit(false, format_args!(""), true) };
    ($($arg:tt)*) => { $crate::payjar::sdk::emit(false, format_args!($($arg)*), true) };
}
macro_rules! pj_eprintln {
    () => { $crate::payjar::sdk::emit(true, format_args!(""), true) };
    ($($arg:tt)*) => { $crate::payjar::sdk::emit(true, format_args!($($arg)*), true) };
}

pub(crate) mod sdk;
pub mod ast;
pub mod lexer;
pub mod parser;
pub mod builtins;
#[cfg(all(feature = "database", not(target_family = "wasm")))]
pub mod sqlite3;
#[cfg(all(feature = "desktop", not(target_family = "wasm")))]
pub mod gui_channel;
pub mod jit;
pub mod asm;
pub mod asm_vm;
pub mod asm_native;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
mod package_manager;
#[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
mod runtime_bridge;

// Re-export everything callers need
pub use ast::{AstNode, NodeType};
pub use lexer::tokenize;
pub use parser::Parser;

use std::cell::RefCell;
// Faster non-cryptographic hashing for interpreter symbol tables.
use rustc_hash::FxHashMap as HashMap;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
use std::fs;
use std::path::PathBuf;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
use std::process;
use std::rc::Rc;
// ============================================================
// TOKEN TYPES  (used by lexer, parser, and interpreter)
// ============================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenType {
    Import, Public, Private, Class, Enum, Main, Self_, InnerSelf,
    Def, Print, Perror, Let, Const, New,
    Readln, Readi, Readf, Return, If, Match, Else, While, For, In, Range,
    Package,Continue,Break,
    Async, Await,
    Try, Except, Finally, Throw,
    ComplexType, ImaginaryLiteral,
    And, Or, Not,
    PlusEqual, MinusEqual,
    Identifier, Number, FloatLiteral, StringLiteral, BacktickString, RegexString,
    Plus, Minus, Multiply, Divide, Modulo,
    Equal, EqualEqual, NotEqual,
    LessThan, GreaterThan, LessEqual, GreaterEqual,
    LParen, RParen, LBrack, RBrack, LBrace, RBrace,
    Line, Amp, QM, Caret,
    Semicolon, Comma, Dot, Colon, At, As,
    Eof,
    Int, Float, Null, Str, Array,
    PlusPlus, MinusMinus, Arrow, FatArrow,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub typ: TokenType,
    pub value: String,
}

impl Token {
    pub fn new(typ: TokenType, value: impl Into<String>) -> Self {
        Token { typ, value: value.into() }
    }
}

// ============================================================
// COMPLEX  (used by runtime)
// ============================================================

#[derive(Debug, Clone)]
pub struct Complex {
    pub real: f64,
    pub imag: f64,
}

impl Complex {
    pub fn new(r: f64, i: f64) -> Self { Self { real: r, imag: i } }
    pub fn to_display(&self) -> String {
        let real_part = if self.real == 0.0 { String::new() } else { self.real.to_string() };
        // Bugfix: this used to just concatenate the real part with
        // `format!("{}i", self.imag)` for any imaginary part other than
        // exactly +-1, so e.g. Complex{real:3, imag:2} printed as "32i"
        // instead of "3+2i" -- indistinguishable from thirty-two i's worth
        // of imaginary part. Now a positive imaginary part gets an explicit
        // '+' whenever there's a real part in front of it to separate from.
        let imag_part = if self.imag == 0.0 {
            String::new()
        } else if self.imag == 1.0 {
            if real_part.is_empty() { "i".to_string() } else { "+i".to_string() }
        } else if self.imag == -1.0 {
            "-i".to_string()
        } else if self.imag > 0.0 {
            if real_part.is_empty() { format!("{}i", self.imag) } else { format!("+{}i", self.imag) }
        } else {
            format!("{}i", self.imag)
        };
        if real_part.is_empty() && imag_part.is_empty() { "0".to_string() } else { format!("{}{}", real_part, imag_part) }
    }
    pub fn powc(&self, other: Complex) -> Complex {
        // z^w = exp(w * ln(z))
        let lnr = (self.real * self.real + self.imag * self.imag).sqrt().ln();
        let th = self.imag.atan2(self.real);
        let new_r = lnr * other.real - th * other.imag;
        let new_i = lnr * other.imag + th * other.real;
        let er = new_r.exp();
        Complex::new(er * new_i.cos(), er * new_i.sin())
    }
    pub fn sqrt(&self) -> Complex {
        let m = (self.real * self.real + self.imag * self.imag).sqrt();
        let sr = ((m + self.real) / 2.0).sqrt();
        let si = if self.imag < 0.0 { -((m - self.real) / 2.0).sqrt() } else { ((m - self.real) / 2.0).sqrt() };
        Complex::new(sr, si)
    }
}

// ============================================================
// RUNTIME VALUES
// ============================================================

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Bool(bool),
    Float(f64),
    Str(String),
    Comp(Complex),
    Null,
    Object(Rc<RefCell<PJObject>>),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<rustc_hash::FxHashMap<String, Value>>>),
    Task(Rc<RefCell<TaskState>>),
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    Foreign(runtime_bridge::Remote),
    /// An enum constant, e.g. `Color.RED`. Holds (enum type name, variant name).
    Enum(String, String),
}

// ============================================================
// ASYNC TASKS
// ============================================================
//
// PayJar's interpreter is a single-threaded tree walker whose values
// (Rc<RefCell<..>>) are not `Send`, so true OS-thread concurrency isn't
// available. Instead, `async func` calls are lazy: calling one doesn't run
// the body — it captures the call and returns a `Task` handle immediately.
// The body only actually runs the first time the task is `await`ed (or
// never, if it's never awaited), and the result is cached so awaiting the
// same task again just returns the cached value instead of re-running it.
#[derive(Debug, Clone)]
pub enum TaskState {
    Pending {
        func: AstNode,
        args: Vec<Value>,
        self_obj: Option<Rc<RefCell<PJObject>>>,
    },
    Ready(Value),
}

/// Build a not-yet-run Task value for a call to an `async func`.
/// Java-style visibility check: is the code currently executing (identified
/// by its `self_obj`, i.e. which object's method is running, if any) allowed
/// to reach a `private` member of `target_class`? True if we're running
/// inside a method of that same class (any instance, not just the same
/// object — matching how `private` works between instances in Java).
fn same_class(self_obj: &Option<Rc<RefCell<PJObject>>>, target_class: &str) -> bool {
    self_obj.as_ref().map(|so| so.borrow().class_name == target_class).unwrap_or(false)
}

pub fn make_pending_task(func: AstNode, args: Vec<Value>, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    Value::Task(Rc::new(RefCell::new(TaskState::Pending { func, args, self_obj })))
}

/// `await` semantics: running a pending task's body (once, caching the
/// result) and returning its value. Awaiting a plain (non-task) value is
/// simply the identity function, matching how `await` behaves on
/// already-resolved values in most languages.
pub fn resolve_task(env: &mut Env, v: Value) -> Value {
    let task_rc = match v {
        Value::Task(ref t) => Rc::clone(t),
        _ => return v,
    };

    if let TaskState::Ready(ref ready) = *task_rc.borrow() {
        return ready.clone();
    }

    // Take the pending call out of the task before running it, so the
    // borrow doesn't stay held (and re-entrant/self-referential awaits on
    // this exact task can't deadlock on the RefCell).
    let taken = std::mem::replace(&mut *task_rc.borrow_mut(), TaskState::Ready(Value::Null));
    let (func, args, self_obj) = match taken {
        TaskState::Pending { func, args, self_obj } => (func, args, self_obj),
        TaskState::Ready(ready) => { *task_rc.borrow_mut() = TaskState::Ready(ready.clone()); return ready; }
    };

    let result = call_func_with_vals(env, &func, args, self_obj);
    *task_rc.borrow_mut() = TaskState::Ready(result.clone());
    result
}

impl Value {
    pub fn as_int(&self) -> i64 {
        match self {
            Value::Int(i)    => *i,
            Value::Bool(b) => if *b { 1 } else { 0 },
            Value::Float(f)  => *f as i64,
            Value::Comp(c)   =>  c.real as i64,
            _=>0,
        }
    }
    pub fn as_float(&self) -> f64 {
        match self {
            Value::Int(i)   => *i as f64,
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            Value::Float(f) => *f,
            Value::Comp(c)  => c.real,
            _=>0.0,
        }
    }
    pub fn as_complex(&self) -> Complex {
        match self {
            Value::Int(i)    => Complex::new(*i as f64, 0.0),
            Value::Bool(b) => Complex::new(if *b { 1.0 } else { 0.0 }, 0.0),
            Value::Float(f)  => Complex::new(*f, 0.0),
            Value::Comp(c)   => Complex::new(c.real, c.imag),
            Value::List(a)   => {
             let vals = a.borrow();
             let len = vals.len();
             if len!=2{
              Complex::new(0.0,0.0) 
             }
             else {
              Complex::new(vals[0].as_float(),vals[1].as_float())
             }
            }
            _=>Complex::new(0.0,0.0),
        }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null      => false,
            Value::Int(i)    => *i != 0,
            Value::Bool(b) => *b,
            Value::Float(f)  => *f != 0.0,
            Value::Str(s)    => !s.is_empty(),
            Value::Comp(c)   => c.real!=0.0||c.imag!=0.0,
            // Bugfix: objects/lists/maps/tasks used to fall through to the
            // wildcard below and were always falsy, so `if (someObject)` or
            // `if (someList)` could never be true even for non-empty values.
            Value::Object(_) => true,
            Value::List(_)   => true,
            Value::Map(_)    => true,
            Value::Task(_)   => true,
            Value::Enum(_, _) => true,
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            Value::Foreign(_) => true,
        }
    }
    pub fn to_string_repr(&self) -> String {
        let _depth = sdk::enter_depth();
        sdk::tick();
        match self {
            Value::Int(i)    => i.to_string(),
            Value::Bool(b) => b.to_string(),
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            Value::Foreign(r) => r.display(),
            Value::Float(f)  => {
                if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", *f as i64) }
                else { format!("{}", f) }
            }
            Value::Str(s)    => s.clone(),
            Value::Null      => "Null".to_string(),
            // Bugfix: Comp had no arm here and silently fell through to the
            // wildcard as an empty string, so printing/toStr()-ing a complex
            // number produced nothing at all.
            Value::Comp(c)   => c.to_display(),
            Value::Task(_)   => "<task>".to_string(),
            Value::Enum(enum_name, variant) => format!("{}.{}", enum_name, variant),
            Value::Object(o) => format!("<{} object>", o.borrow().class_name),
            Value::List(l)   => {
                let items: Vec<String> = l.borrow().iter().map(|v| {
                    if let Value::Str(s) = v { format!("'{}'", s) }
                    else { v.to_string_repr() }
                }).collect();
                format!("[{}]", items.join(", "))
            }
            Value::Map(m) => {
                let b = m.borrow();
                let mut pairs: Vec<String> = b.iter()
                    .map(|(k, v)| format!("'{}': {}", k, if let Value::Str(s) = v { format!("'{}'", s) } else { v.to_string_repr() }))
                    .collect();
                pairs.sort();
                format!("{{{}}}", pairs.join(", "))
            }
        }
    }
    pub fn print(&self) {
        let _depth = sdk::enter_depth();
        sdk::tick();
        match self {
            Value::Int(i)   => pj_print!("{}", i),
            Value::Bool(b) => pj_print!("{}", b),
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            Value::Foreign(r) => pj_print!("{}", r.display()),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.abs() < 1e15 { pj_print!("{}", *f as i64); }
                else { pj_print!("{}", f); }
            }
            Value::Str(s)    => pj_print!("{}", s),
            Value::Null      => pj_print!("null"),
            // Bugfix: Comp fell through to the wildcard and printed nothing.
            Value::Comp(c)   => pj_print!("{}", c.to_display()),
            Value::Task(_)   => pj_print!("<task>"),
            Value::Enum(enum_name, variant) => pj_print!("{}.{}", enum_name, variant),
            Value::Object(o) => pj_print!("<{} object>", o.borrow().class_name),
            Value::List(l)   => {
                pj_print!("[");
                let items = l.borrow();
                for (i, v) in items.iter().enumerate() {
                    if i > 0 { pj_print!(", "); }
                    if let Value::Str(s) = v { pj_print!("'{}'", s); } else { v.print(); }
                }
                pj_print!("]");
            }
            Value::Map(m) => {
                let b = m.borrow();
                let mut pairs: Vec<String> = b.iter()
                    .map(|(k, v)| format!("'{}': {}", k, if let Value::Str(s) = v { format!("'{}'", s) } else { v.to_string_repr() }))
                    .collect();
                pairs.sort();
                pj_print!("{{{}}}", pairs.join(", "));
            }
        }
    }
    pub fn perror(&self) {
        let _depth = sdk::enter_depth();
        sdk::tick();
        match self {
            Value::Int(i)   => pj_eprint!("{}", i),
            Value::Bool(b) => pj_eprint!("{}", b),
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            Value::Foreign(r) => pj_eprint!("{}", r.display()),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.abs() < 1e15 { pj_eprint!("{}", *f as i64); }
                else { pj_eprint!("{}", f); }
            }
            Value::Str(s)    => pj_eprint!("{}", s),
            Value::Null      => pj_eprint!("null"),
            // Bugfix: Comp fell through to the wildcard and printed nothing.
            Value::Comp(c)   => pj_eprint!("{}", c.to_display()),
            Value::Task(_)   => pj_eprint!("<task>"),
            Value::Enum(enum_name, variant) => pj_eprint!("{}.{}", enum_name, variant),
            Value::Object(o) => pj_eprint!("<{} object>", o.borrow().class_name),
            Value::List(l)   => {
                pj_eprint!("[");
                let items = l.borrow();
                for (i, v) in items.iter().enumerate() {
                    if i > 0 { pj_eprint!(", "); }
                    if let Value::Str(s) = v { pj_eprint!("'{}'", s); } else { v.perror(); }
                }
                pj_eprint!("]");
            }
            Value::Map(m) => {
                let b = m.borrow();
                let mut pairs: Vec<String> = b.iter()
                    .map(|(k, v)| format!("'{}': {}", k, if let Value::Str(s) = v { format!("'{}'", s) } else { v.to_string_repr() }))
                    .collect();
                pairs.sort();
                pj_eprint!("{{{}}}", pairs.join(", "));
            }
        }
    }
}

// ============================================================
// OBJECT / FIELD
// ============================================================

#[derive(Debug, Clone)]
pub struct PJField {
    pub name: String,
    pub val: Value,
    pub is_const: bool,
    pub is_private: bool,
}

#[derive(Debug, Clone)]
pub struct PJObject {
    pub class_name: String,
    pub fields: Vec<PJField>,
    pub class_def: AstNode,
}

impl PJObject {
    pub fn find_field(&self, name: &str) -> Option<&PJField> {
        self.fields.iter().find(|f| f.name == name)
    }
    pub fn find_field_mut(&mut self, name: &str) -> Option<&mut PJField> {
        self.fields.iter_mut().find(|f| f.name == name)
    }
    pub fn find_method(&self, name: &str) -> Option<&AstNode> {
        self.class_def.methods.iter().find(|m| m.name.as_deref() == Some(name))
    }
}

// ============================================================
// SCOPE
// ============================================================

#[derive(Debug, Clone)]
pub struct VarEntry {
    pub val: Value,
    pub is_const: bool,
}

#[derive(Debug)]
pub struct Scope {
    vars: HashMap<String, VarEntry>,
    parent: Option<Rc<RefCell<Scope>>>,
}

impl Scope {
    pub fn new(parent: Option<Rc<RefCell<Scope>>>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Scope { vars: HashMap::default(), parent }))
    }
    pub fn set_declare(scope: &Rc<RefCell<Scope>>, name: &str, val: Value, is_const: bool) {
        let mut s = scope.borrow_mut();
        // Bugfix: redeclaring a variable in the same scope used to be a
        // fatal error that killed the whole process. That's especially bad
        // in the interactive CLI, where re-running a `let` line (extremely
        // common when experimenting) would silently end the entire session
        // and lose every variable saved so far. A const can't be
        // re-bound, but an ordinary variable is now simply updated in place.
        if let Some(existing) = s.vars.get(name) {
            if existing.is_const {
                pj_eprintln!("Runtime Error: Cannot redeclare const '{}'", name);
                return;
            }
        }
        s.vars.insert(name.to_string(), VarEntry { val, is_const });
    }
    pub fn set_assign(scope: &Rc<RefCell<Scope>>, name: &str, val: Value) {
        let mut cur = Rc::clone(scope);
        loop {
            {
                let mut s = cur.borrow_mut();
                if let Some(entry) = s.vars.get_mut(name) {
                    if entry.is_const {
                        pj_eprintln!("Runtime Error: Cannot assign to const '{}'", name);
                        return;
                    }
                    entry.val = val;
                    return;
                }
            }
            let parent = cur.borrow().parent.as_ref().map(Rc::clone);
            match parent {
                Some(p) => cur = p,
                None => {
                    // Bugfix: this used to process::exit(1), which meant a
                    // single typo anywhere would kill the whole CLI session.
                    pj_eprintln!("Runtime Error: Assignment to undefined variable '{}'", name);
                    return;
                }
            }
        }
    }
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    pub fn lookup(scope: &Rc<RefCell<Scope>>, name: &str) -> Option<Value> {
        let mut current = Some(Rc::clone(scope));
        while let Some(scope) = current {
            let frame = scope.borrow();
            if let Some(entry) = frame.vars.get(name) { return Some(entry.val.clone()); }
            current = frame.parent.clone();
        }
        None
    }
    pub fn get(scope: &Rc<RefCell<Scope>>, name: &str) -> Value {
        let mut cur = Rc::clone(scope);
        loop {
            {
                let s = cur.borrow();
                if let Some(entry) = s.vars.get(name) { return entry.val.clone(); }
            }
            let parent = cur.borrow().parent.as_ref().map(Rc::clone);
            match parent {
                Some(p) => cur = p,
                None => {
                    // Bugfix: this used to process::exit(1); see set_assign above.
                    pj_eprintln!("Runtime Error: Undefined variable '{}'", name);
                    return Value::Null;
                }
            }
        }
    }
    /// Return all variable names visible from this scope, including parent scopes.
    /// Names are deduplicated (child bindings shadow parent bindings) and sorted.
    pub fn visible_names(scope: &Rc<RefCell<Scope>>) -> Vec<String> {
        let mut names = std::collections::HashSet::new();
        let mut cur = Some(Rc::clone(scope));
        while let Some(current) = cur {
            let s = current.borrow();
            names.extend(s.vars.keys().cloned());
            cur = s.parent.as_ref().map(Rc::clone);
        }
        let mut names: Vec<String> = names.into_iter().collect();
        names.sort();
        names
    }
}

// ============================================================
// ENV / INTERPRETER STATE
// ============================================================

pub struct Env {
    pub package_root: PathBuf,
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    bridge: runtime_bridge::BridgeManager,
    pub funcs: HashMap<String, AstNode>,
    pub classes: HashMap<String, AstNode>,
    /// Enum type name -> ordered list of variant names.
    pub enums: HashMap<String, Vec<String>>,
    pub scope: Rc<RefCell<Scope>>,
}

impl Env {
    pub fn new() -> Self {
        let mut env = Env {
            #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
            package_root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            #[cfg(not(all(feature = "native-host", not(target_family = "wasm"))))]
            package_root: PathBuf::from("."),
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            bridge: runtime_bridge::BridgeManager::default(),
            funcs: HashMap::default(),
            classes: HashMap::default(),
            enums: HashMap::default(),
            scope: Scope::new(None),
        };
        register_builtin_modules(&mut env);
        env
    }
}

// ============================================================
// CATCHABLE RUNTIME ERRORS
// ============================================================
//
// `try { } except (e) { }` is implemented on top of Rust's own unwinding:
// a runtime error calls `runtime_error(...)`, which panics carrying the
// message as its payload. A `Try` node runs its body inside
// `std::panic::catch_unwind`; if nothing panicked, control continues
// normally, and if something did, the message is bound to the `except`
// variable and the except block runs instead. Nothing escapes the
// process anymore except an error that reaches the top of the whole
// program with no enclosing `try` -- at that point `run_catching` (see
// the RUN section) catches it once more, prints it exactly like the old
// pj_eprintln!+exit did, and exits with status 1, so scripts with no
// try/except at all behave exactly as before.
//
// This relies on unwinding actually happening, so the release profile's
// `panic = "abort"` (see Cargo.toml) must not be used -- see the comment
// there.

static PANIC_HOOK_INIT: std::sync::Once = std::sync::Once::new();

/// Rust's default panic hook prints a "thread panicked at ..." + backtrace
/// notice to stderr for every panic, including ones we're about to catch
/// and handle ourselves via `try`/`except`. That default output would be
/// confusing noise for a caught, handled error, so it's replaced once (per
/// process) with a no-op hook. Uncaught errors are still printed -- just by
/// us, in our own "Runtime Error: ..." style, at the point they're caught
/// at the top level (see `run_catching`).
pub fn install_cli_panic_hook() {
    PANIC_HOOK_INIT.call_once(|| {
        std::panic::set_hook(Box::new(|_info| {}));
    });
}

/// Raises a catchable runtime error: unwinds up to the nearest enclosing
/// `try` block (or, if there is none, all the way out of the program).
/// This replaces the old pattern of `pj_eprintln!(...); process::exit(1);`,
/// which killed the whole process immediately and could never be caught.
pub fn runtime_error(msg: String) -> ! {
    std::panic::resume_unwind(Box::new(sdk::LanguageError(msg)));
}

/// Recovers the `String` passed to `runtime_error` out of a caught panic's
/// payload. Falls back to a generic message for panics that didn't
/// originate from `runtime_error` (e.g. a genuine interpreter bug), so
/// `except` still gets *something* sensible to work with either way.
fn panic_payload_to_string(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(error) = payload.downcast_ref::<sdk::LanguageError>() {
        error.0.clone()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else {
        "Runtime Error: an unknown internal error occurred".to_string()
    }
}

fn create_builtin_module(name: &str) -> Rc<RefCell<PJObject>> {
    let mut class_def = AstNode::new(NodeType::ClassDef);
    class_def.name = Some(name.to_string());
    Rc::new(RefCell::new(PJObject {
        class_name: name.to_string(),
        fields: Vec::new(),
        class_def,
    }))
}

/// Every builtin module name recognized as a bare identifier (e.g. `math`,
/// `cmath.sqrt(...)`) and as a valid target of `import`. Kept as a single
/// list so the three places that need to agree on it (module registration,
/// and the two import-whitelist checks below) can't drift apart the way
/// they had: `cmath`, `json`, `os`, `sys`, `time`, `base64`, and `hash` were
/// all dispatchable in eval_builtin_module_method but never registered as
/// accessible identifiers here, so e.g. `cmath.sqrt(...)` or `time.now()`
/// always failed with "Undefined variable" before ever reaching the
/// dispatch logic -- those modules were completely unreachable.
const BUILTIN_MODULE_NAMES: &[&str] = &[
    "math", "cmath", "io", "sqlite3", "sqllite3", "random", "regex", "gui",
    "net", "os","system", "time", "json", "base64", "hash",
];

fn register_builtin_modules(env: &mut Env) {
    for name in BUILTIN_MODULE_NAMES {
        let obj = create_builtin_module(name);
        Scope::set_declare(&env.scope, name, Value::Object(obj), false);
    }
}

// ============================================================
// SIGNAL (return value propagation)
// ============================================================

enum Signal {
    None,
    Return(Value),
    Break,
    Continue,
}

// ============================================================
// FUNCTION CALL
// ============================================================

pub fn call_func_with_vals(
    env: &mut Env,
    func_def: &AstNode,
    arg_vals: Vec<Value>,
    self_obj: Option<Rc<RefCell<PJObject>>>,
) -> Value {
    let _depth = sdk::enter_depth();
    sdk::tick();
    let saved_scope = Rc::clone(&env.scope);
    env.scope = Scope::new(Some(Rc::clone(&saved_scope)));

    let mut param_offset = 0;
    if func_def.is_method() && func_def.params.first().map(String::as_str) == Some("self") {
        if let Some(ref obj) = self_obj {
            Scope::set_declare(&env.scope, "self", Value::Object(Rc::clone(obj)), false);
        }
        param_offset = 1;
    }

    let expected = func_def.params.len() - param_offset;
    if expected != arg_vals.len() {
        runtime_error(format!("Runtime Error: Function '{}' expected {} args but got {}",
            func_def.name.as_deref().unwrap_or("?"), expected, arg_vals.len()));
    }
    for (i, v) in arg_vals.into_iter().enumerate() {
        Scope::set_declare(&env.scope, &func_def.params[i + param_offset], v, false);
    }

    let body = func_def.body.clone();
    let mut ret = Value::Null;
    for stmt in &body {
        match visit_stmt(env, stmt, self_obj.clone()) {
            Signal::Return(v) => { ret = v; break; }
            Signal::Break | Signal::Continue => {
                runtime_error(format!("Runtime Error: 'break'/'continue' used outside of a loop"));
            }
            Signal::None => {}
        }
    }
    env.scope = saved_scope;
    ret
}

/// Runs a `Try` node's `body`, catching any `runtime_error`/`throw` that
/// escapes it (from anywhere in its dynamic extent -- a builtin, a nested
/// call, a deeply-nested method -- not just its own top-level statements)
/// and routing it to the `except` block instead of letting it kill the
/// process. `finally`, if present, always runs last, whether the try body
/// finished normally, threw, or itself contained a `return`/`break`/
/// `continue` -- and a control-flow signal out of `finally` itself takes
/// priority over whatever the try/except part produced, matching how
/// finally works in Java/JS/Python.
fn visit_try(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Signal {
    let outcome = match run_scoped_block(env, &node.body, self_obj.clone(), None) {
        Ok(signal) => Ok(signal),
        Err(payload) => {
            if let Some(error) = payload.downcast_ref::<sdk::LanguageError>() {
                let binding = node.name.as_deref().map(|name| (name, Value::Str(error.0.clone())));
                run_scoped_block(env, &node.else_body, self_obj.clone(), binding)
            } else {
                std::panic::resume_unwind(payload)
            }
        }
    };
    // A handler may itself raise a language exception. Finally must still run.
    // Host aborts and internal panics, however, must never be swallowed.
    let outcome = match outcome {
        Err(payload) if !payload.is::<sdk::LanguageError>() => std::panic::resume_unwind(payload),
        other => other,
    };
    if !node.finally_body.is_empty() {
        match run_scoped_block(env, &node.finally_body, self_obj, None) {
            Ok(Signal::None) => {}
            Ok(signal) => return signal,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }
    match outcome {
        Ok(signal) => signal,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

fn run_scoped_block(
    env: &mut Env,
    body: &[AstNode],
    self_obj: Option<Rc<RefCell<PJObject>>>,
    binding: Option<(&str, Value)>,
) -> std::thread::Result<Signal> {
    let outer = Rc::clone(&env.scope);
    env.scope = Scope::new(Some(Rc::clone(&outer)));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some((name, value)) = binding {
            Scope::set_declare(&env.scope, name, value, false);
        }
        for stmt in body {
            let signal = visit_stmt(env, stmt, self_obj.clone());
            if !matches!(signal, Signal::None) { return signal; }
        }
        Signal::None
    }));
    env.scope = outer;
    result
}

// Match declared types without coercion. Typed list patterns check all elements
// recursively; the interpreter's existing depth and step limits apply.
fn value_matches_declared_type(value: &Value, expected: &str) -> bool {
    let _depth = sdk::enter_depth();
    sdk::tick();
    if let Some(element_type) = expected.strip_suffix('*') {
        return match value {
            Value::List(items) => items.borrow().iter().all(|item| value_matches_declared_type(item, element_type)),
            _ => false,
        };
    }
    match expected {
        "Int" => matches!(value, Value::Int(_)),
        "Float" => matches!(value, Value::Float(_)),
        "Str" | "String" => matches!(value, Value::Str(_)),
        "Bool" => matches!(value, Value::Bool(_) | Value::Int(0) | Value::Int(1)),
        "Null" => matches!(value, Value::Null),
        "Complex" => matches!(value, Value::Comp(_)),
        "Array" => matches!(value, Value::List(_) | Value::Map(_)),
        "Task" => matches!(value, Value::Task(_)),
        name => match value {
            Value::Enum(enum_name, _) => enum_name == name,
            Value::Object(object) => {
                let object = object.borrow();
                if let Some((base, arguments)) = name.split_once('<') {
                    base == object.class_name && !object.class_def.params.is_empty()
                        && arguments.strip_suffix('>') == Some(object.class_def.params.join(",").as_str())
                } else {
                    object.class_name == name
                }
            },
            _ => false,
        },
    }
}

// Replace whole type identifiers, not substrings (e.g. T in Task).
fn substitute_class_type(ty: &str, parameters: &[String], arguments: &[String]) -> String {
    let mut result = String::new();
    let mut start = 0;
    for (index, ch) in ty.char_indices() {
        if !ch.is_alphanumeric() && ch != '_' {
            let word = &ty[start..index];
            result.push_str(parameters.iter().position(|p| p == word)
                .map_or(word, |i| arguments[i].as_str()));
            result.push(ch);
            start = index + ch.len_utf8();
        }
    }
    let word = &ty[start..];
    result.push_str(parameters.iter().position(|p| p == word)
        .map_or(word, |i| arguments[i].as_str()));
    result
}

// None means the condition failed; Some(None) means an ordinary if matched;
// Some(Some(...)) means a typed conditional binding matched.
fn evaluate_if_condition<'a>(
    env: &mut Env,
    condition: &'a AstNode,
    self_obj: Option<Rc<RefCell<PJObject>>>,
) -> Option<Option<(&'a str, Value)>> {
    if condition.typ == NodeType::IfLet {
        let value = eval(env, condition.expr.as_deref().unwrap(), self_obj);
        if value_matches_declared_type(&value, &condition.var_type) {
            Some(Some((condition.name.as_deref().unwrap(), value)))
        } else {
            None
        }
    } else if eval(env, condition, self_obj).truthy() {
        Some(None)
    } else {
        None
    }
}

// Preserve existing unscoped ordinary if behavior, but create and restore
// a lexical scope for an if-let binding even when the branch throws/returns.
fn run_if_branch(
    env: &mut Env,
    body: &[AstNode],
    self_obj: Option<Rc<RefCell<PJObject>>>,
    binding: Option<(&str, Value)>,
) -> Signal {
    if binding.is_some() {
        return match run_scoped_block(env, body, self_obj, binding) {
            Ok(signal) => signal,
            Err(payload) => std::panic::resume_unwind(payload),
        };
    }
    for stmt in body {
        let signal = visit_stmt(env, stmt, self_obj.clone());
        if !matches!(signal, Signal::None) { return signal; }
    }
    Signal::None
}

// Format values for language-level print statements. Objects may opt in to a
// public zero-argument fmt() method; keep the fallback representation for
// objects without one and bound recursive container formatting.
fn format_print_value(env: &mut Env, value: &Value, depth: usize) -> String {
    if depth >= 64 { return value.to_string_repr(); }
    match value {
        Value::Object(object) => {
            let (class_name, formatter) = {
                let borrowed = object.borrow();
                (borrowed.class_name.clone(),
                 borrowed.find_method("fmt").filter(|method| !method.is_private()).cloned())
            };
            if let Some(method) = formatter {
                match call_func_with_vals(env, &method, Vec::new(), Some(Rc::clone(object))) {
                    Value::Str(text) => text,
                    other => other.to_string_repr(),
                }
            } else {
                format!("<{} object>", class_name)
            }
        }
        Value::List(list) => {
            let values = list.borrow().clone();
            let items = values.iter().map(|item| match item {
                Value::Str(text) => format!("'{}'", text),
                other => format_print_value(env, other, depth + 1),
            }).collect::<Vec<_>>();
            format!("[{}]", items.join(", "))
        }
        Value::Map(map) => {
            let mut entries = map.borrow().iter()
                .map(|(key, item)| (key.clone(), item.clone()))
                .collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let pairs = entries.iter().map(|(key, item)| {
                let rendered = match item {
                    Value::Str(text) => format!("'{}'", text),
                    other => format_print_value(env, other, depth + 1),
                };
                format!("'{}': {}", key, rendered)
            }).collect::<Vec<_>>();
            format!("{{{}}}", pairs.join(", "))
        }
        Value::Str(text) => text.clone(),
        Value::Null => "null".to_string(),
        other => other.to_string_repr(),
    }
}

// ============================================================
// STATEMENT VISITOR
// ============================================================

fn visit_stmt// ============================================================
// STATEMENT VISITOR
// ============================================================

fn visit_stmt(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Signal {
    let _depth = sdk::enter_depth();
    sdk::tick();
    match node.typ {
        NodeType::Print => {
            let v = eval(env, node.expr.as_ref().unwrap(), self_obj);
            pj_println!("{}", format_print_value(env, &v, 0));
            Signal::None
        }
        NodeType::Perror => {
            let v = eval(env, node.expr.as_ref().unwrap(), self_obj);
            pj_eprint!("{}", format_print_value(env, &v, 0));
            Signal::None
        }
        NodeType::VarDecl => {
            let initializer = node.expr.as_ref().unwrap();
            let v = eval(env, initializer, self_obj);
            if (initializer.typ == NodeType::Match || node.var_type.contains('<'))
                && !value_matches_declared_type(&v, &node.var_type) {
                let subject = if initializer.typ == NodeType::Match { "match result" } else { "initializer" };
                runtime_error(format!("TypeError: {subject} does not match declared type '{}' for '{}'", node.var_type, node.name.as_deref().unwrap()));
            }
            Scope::set_declare(&env.scope, node.name.as_deref().unwrap(), v, node.is_const());
            Signal::None
        }
        NodeType::Assign => {
            let v = eval(env, node.expr.as_ref().unwrap(), self_obj);
            if node.var_type.contains('<') && !value_matches_declared_type(&v, &node.var_type) {
                runtime_error(format!("TypeError: assignment does not match declared type '{}' for '{}'", node.var_type, node.name.as_deref().unwrap()));
            }
            Scope::set_assign(&env.scope, node.name.as_deref().unwrap(), v);
            Signal::None
        }
        NodeType::Return => {
            let v = eval(env, node.expr.as_ref().unwrap(), self_obj);
            Signal::Return(v)
        }
        NodeType::FuncDef => {
            env.funcs.insert(node.name.clone().unwrap(), node.clone());
            Signal::None
        }
        NodeType::ClassDef => {
            env.classes.insert(node.name.clone().unwrap(), node.clone());
            Signal::None
        }
        NodeType::EnumDef => {
            env.enums.insert(node.name.clone().unwrap(), node.params.clone());
            Signal::None
        }
        NodeType::Try => visit_try(env, node, self_obj),
        NodeType::Throw => {
            eval(env, node, self_obj);
            Signal::None
        }
        NodeType::Match => {
            let arm = evaluator::select_match_arm(env, node, self_obj.clone());
            if let Some(result) = arm.expr.as_deref() {
                eval(env, result, self_obj);
                Signal::None
            } else {
                match run_scoped_block(env, &arm.body, self_obj, None) {
                    Ok(signal) => signal,
                    Err(payload) => std::panic::resume_unwind(payload),
                }
            }
        }
        NodeType::If => {
            if let Some(binding) = evaluate_if_condition(env, node.expr.as_deref().unwrap(), self_obj.clone()) {
                return run_if_branch(env, &node.body, self_obj, binding);
            }
            for (condition, body) in node.else_if_conds.iter().zip(&node.else_if_bodies) {
                if let Some(binding) = evaluate_if_condition(env, condition, self_obj.clone()) {
                    return run_if_branch(env, body, self_obj, binding);
                }
            }
            run_if_branch(env, &node.else_body, self_obj, None)
        }
        NodeType::While => {
            let outer = Rc::clone(&env.scope);
            'while_loop: loop {
                let cond = eval(env, node.expr.as_ref().unwrap(), self_obj.clone());
                if !cond.truthy() { break; }
                env.scope = Scope::new(Some(Rc::clone(&outer)));
                for stmt in &node.body {
                    match visit_stmt(env, stmt, self_obj.clone()) {
                        Signal::Return(v) => { env.scope = Rc::clone(&outer); return Signal::Return(v); }
                        Signal::Break    => { env.scope = Rc::clone(&outer); break 'while_loop; }
                        Signal::Continue => { env.scope = Rc::clone(&outer); continue 'while_loop; }
                        Signal::None     => {}
                    }
                }
                env.scope = Rc::clone(&outer);
            }
            Signal::None
        }
        NodeType::For => {
            if node.is_method() {
                let iter = eval(env, node.object.as_ref().unwrap(), self_obj.clone());
                let items: Box<dyn Iterator<Item=Value>> = match iter {
                    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
                    Value::Foreign(r) => r.iter(),
                    Value::List(ref l) => Box::new(l.borrow().clone().into_iter()),
                    _ => { runtime_error(format!("Runtime Error: for-in requires a list")); }
                };
                'for_in: for item in items {
                    sdk::tick();
                    let saved = Rc::clone(&env.scope);
                    env.scope = Scope::new(Some(Rc::clone(&saved)));
                    Scope::set_declare(&env.scope, node.name.as_deref().unwrap(), item, false);
                    for stmt in &node.body {
                        match visit_stmt(env, stmt, self_obj.clone()) {
                            Signal::Return(v) => { env.scope = saved; return Signal::Return(v); }
                            Signal::Break     => { env.scope = saved; break 'for_in; }
                            Signal::Continue  => { env.scope = saved; continue 'for_in; }
                            Signal::None      => {}
                        }
                    }
                    env.scope = saved;
                }
            } else {
                let saved = Rc::clone(&env.scope);
                env.scope = Scope::new(Some(Rc::clone(&saved)));
                let init_val = eval(env, node.left.as_ref().unwrap(), self_obj.clone());
                Scope::set_declare(&env.scope, node.name.as_deref().unwrap(), init_val, false);
                'for_c: loop {
                    let cond = eval(env, node.expr.as_ref().unwrap(), self_obj.clone());
                    if !cond.truthy() { break; }
                    let body_saved = Rc::clone(&env.scope);
                    env.scope = Scope::new(Some(Rc::clone(&body_saved)));
                    let mut do_continue = false;
                    for stmt in &node.body {
                        match visit_stmt(env, stmt, self_obj.clone()) {
                            Signal::Return(v) => {
                                env.scope = Rc::clone(&saved); return Signal::Return(v);
                            }
                            Signal::Break    => {
                                env.scope = Rc::clone(&saved); break 'for_c;
                            }
                            Signal::Continue => { do_continue = true; break; }
                            Signal::None     => {}
                        }
                    }
                    env.scope = body_saved;
                    // Always run the post-step, even on continue
                    visit_stmt(env, node.right.as_ref().unwrap(), self_obj.clone());
                    if !do_continue {
                        // normal iteration — post-step already ran above
                    }
                }
                env.scope = saved;
            }
            Signal::None
        }
        NodeType::MemberAssign => {
            let obj_val = eval(env, node.object.as_ref().unwrap(), self_obj.clone());
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            if let Value::Foreign(ref remote) = obj_val {
                let value = eval(env, node.expr.as_ref().unwrap(), self_obj);
                remote.set(node.name.as_deref().unwrap(), &value);
                return Signal::None;
            }
            if let Value::Object(ref obj_rc) = obj_val {
                let caller = self_obj.clone();
                let new_val = eval(env, node.expr.as_ref().unwrap(), self_obj);
                let name = node.name.as_deref().unwrap();

                // Check visibility/existence with a short-lived immutable
                // borrow first, and let it fully drop before taking the
                // mutable borrow below -- `obj_rc` and `caller` can be the
                // very same object (e.g. inside `self.field = ...`), and
                // same_class() also needs to borrow it, so overlapping the
                // two would panic with "already mutably borrowed".
                let (class_name, is_private_field, field_exists) = {
                    let obj = obj_rc.borrow();
                    let class_name = obj.class_name.clone();
                    match obj.find_field(name) {
                        Some(f) => (class_name, f.is_private, true),
                        None => (class_name, false, false),
                    }
                };
                if !field_exists {
                    runtime_error(format!("Runtime Error: Field '{}' not found on '{}'", name, class_name));
                }
                if is_private_field && !same_class(&caller, &class_name) {
                    runtime_error(format!("Runtime Error: Field '{}' is private on '{}' and cannot be assigned from here",
                        name, class_name));
                }

                {
                    let obj = obj_rc.borrow();
                    if !obj.class_def.params.is_empty() {
                        if let Some(field) = obj.class_def.fields.iter().find(|f| f.name.as_deref() == Some(name)) {
                            if !value_matches_declared_type(&new_val, &field.var_type) {
                                runtime_error(format!("TypeError: field '{name}' expects '{}'", field.var_type));
                            }
                        }
                    }
                }
                let mut obj = obj_rc.borrow_mut();
                if let Some(f) = obj.find_field_mut(name) {
                    if f.is_const {
                        runtime_error(format!("Runtime Error: Cannot assign to const field '{}'", name));
                    }
                    f.val = new_val;
                }
            } else {
                runtime_error(format!("Runtime Error: Member assignment on non-object"));
            }
            Signal::None
        }
        NodeType::IndexAssign => {
            let lst = eval(env, node.object.as_ref().unwrap(), self_obj.clone());
            let idx = eval(env, node.left.as_ref().unwrap(), self_obj.clone());
            let newval = eval(env, node.expr.as_ref().unwrap(), self_obj);
            match lst {
                #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
                Value::Foreign(r) => r.index_set(&idx, &newval),
                Value::List(ref l) => {
                    let mut items = l.borrow_mut();
                    let i = idx.as_int() as usize;
                    if i >= items.len() { runtime_error(format!("Runtime Error: List index out of range")); }
                    items[i] = newval;
                }
                Value::Map(ref m) => {
                    let key = idx.to_string_repr();
                    m.borrow_mut().insert(key, newval);
                }
                _ => { runtime_error(format!("Runtime Error: Cannot index-assign on non-list/map")); }
            }
            Signal::None
        }
        NodeType::Break    => Signal::Break,
        NodeType::Continue => Signal::Continue,
        NodeType::Import  => Signal::None,
        NodeType::FieldDecl => Signal::None,
        _ => { eval(env, node, self_obj); Signal::None }
    }
}

// ============================================================
// EXPRESSION EVALUATOR
// ============================================================

mod evaluator;
pub use evaluator::eval;

// ============================================================
// RUN
// ============================================================

fn run(env: &mut Env, program: &AstNode) {
    for stmt in &program.body {
        if stmt.typ == NodeType::FuncDef {
            env.funcs.insert(stmt.name.clone().unwrap(), stmt.clone());
        } else if stmt.typ == NodeType::ClassDef {
            env.classes.insert(stmt.name.clone().unwrap(), stmt.clone());
        } else if stmt.typ == NodeType::EnumDef {
            env.enums.insert(stmt.name.clone().unwrap(), stmt.params.clone());
        }
    }
    for stmt in &program.body {
        if stmt.typ != NodeType::FuncDef && stmt.typ != NodeType::ClassDef && stmt.typ != NodeType::EnumDef {
            if let Signal::Return(_) = visit_stmt(env, stmt, None) { break; }
        }
    }
}

/// Runs `program`, catching any runtime error that escapes every `try` in
/// the user's own code (i.e. one with no enclosing `try` at all). Returns
/// `Err(message)` in that case instead of letting the panic take the whole
/// process down uncontrolled, so callers can decide what "uncaught" should
/// mean for them: a script run from the command line still exits(1) just
/// like before `try`/`except` existed (see `interpret_file`), while the
/// interactive CLI can print the error and simply keep prompting instead of
/// dying on the first mistyped line (see `interpret_repl`).
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
fn run_catching(env: &mut Env, program: &AstNode) -> Result<(), String> {
    let saved_scope = Rc::clone(&env.scope);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(env, program)));
    if let Err(payload) = result {
        env.scope = saved_scope;
        return Err(panic_payload_to_string(payload));
    }
    Ok(())
}

// Color only native terminal diagnostics, never caught exception payloads
// or structured SDK errors. FORCE_COLOR enables ANSI for redirected streams.
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
fn print_uncaught_error(message: &str) {
    use std::io::IsTerminal;
    let force = std::env::var("FORCE_COLOR").is_ok_and(|value| !value.is_empty() && value != "0");
    if std::env::var_os("NO_COLOR").is_none() && (force || std::io::stderr().is_terminal()) {
        pj_eprintln!("\x1b[31m{}\x1b[0m", message);
    } else {
        pj_eprintln!("{}", message);
    }
}

// ============================================================
// PACKAGE SYSTEM
// ============================================================

mod workspace;

fn detect_package(tokens: &[Token]) -> Option<String> {
    if tokens.len() >= 3
        && tokens[0].typ == TokenType::Package
        && tokens[2].typ == TokenType::Semicolon
    {
        Some(tokens[1].value.clone())
    } else {
        None
    }
}

fn collect_imports(tokens: &[Token]) -> Vec<(String, Option<String>)> {
    let mut imports = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].typ == TokenType::Identifier && tokens[i].value == "from" {
            if i + 3 < tokens.len()
                && tokens[i + 2].typ == TokenType::Import
                && tokens[i + 3].typ == TokenType::Multiply
            {
                let pkg = tokens[i + 1].value.clone();
                imports.push((pkg, None));
                i += 4;
                if i < tokens.len() && tokens[i].typ == TokenType::Semicolon { i += 1; }
                continue;
            }
        }
        if tokens[i].typ == TokenType::Import {
            i += 1;
            if i < tokens.len() {
                let dotted = tokens[i].typ == TokenType::Identifier;
                let mut pkg = tokens[i].value.clone();
                i += 1;
                while dotted && i + 1 < tokens.len() && tokens[i].typ == TokenType::Dot
                    && tokens[i+1].typ == TokenType::Identifier {
                    pkg.push('.');
                    pkg.push_str(&tokens[i+1].value);
                    i += 2;
                }
                let alias = if i < tokens.len() && tokens[i].typ == TokenType::As {
                    i += 1;
                    let Some(token) = tokens.get(i) else { break; };
                    if token.typ == TokenType::Eof { break; }
                    i += 1;
                    Some(token.value.clone())
                } else { None };
                // skip the trailing semicolon
                if i < tokens.len() && tokens[i].typ == TokenType::Semicolon { i += 1; }
                imports.push((pkg, alias));
            }
        } else { i += 1; }
    }
    imports
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
fn load_package_file(env: &mut Env, path: &str, debug: bool, target_pkg: &str) {
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => { if debug { pj_println!("[import] Skipping '{}' (cannot open)", path); } return; }
    };
    let tokens = tokenize(&src);
    // Resolve any builtin imports declared at the top of the package file.
    for (pkg_name, alias) in collect_imports(&tokens) {
        if BUILTIN_MODULE_NAMES.contains(&pkg_name.as_str()) {
            if let Err(message) = load_folder_package(env, &pkg_name, alias.as_deref(), debug) {
                pj_eprintln!("Import Error: {message}");
                return;
            }
        } else {
            pj_eprintln!("Import Error: package files may only import built-in modules, not '{}'", pkg_name);
            process::exit(1);
        }
    }
    let pkg_name = match detect_package(&tokens) {
        Some(p) => p,
        None => { if debug { pj_println!("[import] Skipping '{}' (no package declaration)", path); } return; }
    };
    if pkg_name != target_pkg {
        if debug { pj_println!("[import] Skipping '{}' (package '{}' != target '{}')", path, pkg_name, target_pkg); }
        return;
    }
    if debug { pj_println!("[import] Loading package '{}' from '{}'", pkg_name, path); }
    let mut parser = Parser::new(tokens);
    let pkg_ast = parser.parse_package_file();
    for node in &pkg_ast.body {
        if node.typ == NodeType::FuncDef {
            env.funcs.insert(node.name.clone().unwrap(), node.clone());
        } else if node.typ == NodeType::ClassDef {
            env.classes.insert(node.name.clone().unwrap(), node.clone());
        }
    }
}

fn load_builtin_package(env: &mut Env, pkg_name: &str, alias: Option<&str>, debug: bool) -> bool {
    if BUILTIN_MODULE_NAMES.contains(&pkg_name) {
        if let Some(alias_name) = alias {
            let obj_val = Scope::get(&env.scope, pkg_name);
            if alias_name != pkg_name {
                Scope::set_declare(&env.scope, alias_name, obj_val, false);
            }
            if debug { pj_println!("[import] Builtin module '{}' aliased as '{}'", pkg_name, alias_name); }
        } else if debug {
            pj_println!("[import] Builtin module '{}' loaded flat", pkg_name);
        }
        return true;
    }

    false
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
fn load_folder_package(env: &mut Env, pkg_name: &str, alias: Option<&str>, debug: bool) -> Result<(), String> {
    sdk::deny_if_embedded("native package import");
    load_folder_package_recursive(env, pkg_name, alias, debug, &mut Vec::new())
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
fn load_folder_package_recursive(env: &mut Env, pkg_name: &str, alias: Option<&str>, debug: bool, stack: &mut Vec<String>) -> Result<(), String> {
    // Quoted runtime-qualified imports already parse as a single name.
    // Dispatch them before local/builtin resolution, without changing ordinary imports.
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    if let Some((_, name)) = pkg_name.split_once(':') {
        let value = env.bridge.import(&env.package_root, pkg_name)?;
        let binding = alias.unwrap_or_else(|| name.rsplit('.').next().unwrap_or(name));
        Scope::set_declare(&env.scope, binding, value, false);
        return Ok(());
    }
    if load_builtin_package(env, pkg_name, alias, debug) { return Ok(()); }

    // Package names must be plain identifiers: no path traversal.
    if !pkg_name.split('.').all(|segment| !segment.is_empty() && segment.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')) {
        return Err(format!("invalid package name '{pkg_name}'"));
    }
    if stack.len() >= 64 || stack.iter().any(|name| name == pkg_name) {
        return Err(format!("circular import or depth limit: {} -> {}", stack.join(" -> "), pkg_name));
    }
    let init_path = match package_manager::package_init_path(&env.package_root, pkg_name) {
        Ok(path) => path,
        Err(native_error) => {
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            {
                if pkg_name.contains('.') || package_manager::foreign_fallback_allowed(&native_error) {
                    let value = env.bridge.import(&env.package_root, pkg_name)
                        .map_err(|error| format!("{native_error}; {error}"))?;
                    Scope::set_declare(&env.scope, alias.unwrap_or_else(|| pkg_name.rsplit('.').next().unwrap_or(pkg_name)), value, false);
                    return Ok(());
                }
            }
            return Err(native_error);
        }
    };
    let init_path = init_path.display().to_string();
    let src = fs::read_to_string(&init_path).map_err(|err| format!("cannot read '{}' for package '{}': {}", init_path, pkg_name, err))?;
    let tokens = tokenize(&src);
    match detect_package(&tokens) {
        Some(ref p) if p == pkg_name => {}
        Some(ref p) => {
            return Err(format!("'{}' declares package '{}' but expected '{}'", init_path, p, pkg_name));
        }
        None => {
            return Err(format!("'{}' has no package declaration", init_path));
        }
    }
    if debug { pj_println!("[import] Loading package '{}' from '{}'", pkg_name, init_path); }
    let dependencies = collect_imports(&tokens);
    let pkg_ast = Parser::new(tokens).parse_workspace_library();
    stack.push(pkg_name.to_owned());
    for (name, alias) in dependencies {
        load_folder_package_recursive(env, &name, alias.as_deref(), debug, stack)?;
    }
    stack.pop();

    match alias {
        None => {
            for node in &pkg_ast.body {
                if node.typ == NodeType::FuncDef {
                    env.funcs.insert(node.name.clone().unwrap(), node.clone());
                } else if node.typ == NodeType::ClassDef {
                    env.classes.insert(node.name.clone().unwrap(), node.clone());
                }
            }
        }
        Some(alias_name) => {
            let mut synthetic_class = AstNode::new(NodeType::ClassDef);
            synthetic_class.name = Some(pkg_name.to_string());
            for node in &pkg_ast.body {
                if node.typ == NodeType::FuncDef {
                    env.funcs.insert(node.name.clone().unwrap(), node.clone());
                    let mut method = node.clone();
                    method.set_is_method(false);
                    synthetic_class.methods.push(method);
                } else if node.typ == NodeType::ClassDef {
                    env.classes.insert(node.name.clone().unwrap(), node.clone());
                }
            }
            let ns_obj = Rc::new(RefCell::new(PJObject {
                class_name: pkg_name.to_string(),
                fields: Vec::new(),
                class_def: synthetic_class,
            }));
            Scope::set_declare(&env.scope, alias_name, Value::Object(ns_obj), false);
        }
    }
    Ok(())
}

// ============================================================
// PUBLIC API
// ============================================================

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn interpret_file(path: &str, debug: bool) {
    let root = package_manager::project_root_for_script(std::path::Path::new(path));
    interpret_project_file(path, debug, &root);
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn sync_project_dependencies(root: &std::path::Path) -> Result<(), String> {
    package_manager::sync_config_dependencies(root)
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn check_project_imports(path: &std::path::Path, root: &std::path::Path) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let tokens = tokenize(&source);
    let mut env = Env::new();
    env.package_root = root.to_path_buf();
    for (name, alias) in collect_imports(&tokens) { load_folder_package(&mut env, &name, alias.as_deref(), false)?; }
    Ok(())
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn check_project_file(path: &std::path::Path, library: bool) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let tokens = tokenize(&source);
    if library { Parser::new(tokens).parse_workspace_library(); }
    else { Parser::new(tokens).parse_program(); }
    Ok(())
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn interpret_project_file(path: &str, debug: bool, root: &std::path::Path) {
    let src = fs::read_to_string(path).unwrap_or_else(|_| {
        pj_eprintln!("Error: Cannot open file '{}'", path); process::exit(1);
    });
    let tokens = tokenize(&src);
    if let Some(pkg) = detect_package(&tokens) {
        pj_eprintln!("Error: '{}' is a package file (package {}) and cannot be run directly.", path, pkg); process::exit(1);
    }
    if debug {
        pj_println!("=== TOKENS ===");
        for (i, t) in tokens.iter().enumerate() { pj_println!("  [{}] type={:?} value={}", i, t.typ, t.value); }
        pj_println!("==============");
    }
    let imports = collect_imports(&tokens);
    let prog = Parser::new(tokens).parse_program();
    let mut env = Env::new();
    env.package_root = root.to_path_buf();
    if let Err(message) = package_manager::sync_config_dependencies(&env.package_root) {
        pj_eprintln!("Dependency Error: {}", message);
        process::exit(1);
    }
    for (pkg_name, alias) in &imports {
        if let Err(message) = load_folder_package(&mut env, pkg_name, alias.as_deref(), debug) {
            pj_eprintln!("Import Error: {message}");
            drop(env);
            process::exit(1);
        }
    }
    if debug { pj_println!("=== Parse OK ==="); }
    if let Err(msg) = run_catching(&mut env, &prog) {
        print_uncaught_error(&msg);
        drop(env);
        process::exit(1);
    }
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn interpret(code: &str, debug: bool) {
    let tokens = tokenize(code);
    if let Some(pkg) = detect_package(&tokens) {
        pj_eprintln!("Error: code is a package file (package {}) and cannot be run directly.", pkg); process::exit(1);
    }
    if debug {
        pj_println!("=== TOKENS ===");
        for (i, t) in tokens.iter().enumerate() { pj_println!("  [{}] type={:?} value={}", i, t.typ, t.value); }
        pj_println!("==============");
    }
    let imports = collect_imports(&tokens);
    let mut env = Env::new();
    if let Err(message) = package_manager::sync_config_dependencies(&env.package_root) {
        pj_eprintln!("Dependency Error: {}", message);
        process::exit(1);
    }
    for (pkg_name, alias) in &imports {
        if let Err(message) = load_folder_package(&mut env, pkg_name, alias.as_deref(), debug) {
            pj_eprintln!("Import Error: {message}");
            drop(env);
            process::exit(1);
        }
    }
    let mut parser = Parser::new(tokens);
    let prog = parser.parse_program();
    if debug { pj_println!("=== Parse OK ==="); }
    if let Err(msg) = run_catching(&mut env, &prog) {
        print_uncaught_error(&msg);
        drop(env);
        process::exit(1);
    }
}

/// Like `interpret`, but runs against an existing `Env` instead of creating
/// a fresh one, so variables, functions, and classes declared in one call
/// are still there for the next one. This is what makes the interactive
/// CLI able to "save" variables between lines: the caller keeps one `Env`
/// alive for the whole session and passes it to every line/block typed in.
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn interpret_repl(env: &mut Env, code: &str, debug: bool) {
    let tokens = tokenize(code);
    if let Some(pkg) = detect_package(&tokens) {
        pj_eprintln!("Error: code is a package file (package {}) and cannot be run directly.", pkg);
        return;
    }
    if debug {
        pj_println!("=== TOKENS ===");
        for (i, t) in tokens.iter().enumerate() { pj_println!("  [{}] type={:?} value={}", i, t.typ, t.value); }
        pj_println!("==============");
    }
    let imports = collect_imports(&tokens);
    if let Err(message) = package_manager::sync_config_dependencies(&env.package_root) {
        pj_eprintln!("Dependency Error: {}", message);
        return;
    }
    for (pkg_name, alias) in &imports {
        if let Err(message) = load_folder_package(env, pkg_name, alias.as_deref(), debug) {
            pj_eprintln!("Import Error: {message}");
            return;
        }
    }
    let mut parser = Parser::new(tokens);
    let prog = parser.parse_program();
    if debug { pj_println!("=== Parse OK ==="); }
    // Bugfix: this used to call `run` directly, so any runtime error typed
    // into the interactive CLI (dividing by zero, a typo'd variable, ...)
    // would process::exit(1) the *entire session* -- every variable typed
    // so far, gone, over one mistake. Now the error is caught, printed, and
    // the CLI just keeps prompting, exactly like a real REPL should.
    if let Err(msg) = run_catching(env, &prog) {
        print_uncaught_error(&msg);
    }
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub fn autorun(debug: bool, skip: &str) {
    let skips: Vec<&str> = skip.trim_matches(|c| c == '[' || c == ']').split(',').collect();
    let entries = fs::read_dir(".").unwrap_or_else(|_| {
        pj_eprintln!("Error: cannot open current directory"); process::exit(1);
    });
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if skips.contains(&name.as_str()) { continue; }
        if name.ends_with(".pj") { interpret_file(&name, debug); }
    }
}

pub fn print_usage_pjc() {
    pj_println!("PJC — Payjar project toolchain");
    pj_println!("  run [--bin NAME] [--release]   Run a configured executable");
    pj_println!("  check [--bin NAME]             Parse targets and resolve imports");
    pj_println!("  build [--bin NAME] [--release] Build portable workspace bundles");
    pj_println!("  test [--test NAME]             Execute configured test programs");
    pj_println!("  clean                         Remove generated workspace bundles");
    pj_println!("  init [NAME] [--bin|--lib]      Initialize current directory");
    pj_println!("  new NAME [--bin|--lib]         Create a project");
    pj_println!("  cli                           Interactive REPL");
    pj_println!("  version                       Print version");
    pj_println!("  help                          Show help");
}


#[cfg(test)]
mod dir_scope_tests {
    use super::{Scope, Value};

    #[test]
    fn visible_names_include_parent_scope_and_are_sorted() {
        let parent = Scope::new(None);
        Scope::set_declare(&parent, "zebra", Value::Int(1), false);
        Scope::set_declare(&parent, "shared", Value::Int(2), false);
        let child = Scope::new(Some(parent));
        Scope::set_declare(&child, "alpha", Value::Int(3), false);
        Scope::set_declare(&child, "shared", Value::Int(4), false);

        assert_eq!(
            Scope::visible_names(&child),
            vec!["alpha".to_string(), "shared".to_string(), "zebra".to_string()]
        );
    }
}
