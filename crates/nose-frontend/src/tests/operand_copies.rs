//! Desugarings that repeat an operand must stay linear on nested source.

use super::*;
use nose_il::NodeKind;

fn lowered(path: &str, source: &str, lang: Lang) -> Il {
    let interner = Interner::new();
    lower_source(FileId(0), path, source.as_bytes(), lang, &interner).expect("lower nested source")
}

fn nested(open: &str, core: &str, close: &str, depth: usize) -> String {
    format!("{}{core}{}", open.repeat(depth), close.repeat(depth))
}

#[test]
fn nested_operand_copies_stop_doubling_the_arena() {
    let expression = |open, core, close| format!("q = {};\n", nested(open, core, close, 40));
    let java = |body: String| format!("class T {{ void f(int[] a, int q, int x) {{ {body} }} }}\n");
    let c = |body: String| format!("void f(int *a, int q, int x) {{ {body} }}\n");
    let cases = [
        ("rule.js", format!("{}\n", "-".repeat(80)), Lang::JavaScript),
        ("nullish.ts", expression("", "a", " ?? b"), Lang::TypeScript),
        (
            "assign.js",
            expression("a[", "x", "] ??= 1"),
            Lang::JavaScript,
        ),
        (
            "update.java",
            java(expression("a[", "x", "]++")),
            Lang::Java,
        ),
        (
            "compound.java",
            java(expression("a[", "x", "] += 1")),
            Lang::Java,
        ),
        ("update.c", c(expression("a[", "x", "]++")), Lang::C),
        ("compound.c", c(expression("a[", "x", "] += 1")), Lang::C),
        ("compound.rb", nested("a[", "x", "] += 1", 40), Lang::Ruby),
        (
            "compound.swift",
            nested("a[", "x", "] += 1", 40),
            Lang::Swift,
        ),
        // Unmapped operators lowered both operands and then the whole node again.
        (
            "matmul.py",
            format!("q = {}\n", nested("", "a", " @ b", 40)),
            Lang::Python,
        ),
    ];
    for (path, source, lang) in cases {
        let nodes = lowered(path, &source, lang).nodes.len();
        assert!(nodes < 400_000, "{path} lowered to {nodes} nodes");
    }
}

/// Nodes of the tree that the arena stands for: a shared subtree counts once per parent.
fn tree_size(il: &Il) -> u64 {
    let mut sizes = vec![0u64; il.nodes.len()];
    let mut stack = vec![(il.root, false)];
    while let Some((id, done)) = stack.pop() {
        let children = il.children(id);
        if done {
            let below = children.iter().map(|child| sizes[child.0 as usize]);
            sizes[id.0 as usize] = below.fold(1, u64::saturating_add);
        } else if sizes[id.0 as usize] == 0 {
            stack.push((id, true));
            stack.extend(children.iter().map(|&child| (child, false)));
        }
    }
    sizes[il.root.0 as usize]
}

#[test]
fn a_matched_value_is_not_repeated_once_per_arm_at_every_level() {
    let rust = |body: String| format!("fn q(x: i32) -> i32 {{ {body} }}\n");
    let cases = [
        (
            "if_let.rs",
            rust(nested("if let Some(a) = ", "x", " { 1 } else { 2 }", 40)),
            Lang::Rust,
        ),
        (
            "match.rs",
            rust(nested("match ", "x", " { P(a, b) => a, _ => 2 }", 40)),
            Lang::Rust,
        ),
        (
            "case.rb",
            nested("case ", "x", "; when 1, 2; 3; when 4; 5; end", 40),
            Lang::Ruby,
        ),
        (
            "switch.java",
            format!(
                "class T {{ int f(int x) {{ return {}; }} }}\n",
                nested("switch (", "x", ") { case 1, 2 -> 3; default -> 6; }", 40)
            ),
            Lang::Java,
        ),
        (
            "chain.py",
            format!("q = {}\n", nested("(b < ", "x", " < a)", 40)),
            Lang::Python,
        ),
    ];
    for (path, source, lang) in cases {
        let size = tree_size(&lowered(path, &source, lang));
        assert!(size < 100_000, "{path} stands for {size} nodes");
    }
}

#[test]
fn ordinary_operand_copies_keep_their_desugared_shape() {
    let raw = |il: &Il| il.nodes.iter().filter(|n| n.kind == NodeKind::Raw).count();
    let chain = format!("q = {};\n", nested("", "a", " ?? b", 6));
    assert_eq!(raw(&lowered("chain.js", &chain, Lang::JavaScript)), 0);
    let deep = format!("q = {};\n", nested("", "a", " ?? b", 20));
    assert!(raw(&lowered("deep.js", &deep, Lang::JavaScript)) > 0);
}
