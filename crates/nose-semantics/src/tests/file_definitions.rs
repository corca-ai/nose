use super::*;

/// The rule as one whole-arena scan per question, without the index.
fn scan(il: &Il, interner: &Interner, name: &str, at: Span) -> bool {
    let defines = |symbol: Symbol| {
        let text = interner.resolve(symbol);
        stable_symbol_hash(text) == stable_symbol_hash(name)
            || (js_like_lang(il.meta.lang) && contains_js_identifier(text, name))
    };
    let node_defines = |id: NodeId| match il.node(id).payload {
        Payload::Name(symbol) => defines(symbol),
        Payload::Cid(cid) => il.cid_names.get(cid as usize).copied().is_some_and(defines),
        _ => false,
    };
    il.units
        .iter()
        .any(|unit| il.node(unit.root).span.file == at.file && unit.name.is_some_and(defines))
        || (0..il.nodes.len() as u32).map(NodeId).any(|id| {
            il.node(id).span.file == at.file
                && match il.kind(id) {
                    NodeKind::Module | NodeKind::Block | NodeKind::Param => node_defines(id),
                    NodeKind::Assign => il.children(id).first().copied().is_some_and(node_defines),
                    _ => false,
                }
        })
}

const QUERIES: &[&str] = &[
    "len", "Map", "map", "$el", "café", "caf", "unit", "ns", "block", "read", "gone", "a b", "",
];

fn assert_matches_scan(il: &Il, interner: &Interner) {
    for file in [FileId(0), FileId(1), FileId(2)] {
        let at = Span::new(file, 0, 1, 1, 1);
        for name in QUERIES {
            assert_eq!(
                file_defines_name_visible_at(il, interner, name, at),
                scan(il, interner, name, at),
                "{name:?} in {file:?} as {:?}",
                il.meta.lang
            );
        }
    }
}

#[test]
fn definition_lookup_matches_the_arena_scan_across_edits() {
    for &lang in ALL_LANGS {
        let interner = Interner::new();
        let name = |text: &str| Payload::Name(interner.intern(text));
        let other = Span::new(FileId(1), 0, 1, 1, 1);
        let mut b = IlBuilder::new(FileId(0));
        let pattern = b.add(NodeKind::Param, name("{ Map, a: [$el] }"), sp(1), &[]);
        let accented = b.add(NodeKind::Param, name("café"), other, &[]);
        let target = b.add(NodeKind::Var, Payload::Cid(0), sp(2), &[]);
        let stale = b.add(NodeKind::Var, Payload::Cid(9), sp(2), &[]);
        // A read is not a definition.
        let read = b.add(NodeKind::Var, name("read"), sp(3), &[]);
        let assign = b.add(NodeKind::Assign, Payload::None, sp(3), &[target, read]);
        let unnamed = b.add(NodeKind::Assign, Payload::None, sp(3), &[stale, read]);
        let empty = b.add(NodeKind::Assign, Payload::None, sp(3), &[]);
        let block = b.add(NodeKind::Block, name("block"), sp(4), &[assign, unnamed]);
        let children = [pattern, accented, block, empty];
        let root = b.add(NodeKind::Module, name("ns"), sp(5), &children);
        let mut il = finish_il(b, root, lang);
        il.cid_names = vec![interner.intern("len")];
        il.units[0].name = Some(interner.intern("unit"));

        assert_matches_scan(&il, &interner);
        assert!(file_defines_name_visible_at(&il, &interner, "len", sp(9)));
        assert!(!file_defines_name_visible_at(&il, &interner, "read", sp(9)));
        assert_eq!(
            file_defines_name_visible_at(&il, &interner, "Map", sp(9)),
            js_like_lang(lang)
        );

        il.cid_names[0] = interner.intern("gone");
        assert!(!file_defines_name_visible_at(&il, &interner, "len", sp(9)));
        assert_matches_scan(&il, &interner);
    }
}
