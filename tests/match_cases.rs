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
