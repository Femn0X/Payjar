use payjar::{Payjar, PayjarErrorKind};

#[test]
fn match_values_alternatives_guards_and_lazy_arms() {
    let mut engine = Payjar::new();
    let result = engine.run_statements(r#"
        func subject() -> Int { println("subject"); return 2; }
        let label:String = match subject() {
            1 => "one",
            2 if false => "wrong",
            2 | 3 => "small",
            _ => "other",
        };
        println(label);
        println(match "0" { 0 => "wrong", "0" => "string", _ => "other" });
        println(match -2 { -2 => 42, _ => sqrt(-1) });
        println(match 1.5 { 1 => "wrong", 1.5 => "float", _ => "other" });
        println(match 99 { _ if false => "wrong", _ => "fallback" });
        println(match 0 { 0 => match 1 { 1 => 7, _ => 8 }, _ => 9 });
    "#).unwrap();
    assert_eq!(result.stdout, "subject\nsmall\nstring\n42\nfloat\nfallback\n7\n");
}

#[test]
fn match_blocks_scope_and_control_flow() {
    let mut engine = Payjar::new();
    let result = engine.run_statements(r#"
        func choose(x:Int) -> Int {
            match x { 1 => { return 7; } _ => { return 8; } }
        }
        println(choose(1));
        let n:Int = 0;
        while (n < 5) {
            n = n + 1;
            match n {
                1 => { continue; }
                3 => { break; }
                _ => { let local:Int = n; println(local); }
            }
        }
        println(n);
    "#).unwrap();
    assert_eq!(result.stdout, "7\n2\n3\n");
}

#[test]
fn match_rejects_malformed_and_non_exhaustive_arms() {
    let mut engine = Payjar::new();
    for code in [
        "match 1 {}",
        "match 1 { 1 => 2 }",
        "match 1 { _ => 2, 1 => 3 }",
        "match 1 { _ if true => 2 }",
        "match 1 { 1 -> 2, _ => 3 }",
        "match 1 { 1 => 2 _ => 3 }",
    ] {
        assert_eq!(engine.run_statements(code).unwrap_err().kind, PayjarErrorKind::Parse, "{code}");
    }
}

#[test]
fn match_accepts_direct_assignment_arms() {
    let mut engine = Payjar::new();
    let result = engine.run_statements(r#"
        let a:String = "a";
        let re:Int = -1;
        match a { "a" => re = 1, _ => re = 0, }
        println(re);
        a = "b";
        match a { "a" => re = 1, _ => re = 0 }
        println(re);
        match a { "a" => re = sqrt(-1), _ => re = 7, }
        println(re);
    "#).unwrap();
    assert_eq!(result.stdout, "1\n0\n7\n");
    for code in [
        "match 1 { 1 => re = 1 _ => re = 0 }",
        "let x:Int = match 1 { _ => re = 1 };",
        "match 1 { _ => re = \"wrong\" }",
    ] {
        // Use the same fragment for the declaration so parser type information
        // is available, even when the SDK creates a fresh parser each run.
        let source = format!("let re:Int = 0; {code}");
        assert_eq!(Payjar::new().run_statements(&source).unwrap_err().kind, PayjarErrorKind::Parse, "{code}");
    }
}

#[test]
fn throw_arms_stop_execution_and_preserve_catch_semantics() {
    for source in [
        r#"println("before"); match 1 { 1 => throw "boom", _ => 0 } println("after");"#,
        r#"println("before"); let value:Int = match 1 { 1 => throw "boom", _ => 0 }; println("after");"#,
        r#"println("before"); match 1 { 1 => { throw "boom"; } _ => 0 } println("after");"#,
    ] {
        let error = Payjar::new().run_statements(source).unwrap_err();
        assert_eq!(error.kind, PayjarErrorKind::Runtime);
        assert_eq!(error.message, "boom");
        assert_eq!(error.output.stdout, "before\n");
    }
    let result = Payjar::new().run_statements(r#"
        println(match 1 { 1 => 42, _ => throw "not reached" });
        try {
            match 1 { _ => throw "caught" }
            println("not reached");
        } except (e) { println(e); } finally { println("finally"); }
        println("after");
    "#).unwrap();
    assert_eq!(result.stdout, "42\ncaught\nfinally\nafter\n");
    assert!(result.stderr.is_empty());
}
