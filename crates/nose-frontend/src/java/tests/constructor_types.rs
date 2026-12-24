//! Which class and which overload a constructor call proves.

use super::*;

#[test]
fn anonymous_class_does_not_prove_the_class_that_it_extends() {
    let proofs = |src: &str| {
        let interner = Interner::new();
        let il = lower(FileId(0), "T.java", src.as_bytes(), &interner).expect("lower");
        let is_identity = |record: &&nose_il::EvidenceRecord| {
            matches!(
                record.kind,
                EvidenceKind::Symbol(SymbolEvidenceKind::ImportedBinding { .. })
            )
        };
        il.evidence.iter().filter(is_identity).count()
    };
    let source = |created: &str| {
        format!("import java.util.*; class V {{}} class T {{ Object f(int a) {{ return new {created}; }} }}")
    };
    assert_eq!(proofs(&source("V(a)")), 1);
    assert_eq!(proofs(&source("V(a) { int size() { return 1; } }")), 0);

    // The initializer block fills the list, so this is no empty collection.
    let paths = call_callee_paths(&source("ArrayList<Integer>() {{ add(1); }}"));
    assert!(!paths.iter().any(|path| path == "ArrayList"), "{paths:?}");
}

#[test]
fn argument_types_follow_scopes() {
    let callee = |class_body: &str| {
        let source = format!("class V {{}} class T {{ {class_body} }}");
        let mut paths = call_callee_paths(&source);
        paths.retain(|path| path.contains("\\new"));
        paths
    };
    for (class_body, types) in [
        (
            "Object f(String s, int n) { return new V(s, 1, n); }",
            "(String,_,int)",
        ),
        ("Object f(String... s) { return new V(s); }", "(String [ ])"),
        ("Object f(int n) { return new V(n + 1); }", ""),
        ("Object f(int n) { var s = n; return new V(s); }", ""),
        (
            "Long s; Object f(String s) { return new V(this.s); }",
            "(Long)",
        ),
        (
            "Object f(String s) { return new V(s); } Long s;",
            "(String)",
        ),
        ("Object f() { return new V(s); } Long s;", "(Long)"),
        (
            "Object f() { { String s = g(); } Long s = h(); return new V(s); }",
            "(Long)",
        ),
        (
            "Object f(Object o) { for (Long s : o) { return new V(s); } }",
            "(Long)",
        ),
        (
            "Object f(Object o) { try { g(); } catch (E | F s) { return new V(s); } }",
            "(E | F)",
        ),
        (
            "Object f(Object o) { if (o instanceof Long s) { return new V(s); } }",
            "(Long)",
        ),
        ("Object f() { return (Long s) -> new V(s); }", "(Long)"),
        ("Long s; Object f() { return s -> new V(s); }", ""),
        (
            "Long s; Object f() { g(s -> 1); return new V(s); }",
            "(Long)",
        ),
        ("Long s; Object f() { var s = g(); return new V(s); }", ""),
    ] {
        assert_eq!(
            callee(class_body),
            [format!(".V\\new{types}")],
            "{class_body}"
        );
    }
}
