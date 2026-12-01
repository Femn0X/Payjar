use payjar::{Payjar, PayjarConfig, PayjarErrorKind};

#[test]
fn runs_real_example_and_captures_output() {
    let mut engine = Payjar::new();
    let result = engine.run(include_str!("../examples/hello.pj")).unwrap();
    assert_eq!(result.stdout, "Hello, Payjar!\nWelcome to the Payjar IDE\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn persistent_state_is_isolated_and_resettable() {
    let mut engine = Payjar::new();
    engine.run_statements("let x:Int = 40;").unwrap();
    assert_eq!(engine.run_statements("x = x + 2; println(x);").unwrap().stdout, "42\n");
    let mut other = Payjar::new();
    other.run_statements("let x:Int = 5;").unwrap();
    assert_eq!(other.run_statements("println(x);").unwrap().stdout, "5\n");
    assert_eq!(engine.run_statements("println(x);").unwrap().stdout, "42\n");
    engine.reset();
    assert!(!engine.run_statements("println(x);").unwrap().stderr.is_empty());
}

#[test]
fn frontend_and_builtin_failures_do_not_exit_host() {
    let mut engine = Payjar::new();
    assert_eq!(engine.run("#").unwrap_err().kind, PayjarErrorKind::Lex);
    assert_eq!(engine.run("println(1);").unwrap_err().kind, PayjarErrorKind::Parse);
    let error = engine.run_statements("println(42); sqrt(-1);").unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    assert_eq!(error.output.stdout, "42\n");
    assert_eq!(engine.run_statements("exit(7);").unwrap_err().kind, PayjarErrorKind::ExitRequested(7));
    assert_eq!(engine.run_statements("println(9);").unwrap().stdout, "9\n");
}

#[test]
fn restricted_host_operations_fail_explicitly() {
    let mut engine = Payjar::new();
    for code in ["readFile(\"missing\");", "os.getcwd();", "random.randint(1, 2);", "readln(\"input\");"] {
        assert_eq!(engine.run_statements(code).unwrap_err().kind, PayjarErrorKind::Unsupported, "{code}");
    }
    assert_eq!(engine.run("import Missing; public class main(@self) {}").unwrap_err().kind, PayjarErrorKind::Unsupported);
    assert_eq!(engine.run("import urllib.parse as urls; public class main(@self) {}").unwrap_err().kind, PayjarErrorKind::Unsupported);
    assert_eq!(engine.run("import pygame; public class main(@self) {}").unwrap_err().kind, PayjarErrorKind::Unsupported);
}

#[test]
fn debug_and_file_execution() {
    let mut engine = Payjar::with_config(PayjarConfig::new().debug(true));
    assert!(engine.config().debug_enabled());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/hello.pj");
    assert!(engine.run_file(path).unwrap().stderr.contains("=== Parse OK ==="));
    assert_eq!(Payjar::version(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn nested_failure_restores_scope_and_preserves_output() {
    let mut engine = Payjar::new();
    engine.run_statements("let x:Int = 42; func broken() -> Null { let local:Int = 9; throw \"boom\"; }").unwrap();
    let error = engine.run_statements("broken();").unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    assert_eq!(error.message, "boom");
    assert_eq!(engine.run_statements("println(x);").unwrap().stdout, "42\n");
    assert!(!engine.run_statements("println(local);").unwrap().stderr.is_empty());
}

#[test]
fn fragment_boundary_and_diagnostics_are_precise() {
    let mut engine = Payjar::new();
    assert_eq!(engine.run_statements("}").unwrap_err().kind, PayjarErrorKind::Parse);
    let error = engine.run_statements("sqrt(-1);").unwrap_err();
    assert_eq!(error.message, "math.sqrt: arg>=0");
    assert_eq!(error.output.stderr, "math.sqrt: arg>=0\n");
    assert_eq!(engine.run_statements("println(9223372036854775808);").unwrap_err().kind, PayjarErrorKind::Parse);
}

#[test]
fn boundary_integer_arithmetic_does_not_wrap() {
    let mut engine = Payjar::new();
    let output = engine.run_statements(r#"
        let low:Int = -9223372036854775807 - 1;
        println(typeOf(abs(low)));
        println(typeOf(-low));
        println(low % -1);
        println(typeOf(pow(2, 63)));
        println(typeOf(math.lcm(9223372036854775807, 2)));
        println(typeOf(math.floor(low, -1)));
    "#).unwrap();
    assert_eq!(output.stdout, "float\nfloat\n0\nfloat\nfloat\nfloat\n");
}

#[test]
fn many_pass_tokens_do_not_recurse() {
    let mut engine = Payjar::new();
    let code = format!("{}println(1);", "pass ".repeat(100_000));
    assert_eq!(engine.run_statements(&code).unwrap().stdout, "1\n");
}

#[test]
fn language_throw_is_catchable() {
    let mut engine = Payjar::new();
    let output = engine.run_statements(r#"try { throw "boom"; } except (e) { println(e); } finally { println("done"); }"#).unwrap();
    assert_eq!(output.stdout, "boom\ndone\n");
}

#[test]
fn configured_input_is_per_run_and_captured() {
    let config = PayjarConfig::new().input("hello\n42\n");
    let mut engine = Payjar::with_config(config);
    let code = r#"let name:String = readln("name: "); let number:Int = readi("number: "); println(name); println(number);"#;
    for _ in 0..2 {
        assert_eq!(engine.run_statements(code).unwrap().stdout, "name: number: hello\n42\n");
    }
}

#[test]
fn malformed_literals_report_frontend_errors() {
    let mut engine = Payjar::new();
    for source in ["/* unfinished", "\"unfinished", "`unfinished", "§\"unfinished"] {
        assert_eq!(engine.run_statements(source).unwrap_err().kind, PayjarErrorKind::Lex);
    }
    assert_eq!(engine.run_statements("println(`value: ${x`);").unwrap_err().kind, PayjarErrorKind::Parse);
    assert_eq!(engine.run_statements("let/* separator */x:Int = 2; println(x);").unwrap().stdout, "2\n");
}

#[test]
fn invalid_builtin_arguments_and_list_indices_are_errors() {
    let mut engine = Payjar::new();
    let error = engine.run_statements("math.clamp(1, 3, 2);").unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    engine.run_statements("let items:Int* = [1, 2];").unwrap();
    let error = engine.run_statements("items.pop(99);").unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    assert_eq!(engine.run_statements("println(items);").unwrap().stdout, "[1, 2]\n");
}

#[test]
fn large_integer_comparisons_keep_full_precision() {
    let mut engine = Payjar::new();
    let result = engine.run_statements("let a:Int = 9007199254740992; let b:Int = 9007199254740993; println(a < b); println(b > a);").unwrap();
    assert_eq!(result.stdout, "1\n1\n");
}

#[test]
fn json_pretty_option_and_recursive_values() {
    let mut engine = Payjar::new();
    let result = engine.run_statements("let items:Int* = [1, 2]; println(json.stringify(items, 1));").unwrap();
    assert_eq!(result.stdout, "[\n  1,\n  2\n]\n");
    engine.run_statements("items.append(items);").unwrap();
    let error = engine.run_statements("json.stringify(items);").unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    assert!(error.message.contains("nesting limit"));
    engine.run_statements("items.pop();").unwrap();
    assert_eq!(engine.run_statements("println(json.stringify(items));").unwrap().stdout, "[1,2]\n");
}

#[test]
fn finally_runs_when_exception_handler_throws() {
    let mut engine = Payjar::new();
    let result = engine.run_statements(r#"
        try {
            try { throw "first"; }
            except (inner) { throw "second"; }
            finally { println("inner finally"); }
        } except (outer) { println(outer); }
        finally { println("outer finally"); }
    "#).unwrap();
    assert_eq!(result.stdout, "inner finally\nsecond\nouter finally\n");
    assert_eq!(engine.run_statements("println(42);").unwrap().stdout, "42\n");
}

#[test]
fn guest_exception_handler_does_not_swallow_exit_or_host_denials() {
    let mut engine = Payjar::new();
    for (statement, kind) in [("exit(7);", PayjarErrorKind::ExitRequested(7)), ("readFile(\"missing\");", PayjarErrorKind::Unsupported)] {
        let program = format!("try {{ {statement} }} except (error) {{ println(error); }}");
        assert_eq!(engine.run_statements(&program).unwrap_err().kind, kind);
    }
}

#[test]
fn integer_sum_and_byte_encoding_validate_boundaries() {
    let mut engine = Payjar::new();
    let result = engine.run_statements("println(math.sum(9007199254740993, 1)); println(typeOf(math.sum(9223372036854775807, 1)));").unwrap();
    assert_eq!(result.stdout, "9007199254740994\nfloat\n");
    let error = engine.run_statements("base64.encodeBytes([256]);").unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    assert_eq!(engine.run_statements("println(base64.encodeBytes([65]));").unwrap().stdout, "QQ==\n");
}

#[test]
fn virtual_workspace_resolves_relative_and_folder_packages() {
    let files = std::collections::BTreeMap::from([
        ("main.pj".into(), r#"import "lib/helper.pj"; import calc as c; public class main(@self) { println(double(21)); println(c.square(6)); }"#.into()),
        ("lib/helper.pj".into(), r#"import "../shared/value.pj"; func double(n:Int) -> Int { return n * factor(); }"#.into()),
        ("shared/value.pj".into(), "func factor() -> Int { return 2; }".into()),
        ("calc/init.pj".into(), "package calc; func square(n:Int) -> Int { return n*n; }".into()),
    ]);
    let mut engine = Payjar::new();
    assert_eq!(engine.run_workspace("main.pj", &files).unwrap().stdout, "42\n36\n");
    assert_eq!(engine.run("import calc; public class main(@self) {}").unwrap_err().kind, PayjarErrorKind::Unsupported);
}

#[test]
fn virtual_workspace_rejects_missing_cycles_and_root_escape() {
    use std::collections::BTreeMap;
    let mut engine = Payjar::new();
    for (request, diagnostic) in [("missing.pj", "cannot find"), ("../outside.pj", "escapes"), ("other.pj", "circular")] {
        let files = BTreeMap::from([
            ("main.pj".into(), format!("import \"{request}\"; public class main(@self) {{ println(1); }}")),
            ("other.pj".into(), "import \"main.pj\"; func f() -> Int { return 1; }".into()),
        ]);
        let error = engine.run_workspace("main.pj", &files).unwrap_err();
        assert_eq!(error.kind, PayjarErrorKind::Unsupported);
        assert!(error.message.contains(diagnostic), "{}", error.message);
        assert!(error.output.stdout.is_empty());
    }
    assert_eq!(engine.run_statements("println(42);").unwrap().stdout, "42\n");
}

#[test]
fn explicit_host_packages_are_isolated_and_revocable() {
    use payjar::HostPackages;
    let mut engine = Payjar::new();
    let mut packages = HostPackages::default();
    packages.register("Demo", "double", |args| {
        let n = args.first().and_then(serde_json::Value::as_i64).ok_or("expected integer")?;
        Ok(serde_json::json!(n.checked_mul(2).ok_or("overflow")?))
    }).unwrap();
    let code = r#"println(hostCall("Demo", "double", [21]));"#;
    assert_eq!(engine.run_statements(code).unwrap_err().kind, PayjarErrorKind::Unsupported);
    engine.set_host_packages(packages);
    assert_eq!(engine.run_statements(code).unwrap().stdout, "42\n");
    assert_eq!(Payjar::new().run_statements(code).unwrap_err().kind, PayjarErrorKind::Unsupported);
    assert_eq!(engine.run_statements(r#"hostCall("Demo", "double", ["bad"]);"#).unwrap_err().kind, PayjarErrorKind::Runtime);
    engine.set_host_packages(HostPackages::default());
    assert_eq!(engine.run_statements(code).unwrap_err().kind, PayjarErrorKind::Unsupported);
}

#[test]
fn cooperative_limits_stop_loops_and_reset_each_run() {
    let mut engine = Payjar::with_config(PayjarConfig::new().step_limit(Some(100)));
    let err = engine.run_statements("println(7); while (1) {}").unwrap_err();
    assert_eq!(err.kind, PayjarErrorKind::Runtime);
    assert!(err.message.contains("step budget"));
    assert_eq!(err.output.stdout, "7\n");
    let err = engine.run_statements("println(range(1000000000));").unwrap_err();
    assert!(err.message.contains("step budget"));
    assert_eq!(engine.run_statements("println(42);").unwrap().stdout, "42\n");
}

#[test]
fn nested_syntax_recursive_calls_and_cyclic_display_are_bounded() {
    let mut engine = Payjar::new();
    let nested = format!("println({}1{});", "(".repeat(200), ")".repeat(200));
    assert!(engine.run_statements(&nested).unwrap_err().message.contains("nesting depth"));
    let chain = format!("println(1{});", "+1".repeat(200));
    assert!(engine.run_statements(&chain).unwrap_err().message.contains("expression chain"));
    let recursive = "func again() -> Int { return again(); } println(again());";
    assert!(engine.run_statements(recursive).unwrap_err().message.contains("nesting depth"));
    let err = engine.run_statements("let a:Array = []; a.append(a); println(a);").unwrap_err();
    assert!(err.message.contains("nesting depth"));
    engine.run_statements("a.pop();").unwrap();
    assert_eq!(engine.run_statements("println(42);").unwrap().stdout, "42\n");
}

#[test]
fn source_and_output_limits_report_errors() {
    let mut engine = Payjar::new();
    assert!(engine.run_statements(&" ".repeat(1024*1024+1)).unwrap_err().message.contains("source exceeds"));
    let code = format!("let s:Str = \"{}\"; println(s+s);", "x".repeat(600_000));
    let err = engine.run_statements(&code).unwrap_err();
    assert!(err.message.contains("captured output"));
    assert!(err.output.stdout.len() <= 1024*1024);
    assert_eq!(engine.run_statements("println(1);").unwrap().stdout, "1\n");
}

#[test]
fn workspace_package_identity_is_checked_even_after_path_import() {
    use std::collections::BTreeMap;
    let files = BTreeMap::from([
        ("main.pj".into(), r#"import "Demo/init.pj"; import Demo; public class main(@self) {}"#.into()),
        ("Demo/init.pj".into(), "package Wrong; func answer() -> Int { return 42; }".into()),
    ]);
    let err = Payjar::new().run_workspace("main.pj", &files).unwrap_err();
    assert_eq!(err.kind, PayjarErrorKind::Unsupported);
    assert!(err.message.contains("must declare package Demo"));
}

#[test]
fn workspace_rejects_noncanonical_keys_and_excessive_imports() {
    use std::collections::BTreeMap;
    let mut engine = Payjar::new();
    let files = BTreeMap::from([
        ("main.pj".into(), "public class main(@self) {}".into()),
        ("../outside.pj".into(), "".into()),
    ]);
    assert!(engine.run_workspace("main.pj", &files).unwrap_err().message.contains("canonical relative paths"));
    let files = BTreeMap::from([("main.pj".into(),
        format!("{} public class main(@self) {{}}", "import math; ".repeat(513)))]);
    assert!(engine.run_workspace("main.pj", &files).unwrap_err().message.contains("import count"));
}

#[test]
fn privileged_builtin_aliases_cannot_bypass_sdk_policy() {
    let mut engine = Payjar::new();
    for (module, method) in [("os", "getcwd()"), ("net", "get(\"https://example.invalid\")"),
        ("system", "exit(0)"), ("json", "readFile(\"missing\")"), ("hash", "sha256File(\"missing\")")] {
        let source = format!("import {module} as restricted; public class main(@self) {{ restricted.{method}; }}");
        assert_eq!(engine.run(&source).unwrap_err().kind, PayjarErrorKind::Unsupported, "{module}");
    }
    assert_eq!(engine.run_statements("println(42);").unwrap().stdout, "42\n");
}

#[test]
fn host_bridge_bounds_total_text_before_copying_values() {
    use payjar::HostPackages;
    let mut packages = HostPackages::default();
    packages.register("Demo", "echo", |_| Ok(serde_json::Value::String("x".repeat(8 * 1024 * 1024 + 1)))).unwrap();
    let mut engine = Payjar::new();
    engine.set_host_packages(packages);
    let err = engine.run_statements(r#"hostCall("Demo", "echo", []);"#).unwrap_err();
    assert_eq!(err.kind, PayjarErrorKind::Runtime);
    assert!(err.message.contains("text size limit"));
    assert_eq!(engine.run_statements("println(42);").unwrap().stdout, "42\n");
}
