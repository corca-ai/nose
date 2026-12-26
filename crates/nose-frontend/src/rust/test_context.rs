use super::*;

/// Read attributes from CST items, never from strings or comments inside a body.
/// Only unconditional test attributes establish test-only context here.
pub(super) fn contains(lo: &Lowering, mut node: TsNode) -> bool {
    loop {
        let mut previous = node.prev_named_sibling();
        while let Some(attribute) = previous {
            match attribute.kind() {
                "attribute_item" => {
                    if is_test_attribute(lo.text(attribute)) {
                        return true;
                    }
                }
                "line_comment" | "block_comment" => {}
                _ => break,
            }
            previous = attribute.prev_named_sibling();
        }
        if matches!(node.kind(), "source_file" | "declaration_list")
            && has_inner_test_attribute(lo, node)
        {
            return true;
        }
        let Some(parent) = node.parent() else {
            return false;
        };
        node = parent;
    }
}

fn has_inner_test_attribute(lo: &Lowering, scope: TsNode) -> bool {
    *lo.rust_test_scope_cache
        .borrow_mut()
        .entry(scope.id())
        .or_insert_with(|| {
            Lowering::named_children(scope).iter().any(|child| {
                child.kind() == "inner_attribute_item" && is_test_attribute(lo.text(*child))
            })
        })
}

fn is_test_attribute(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(
        compact.as_str(),
        "#[test]" | "#[cfg(test)]" | "#![cfg(test)]"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit<'t>(node: TsNode<'t>, each: &mut impl FnMut(TsNode<'t>)) {
        each(node);
        for child in Lowering::named_children(node) {
            visit(child, each);
        }
    }

    #[test]
    fn shared_scope_cache_matches_an_uncached_walk_at_every_node() {
        let src = "
fn plain() {}
mod late { fn a() {} mod inner { fn b() {} } #![cfg(test)] fn c() {} }
mod quoted { const S: &str = \"#![cfg(test)]\"; /* #![cfg(test)] */ fn d() {} }
mod other { #![cfg(feature = \"x\")] fn e() {} mod deep { #![cfg( test )] fn f() {} } fn g() {} }
#[cfg(test)] mod outer { fn h() {} }
impl T { fn i() {} #[test] fn j() {} }
";
        let tree = crate::lower::parse(
            crate::lower::grammar::RUST,
            || tree_sitter_rust::LANGUAGE.into(),
            src.as_bytes(),
        )
        .unwrap();
        let interner = Interner::new();
        let lowering = || Lowering::new(FileId(0), src.as_bytes(), Lang::Rust, &interner);
        let shared = lowering();
        let mut test_functions = Vec::new();
        visit(tree.root_node(), &mut |node| {
            let cached = contains(&shared, node);
            assert_eq!(cached, contains(&lowering(), node), "{node:?}");
            if cached && node.kind() == "function_item" {
                let name = node.child_by_field_name("name").unwrap();
                test_functions.push(shared.text(name));
            }
        });
        assert_eq!(test_functions, ["a", "b", "c", "f", "h", "j"]);
    }
}
