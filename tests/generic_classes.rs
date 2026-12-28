use payjar::{Payjar, PayjarErrorKind};

const BOX: &str = r#"
    public class Box<T> {
        private Val:T;
        public func init(value:T) -> Null { self.Val = value; }
        public func get() -> T { return self.Val; }
        public func set(value:T) -> Null { self.Val = value; }
    }
"#;

#[test]
fn generic_class_instances_and_private_fields() {
    let source = format!(r#"{BOX}
        public class Empty<T> {{ private Val:T; }}
        public class Pair<A,B> {{ public First:A; public Second:B; }}
        let a:Box<Int>=new Box<Int>(42);
        let b:Box<Str> = new Box<Str>("hello");
        println(a.get());
        println(b.get());
        a.set(7);
        println(a.get());
        let pair:Pair<Int,Box<Str>> = new Pair<Int,Box<Str>>();
        pair.First = 8;
        pair.Second = b;
        println(pair.First);
        if (let checked:Box<Int> == a) {{ println(checked.get()); }}
        if (let wrong:Box<Str> == a) {{ println("wrong"); }}
        let empty:Empty<Int> = new Empty<Int>();
    "#);
    let output = Payjar::new().run_statements(&source).unwrap();
    assert_eq!(output.stdout, "42\nhello\n7\n8\n7\n");
}

#[test]
fn generic_types_reject_wrong_arguments_values_and_visibility() {
    for code in [
        r#"let box:Box<Int> = new Box<Int>("wrong");"#,
        r#"let box:Box<Int> = new Box<Str>("wrong");"#,
        r#"let box:Box<Int> = new Box<Int>(1); box.set("wrong");"#,
        r#"let box:Box<Int> = new Box<Int>(1); box.Val = 2;"#,
        r#"let box:Box<Int> = new Box<Int>(1); box = new Box<Str>("wrong");"#,
        r#"let box:Box = new Box(1);"#,
        r#"let box:Box = new Box<Int,Str>(1);"#,
    ] {
        let err = Payjar::new().run_statements(&format!("{BOX}\n{code}")).unwrap_err();
        assert_eq!(err.kind, PayjarErrorKind::Runtime, "{code}: {err}");
    }
    let err = Payjar::new().run_statements("public class Bad<T,T> {}").unwrap_err();
    assert_eq!(err.kind, PayjarErrorKind::Parse);
}

#[test]
fn println_uses_public_fmt_method_for_objects() {
    let source = r#"
        public class Box<T> {
            private val:T;
            public func init(v:T) -> Null { self.val = v; }
            public func fmt() -> String {
                return `Box<${typeOf(self.val)}>=${self.val}`;
            }
        }
        let a:Box<Complex> = new Box(9+8i);
        println(a);
    "#;
    let output = Payjar::new().run_statements(source).unwrap();
    assert_eq!(output.stdout, "Box<complex>=9+8i\n");
}

#[test]
fn generic_type_arguments_are_inferred_from_the_declared_type() {
    let output = Payjar::new().run_statements(&format!(r#"{BOX}
        let box:Box<Int> = new Box(12);
        println(box.get());
    "#)).unwrap();
    assert_eq!(output.stdout, "12\n");

    let error = Payjar::new().run_statements(&format!(r#"{BOX}
        let box:Box<Int> = new Box("wrong");
    "#)).unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
}

#[test]
fn any_is_no_longer_a_wildcard_type_argument() {
    let error = Payjar::new().run_statements(&format!(r#"{BOX}
        let value:Box<Any> = new Box<Any>(1);
    "#)).unwrap_err();
    assert_eq!(error.kind, PayjarErrorKind::Runtime);
}

#[test]
fn type_of_reports_user_class_names_and_array_literals() {
    let output = Payjar::new().run_statements(r#"
        public class Point() {}
        let point:Point = new Point();
        println(typeOf(point));
        println(typeOf([]));
        println(typeOf([1, 2]));
    "#).unwrap();
    assert_eq!(output.stdout, "Point\nArray\nArray\n");
}
