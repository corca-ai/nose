//! Match inline `nose-ignore` comments to the declarations they mark.
use nose_il::{Il, UnitKind};
use tree_sitter::Node as TsNode;

const SUPPRESS_MARKER: &str = "nose-ignore";

/// A comment that contains the marker.
struct Marker {
    first_row: usize,
    last_row: usize,
    /// No code precedes the comment on its line, so it can refer to the next line.
    leads_line: bool,
}

/// Rows whose comments belong to one unit.
struct Header {
    /// The declaration, or the first of its attributes or decorators.
    first_row: usize,
    /// The line that names the declaration.
    name_row: usize,
}

/// Record any unit with a `nose-ignore` comment on its declaration lines or immediately
/// above them. The frontend facade applies the caller policy after language-specific
/// lowering finishes.
pub(super) fn record_suppressed_units(il: &mut Il, root: TsNode, src: &[u8]) {
    if il.units.is_empty() || !contains_marker(src) {
        return; // fast path: nothing to suppress
    }
    let markers = markers(root, src);
    // Keep units until the source policy is applied; these spans also control
    // the contiguous channel when the caller respects markers.
    let spans: Vec<(u32, u32)> = il
        .units
        .iter()
        .filter_map(|unit| {
            let span = il.node(unit.root).span;
            let node =
                root.descendant_for_byte_range(span.start_byte as usize, span.end_byte as usize)?;
            let header = header(node, unit.kind);
            markers
                .iter()
                .any(|marker| marker.applies_to(&header))
                .then_some((span.start_byte, span.end_byte))
        })
        .collect();
    il.edit().suppressed.extend(spans);
}

impl Marker {
    fn applies_to(&self, header: &Header) -> bool {
        (self.leads_line && self.last_row + 1 == header.first_row)
            || (self.first_row <= header.name_row && self.last_row >= header.first_row)
    }
}

fn contains_marker(src: &[u8]) -> bool {
    // cheap whole-file prescreen so the per-unit work only runs when relevant
    let marker = SUPPRESS_MARKER.as_bytes();
    memchr::memchr2_iter(b'n', b'N', src).any(|i| {
        src.get(i..i + marker.len())
            .is_some_and(|text| text.eq_ignore_ascii_case(marker))
    })
}

fn markers(root: TsNode, src: &[u8]) -> Vec<Marker> {
    let mut found = Vec::new();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.kind().contains("comment") {
            if contains_marker(&src[node.byte_range()]) {
                let before = &src[..node.start_byte()];
                let line = before
                    .iter()
                    .rposition(|&b| b == b'\n')
                    .map_or(0, |i| i + 1);
                found.push(Marker {
                    first_row: node.start_position().row,
                    last_row: last_row(node, src),
                    // A JSX comment sits in braces: `{/* nose-ignore */}`.
                    leads_line: before[line..]
                        .iter()
                        .all(|&b| b.is_ascii_whitespace() || b == b'{'),
                });
            }
        } else if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return found;
            }
        }
    }
}

/// Some grammars include the line break in a line comment.
fn last_row(node: TsNode, src: &[u8]) -> usize {
    let end = node.end_position();
    if end.column == 0 && end.row > node.start_position().row && src[node.end_byte() - 1] == b'\n' {
        end.row - 1
    } else {
        end.row
    }
}

fn header(node: TsNode, kind: UnitKind) -> Header {
    let mut declaration = node;
    let mut name_row = node.start_position().row;
    if kind == UnitKind::Class {
        // Class units can start at the body, which a single member can fill completely.
        while let Some(parent) = declaration
            .parent()
            .filter(|parent| parent.byte_range() == declaration.byte_range())
        {
            declaration = parent;
        }
        if let Some(class) = declaration
            .parent()
            .filter(|parent| is_field(*parent, "body", declaration))
        {
            declaration = class;
            name_row = class.start_position().row;
        }
    }
    if let Some(name) = declaration.child_by_field_name("name") {
        name_row = name_row.max(name.start_position().row);
    }
    // `const f =`, `export` and decorators wrap the unit without adding another one.
    while let Some(parent) = declaration.parent().filter(|p| wraps(*p, declaration)) {
        declaration = parent;
    }
    let mut first_row = declaration.start_position().row;
    while let Some(attribute) = declaration.prev_named_sibling().filter(|sibling| {
        matches!(
            sibling.kind(),
            "attribute_item" | "attribute" | "annotation" | "decorator"
        ) && sibling.end_position().row + 1 >= first_row
    }) {
        declaration = attribute;
        first_row = attribute.start_position().row;
    }
    Header {
        first_row,
        name_row,
    }
}

fn wraps(parent: TsNode, child: TsNode) -> bool {
    match parent.kind() {
        "lexical_declaration" | "variable_declaration" | "expression_statement" => {
            parent.named_child_count() == 1
        }
        "decorated_definition" | "export_statement" => true,
        "variable_declarator" | "public_field_definition" | "field_definition" => {
            is_field(parent, "value", child)
        }
        "assignment" | "assignment_expression" => is_field(parent, "right", child),
        _ => false,
    }
}

fn is_field(parent: TsNode, field: &str, child: TsNode) -> bool {
    parent
        .child_by_field_name(field)
        .is_some_and(|node| node.id() == child.id())
}

#[cfg(test)]
mod tests {
    use super::contains_marker;
    use nose_il::{FileId, Interner, Lang};

    #[test]
    fn contains_marker_matches_ascii_case_insensitively() {
        assert!(contains_marker(b"// nose-ignore\nfn clone() {}"));
        assert!(contains_marker(b"# NOSE-IGNORE\ndef clone(): pass"));
        assert!(contains_marker(b"prefix NoSe-IgNoRe suffix"));
    }

    #[test]
    fn contains_marker_requires_exact_marker() {
        assert!(!contains_marker(b""));
        assert!(!contains_marker(b"nose-ignor"));
        assert!(!contains_marker(b"noise-ignore"));
        assert!(!contains_marker(b"nose_ignore"));
    }

    /// First lines of the suppressed units, in unit order.
    fn suppressed(lang: Lang, path: &str, src: &str) -> Vec<String> {
        let interner = Interner::new();
        let il = crate::lower_source(FileId(0), path, src.as_bytes(), lang, &interner).unwrap();
        let line = |&(start, _): &(u32, u32)| {
            src[start as usize..]
                .lines()
                .next()
                .unwrap()
                .trim()
                .to_owned()
        };
        il.suppressed.iter().map(line).collect()
    }

    #[test]
    fn marker_comments_apply_to_the_declaration_they_touch() {
        let py = "def clone():\n    return 1\n";
        let class = "class A:\n    def f(self, a):\n        return a\n\n    def g(self, a):\n        return a + 1\n";
        let rust = "fn clone(a: i32) -> i32 {\n    a + 1\n}\n";
        let method = "int f(int a) {\n    return a + 1;\n  }\n}\n";
        for (lang, path, src, expected) in [
            (
                Lang::Python,
                "a.py",
                format!("# NOSE-IGNORE\n{py}"),
                "def clone():",
            ),
            (
                Lang::Python,
                "a.py",
                format!("# nose-ignore\n@memoize\n@trace\n{py}"),
                "def clone():",
            ),
            (
                Lang::Python,
                "a.py",
                format!("@memoize  # nose-ignore\n@trace\n{py}"),
                "def clone():",
            ),
            (
                Lang::Python,
                "a.py",
                format!("# nose-ignore\n@route(\n    1,\n)\n{py}"),
                "def clone():",
            ),
            (
                Lang::Python,
                "a.py",
                format!("# nose-ignore\n{class}"),
                "def f(self, a):",
            ),
            (
                Lang::Python,
                "a.py",
                class.replacen(":\n", ":  # nose-ignore\n", 1),
                "def f(self, a):",
            ),
            (
                Lang::Rust,
                "a.rs",
                format!("// nose-ignore\n{rust}"),
                "fn clone(a: i32) -> i32 {",
            ),
            (
                Lang::Rust,
                "a.rs",
                format!("// nose-ignore\n#[inline]\n#[must_use]\n{rust}"),
                "fn clone(a: i32) -> i32 {",
            ),
            (
                Lang::Rust,
                "a.rs",
                format!("/* nose-ignore:\n   kept */\n{rust}"),
                "fn clone(a: i32) -> i32 {",
            ),
            (
                Lang::Java,
                "A.java",
                format!("class A {{\n  // nose-ignore\n  @Foo(\n    b = 2\n  )\n  {method}"),
                "@Foo(",
            ),
            (
                Lang::JavaScript,
                "a.js",
                "// nose-ignore\nexport const f = (a) => {\n  return a + 1;\n};\n".into(),
                "(a) => {",
            ),
            (
                Lang::JavaScript,
                "a.js",
                "// nose-ignore\nconst f =\n  (a) => {\n    return a + 1;\n  };\n".into(),
                "(a) => {",
            ),
        ] {
            assert_eq!(suppressed(lang, path, &src), [expected], "{src}");
        }
    }

    #[test]
    fn marker_outside_a_touching_comment_does_not_apply() {
        for (lang, path, src) in [
            (
                Lang::Python,
                "a.py",
                "# nose-ignore\n\n\ndef clone():\n    return 1\n",
            ),
            (
                Lang::Python,
                "a.py",
                "# nose-ignore\n\n@memoize\ndef clone():\n    return 1\n",
            ),
            (
                Lang::Python,
                "a.py",
                "def clone(b=\"nose-ignore\"):\n    return b\n",
            ),
            (
                Lang::Python,
                "a.py",
                "x = 1  # nose-ignore\ndef clone():\n    return 1\n",
            ),
            (
                Lang::Rust,
                "a.rs",
                "// nose-ignore\n\n#[inline]\nfn clone(a: i32) -> i32 {\n    a + 1\n}\n",
            ),
        ] {
            assert!(suppressed(lang, path, src).is_empty(), "{src}");
        }
        let two =
            "function a(x) { return x * 2; } // nose-ignore\nfunction b(x) { return x - 3; }\n";
        assert_eq!(
            suppressed(Lang::JavaScript, "a.js", two),
            ["function a(x) { return x * 2; } // nose-ignore"]
        );
    }
}
