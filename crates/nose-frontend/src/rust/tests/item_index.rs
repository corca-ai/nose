use super::*;

fn functions_in_test_context(src: &str) -> (Vec<String>, Vec<String>) {
    let (interner, il) = lower_rust(src);
    let functions = il.units.iter().filter(|unit| unit.kind != UnitKind::Class);
    let (tests, others): (Vec<_>, Vec<_>) =
        functions.partition(|unit| unit.origin.has_evidence(UnitEvidenceFlag::TestContext));
    let names = |units: Vec<&nose_il::Unit>| {
        let names = units.iter().filter_map(|unit| unit.name);
        names
            .map(|name| interner.resolve(name).to_string())
            .collect()
    };
    (names(tests), names(others))
}

#[test]
fn test_attributes_reach_every_function_below_them() {
    let (tests, others) = functions_in_test_context(
        r##"
fn plain() { 1 }
#[test]
// a comment between
#[ignore]
fn direct() { fn nested() { 1 } nested() }
#[cfg( test )]
struct Between;
fn after_the_struct() { 2 }
#[cfg(test)]
mod attributed { impl X { fn deep(&self) { 3 } } }
mod inner { fn before() { 4 } #![cfg(test)] fn after() { 5 } }
#[cfg(not(test))]
fn negated() { "#[test]"; 6 }
trait T { fn body(&self) { #[cfg(test)] fn statement() { 7 } } }
"##,
    );
    assert_eq!(
        tests,
        ["nested", "direct", "deep", "before", "after", "statement"]
    );
    assert_eq!(others, ["plain", "after_the_struct", "negated", "body"]);
}

#[test]
fn self_fields_take_their_type_from_the_one_struct_in_scope() {
    let (_, il) = lower_rust(
        "use tokio::runtime::Runtime;
struct One { rt: Runtime, n: u8 }
impl One { fn f(&self) { self.rt.go(1); self.n.go(1) } }
struct Twice { rt: Runtime, rt: Runtime }
impl Twice { fn f(&self) { self.rt.go(1) } }
struct Pair { rt: Runtime }
struct Pair { rt: Runtime }
impl Pair { fn f(&self) { self.rt.go(1) } }
mod other { impl One { fn f(&self) { self.rt.go(1) } } }
",
    );
    let lines: Vec<u32> = il
        .evidence
        .iter()
        .filter(|record| {
            matches!(
                record.kind,
                nose_il::EvidenceKind::Domain(DomainEvidence::Nominal { .. })
            )
        })
        .filter_map(|record| match record.anchor {
            nose_il::EvidenceAnchor::Node { span, .. } => Some(span.start_line),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [3]);
}

#[test]
fn a_test_attribute_with_nothing_after_it() {
    for source in ["fn a() {}\n#[test]", "mod a {\n#[cfg(test)]\n}\nfn a() {}"] {
        assert_eq!(unit_names(source).len(), 1);
    }
}

#[test]
fn a_width_in_a_format_can_follow_any_character() {
    let (interner, il) = lower_rust("fn a(w: usize) { println!(\"{:\u{a0}w$}\", 1); }");
    assert!(var_names(&il, &interner).contains(&"w".to_string()));
}
