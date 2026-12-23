use payjar::{Payjar, PayjarErrorKind};

#[test]
fn typed_match_initializer_checks_only_selected_value() {
    let result = Payjar::new().run_statements(r#"
        let re:Int = match 2 { 1 => sqrt(-1), 2 => 20, _ => "unused" };
        const label:String = match re { 20 => "twenty", _ => "other" };
        let xs:Int* = match re { 20 => [1, 2], _ => [] };
        println(re);
        println(label);
        println(len(xs));
    "#).unwrap();
    assert_eq!(result.stdout, "20\ntwenty\n2\n");

    for source in [
        "let re:Int = match 1 { _ => \"wrong\" };",
        "let re:Int* = match 1 { _ => [1, \"wrong\"] };",
        "const re:Float = match 1 { _ => 1 };",
    ] {
        let error = Payjar::new().run_statements(source).unwrap_err();
        assert_eq!(error.kind, PayjarErrorKind::Runtime, "{source}");
        assert!(error.message.contains("match result does not match declared type"));
    }
}

#[test]
fn if_let_supports_both_spellings_and_else_if() {
    let result = Payjar::new().run_statements(r#"
        func source() -> Int { println("once"); return 0; }
        let x:String = "outer";
        if (let x:Int == source()) {
            println(x);
            x = 5;
            println(x);
        } else { println("wrong"); }
        println(x);
        if (let x:Int = "text") { println("wrong"); }
        else if (let x:String == "text") { println(x); }
        else if (let x:UnknownType == sqrt(-1)) { println("wrong"); }
        if (let xs:Int* = [1, 2]) { println(len(xs)); }
        if (let xs:Int* = [1, "wrong"]) { println("wrong"); }
        else { println("fallback"); }
        if (0) { println("wrong"); } else { println("ordinary"); }
    "#).unwrap();
    assert_eq!(result.stdout, "once\n0\n5\nouter\ntext\n2\nfallback\nordinary\n");
}

#[test]
fn if_let_propagates_control_flow_and_restores_scope() {
    let mut engine = Payjar::new();
    let result = engine.run_statements(r#"
        func choose() -> Int {
            if (let v:Int == 7) { return v; }
            return 0;
        }
        println(choose());
        let n:Int = 0;
        while (n < 5) {
            n = n + 1;
            if (let local:Int = n) {
                if (local == 1) { continue; }
                if (local == 3) { break; }
                println(local);
            }
        }
        println(n);
    "#).unwrap();
    assert_eq!(result.stdout, "7\n2\n3\n");
    assert!(!engine.run_statements("println(local);").unwrap().stderr.is_empty());
    let error = engine.run_statements(r#"if (let hidden:Int = 42) { throw "boom"; }"#).unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
    assert!(!engine.run_statements("println(hidden);").unwrap().stderr.is_empty());
}

#[test]
fn if_let_rejects_malformed_conditions() {
    for source in [
        "if (let x == 1) {}",
        "if (let x:Int != 1) {}",
        "if (let x:Int == ) {}",
        "if (let x:Int == 1) { x = \"wrong\"; }",
    ] {
        assert_eq!(Payjar::new().run_statements(source).unwrap_err().kind, PayjarErrorKind::Parse, "{source}");
    }
}
