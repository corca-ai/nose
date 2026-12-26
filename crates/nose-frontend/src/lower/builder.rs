use super::*;

impl<'a> Lowering<'a> {
    /// An empty `Block` (used for absent loop init/update slots, empty bodies).
    pub(crate) fn empty_block(&mut self, span: Span) -> NodeId {
        self.b.add(NodeKind::Block, Payload::None, span, &[])
    }

    /// Wrap a single lowered statement in a one-child `Block`, or yield an empty block when
    /// the statement lowered to nothing. This is the shared tail of every frontend's
    /// `stmt_as_block` helper (which differ only in their language's block-node kind and
    /// `lower_stmt`); centralizing it keeps the absent-statement fallback uniform.
    pub(crate) fn block_of_stmt(&mut self, span: Span, stmt: Option<NodeId>) -> NodeId {
        match stmt {
            Some(s) => self.b.add(NodeKind::Block, Payload::None, span, &[s]),
            None => self.empty_block(span),
        }
    }

    /// A `Var` carrying the raw identifier name (canonicalized later).
    pub(crate) fn var(&mut self, name: &str, span: Span) -> NodeId {
        let sym = self.sym(name);
        self.b.add(NodeKind::Var, Payload::Name(sym), span, &[])
    }

    /// A `Var` proven by the frontend to denote a language-defined unshadowed
    /// global symbol at this source occurrence.
    pub(crate) fn unshadowed_global_var(&mut self, name: &str, span: Span) -> NodeId {
        let var = self.var(name, span);
        self.record_evidence(
            EvidenceAnchor::node(span, NodeKind::Var),
            EvidenceKind::Symbol(SymbolEvidenceKind::UnshadowedGlobal {
                name_hash: stable_symbol_hash(name),
            }),
            "symbol_unshadowed_global",
        );
        var
    }

    /// Record that a source node denotes an exact language-defined qualified
    /// global path, such as `Array.from` or `Object.hasOwn`.
    pub(crate) fn record_qualified_global_symbol(
        &mut self,
        span: Span,
        kind: NodeKind,
        path: &str,
    ) -> EvidenceId {
        let dependencies = self.qualified_global_root_dependencies(span, path);
        self.record_evidence_with_dependencies(
            EvidenceAnchor::node(span, kind),
            EvidenceKind::Symbol(SymbolEvidenceKind::QualifiedGlobal {
                path_hash: stable_symbol_hash(path),
            }),
            "symbol_qualified_global",
            dependencies,
        )
    }

    /// Record a qualified global API proof for a source-level semantic contract
    /// that is not represented by a preserved IL node.
    pub(crate) fn record_qualified_global_source_symbol(
        &mut self,
        span: Span,
        path: &str,
        rule: &str,
    ) -> EvidenceId {
        let dependencies = self.qualified_global_root_dependencies(span, path);
        self.record_evidence_with_dependencies(
            EvidenceAnchor::source_span(span),
            EvidenceKind::Symbol(SymbolEvidenceKind::QualifiedGlobal {
                path_hash: stable_symbol_hash(path),
            }),
            rule,
            dependencies,
        )
    }

    fn qualified_global_root_dependencies(&mut self, span: Span, path: &str) -> Vec<EvidenceId> {
        let Some(contract) = qualified_global_symbol_contract(self.lang, path) else {
            return Vec::new();
        };
        if !contract.requires_unshadowed_root {
            return Vec::new();
        }
        vec![self.record_evidence(
            EvidenceAnchor::source_span(span),
            EvidenceKind::Symbol(SymbolEvidenceKind::UnshadowedGlobal {
                name_hash: stable_symbol_hash(contract.root),
            }),
            "symbol_qualified_global_root",
        )]
    }

    /// Lower an integer literal, retaining its **value** as [`Payload::LitInt`] so the
    /// value-graph (the behavioral fingerprint) keeps behavior-defining constants
    /// distinct — `x % 7` ≢ `x % 11`, `return 100` ≢ `return 200` — rather than
    /// collapsing them to one abstract `Int` (a latent false merge: different behavior,
    /// identical fingerprint). This is the §AH/§AT *behavioral* axis being sound.
    ///
    /// The *candidate* axis stays fuzzy without help here: `node_tag` folds `LitInt`
    /// back to the abstract `Int` class for the structural-shape channel, and candidate
    /// mode is shape-dominant — so clones differing only in an incidental magnitude
    /// (buffer sizes, timeouts) still cluster for refactoring. Non-parseable / oversized
    /// integers fall back to the abstract class.
    pub(crate) fn int_lit(&mut self, text: &str, span: Span) -> NodeId {
        // Strip digit-group underscores (`1_000_000`, common in Rust/Python/etc.).
        let t = text.trim().replace('_', "");
        // `089` is decimal in JS and an error elsewhere, so a failed octal reads as decimal.
        let octal = self
            .is_legacy_octal(&t)
            .then(|| i64::from_str_radix(&t, 8).ok())
            .flatten();
        let known = octal.or_else(|| number_types::radix_value(&t));
        match known.map_or_else(|| t.parse::<i64>(), Ok) {
            Ok(v) => self.b.add(NodeKind::Lit, Payload::LitInt(v), span, &[]),
            // A float-shaped numeric (`.`/`e` exponent) keeps a value hash so `3.14` ≠
            // `2.71` (JS has one `number` kind, so its floats arrive here). Large hex/binary
            // and suffixed integers that don't parse stay the abstract `Int` class (unchanged).
            _ if t.contains(['.', 'e', 'E']) && !t.starts_with("0x") => self.float_lit(text, span),
            _ => self.abstract_int(span),
        }
    }

    fn abstract_int(&mut self, span: Span) -> NodeId {
        self.b
            .add(NodeKind::Lit, Payload::Lit(LitClass::Int), span, &[])
    }

    /// Whether a digit string such as `010` is written in the C-family leading-zero octal form.
    fn is_legacy_octal(&self, digits: &str) -> bool {
        let octal_language = !matches!(self.lang, Lang::Python | Lang::Rust | Lang::Swift);
        octal_language
            && digits.len() > 1
            && digits.starts_with('0')
            && digits.bytes().all(|b| b.is_ascii_digit())
    }

    /// Lower a float literal, retaining a hash of its source text so float constants are
    /// behavior-DISTINCT in the value graph (`3.14` ≠ `2.71`). The structural tag stays the
    /// abstract `Float` class (see `node_tag`), so shape similarity is unaffected.
    pub(crate) fn float_lit(&mut self, text: &str, span: Span) -> NodeId {
        let h = stable_symbol_hash(text.trim());
        self.b.add(NodeKind::Lit, Payload::LitFloat(h), span, &[])
    }

    /// Lower a string literal, retaining a content hash so behavior-defining string
    /// constants (`"OPTIONS"`/`"HEAD"`, locale messages, schema-format keys) are
    /// distinct in the value-graph. The structural tag stays the abstract `Str`
    /// class (see `node_tag`), so shape similarity is unaffected.
    pub(crate) fn str_lit(&mut self, text: &str, span: Span) -> NodeId {
        // Strip exactly the outer delimiter, never quote characters belonging
        // to the value. CST string fragments must use str_content instead.
        let content = ["\"\"\"", "'''", "\"", "'", "`"]
            .into_iter()
            .find_map(|delimiter| text.strip_prefix(delimiter)?.strip_suffix(delimiter));
        match content {
            Some(content) if !content.contains('\\') => self.str_content(content, span),
            // Prefixes and escapes require language-specific decoding. Preserve
            // exact source and fail closed rather than treating token spelling
            // as a runtime string value (which can alias a quoted token).
            _ => {
                let text = text.replace("\r\n", "\n");
                self.raw(&format!("string_literal:{:?}:{text}", self.lang), span, &[])
            }
        }
    }

    /// A character such as `'a'`, which is a number or a type of its own and not the string `"a"`.
    pub(crate) fn char_lit(&mut self, text: &str, span: Span) -> NodeId {
        if text.starts_with('\'') && !text.contains('\\') {
            return self.str_content(&format!("\u{1}{text}"), span);
        }
        self.str_lit(text, span)
    }

    /// Already delimited content (template fragments, symbols, generated keys).
    pub(crate) fn str_content(&mut self, content: &str, span: Span) -> NodeId {
        // Where the lines of the file end in CRLF, those of the value end in LF.
        let h = match content.contains("\r\n") {
            true => stable_symbol_hash(&content.replace("\r\n", "\n")),
            false => stable_symbol_hash(content),
        };
        self.b.add(NodeKind::Lit, Payload::LitStr(h), span, &[])
    }

    /// An opaque `Raw` node wrapping `children`, tagged with the original surface
    /// kind for debugging. Used for constructs a frontend does not lower.
    pub(crate) fn raw(&mut self, surface_kind: &str, span: Span, children: &[NodeId]) -> NodeId {
        let sym = self.sym(surface_kind);
        self.b
            .add(NodeKind::Raw, Payload::Name(sym), span, children)
    }

    /// Keep a unary operator that the IL has no node for (a cast, `?.`, `instanceof T`, a spread
    /// argument) as a named projection of its operand. The leading `\` cannot occur in a source
    /// field name, so the projection never equals a real field read. Unlike [`Self::raw`], equal
    /// code still matches exactly.
    pub(crate) fn tagged_operand(&mut self, tag: &str, span: Span, operand: NodeId) -> NodeId {
        let name = self.sym(&format!("\\{tag}"));
        // Straight to the builder: this is no field read, so it carries no place evidence.
        self.b
            .add(NodeKind::Field, Payload::Name(name), span, &[operand])
    }

    /// `place`, the operand of the reference `node`. `&x` lets the function that gets it change `x`,
    /// now or, if it is stored first, later. For a part of a variable, a reference lowers to the
    /// place itself.
    pub(crate) fn reference(&mut self, node: TsNode, place: NodeId) -> NodeId {
        if self.b.kind(place) != NodeKind::Var {
            return place;
        }
        let span = self.span(node);
        self.tagged_operand(nose_semantics::REFERENCE_MARKER, span, place)
    }

    /// A variable for the value that `pattern` takes apart. No source name starts with `\`. The
    /// name comes from the pattern, so equal code has equal names wherever it stands, and a nested
    /// pattern does not overwrite the value of the outer one.
    pub(crate) fn matched_var(&mut self, pattern: TsNode, span: Span) -> NodeId {
        let name = self.matched_name(pattern);
        self.add(NodeKind::Var, Payload::Name(name), span, &[])
    }

    /// The name of [`Self::matched_var`].
    pub(crate) fn matched_name(&mut self, pattern: TsNode) -> Symbol {
        let name = format!("\\matched {}", self.type_spelling(pattern));
        self.sym(&name)
    }

    /// A type spelled in a cast or type test, without comments and layout.
    pub(crate) fn type_spelling(&self, node: TsNode) -> String {
        let mut leaves = Vec::new();
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if is_comment(node) {
                continue;
            }
            if node.child_count() == 0 {
                leaves.push(self.text(node));
                continue;
            }
            let mut cursor = node.walk();
            let children: Vec<TsNode> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
        leaves.join(" ")
    }

    /// Preserve an async `await` boundary until a protocol/demand contract proves
    /// it can be erased safely.
    pub(crate) fn await_boundary(&mut self, span: Span, value: NodeId) -> NodeId {
        self.protocol_boundary(span, SourceProtocolKind::Await, "await", &[value])
    }

    /// Preserve a generator `yield` boundary until a protocol/demand contract
    /// proves it can be interpreted safely.
    pub(crate) fn yield_boundary(&mut self, node: TsNode, value: Option<NodeId>) -> NodeId {
        let children: Vec<NodeId> = value.into_iter().collect();
        // `yield from xs` and `yield* xs` hand over each element, not `xs`.
        let from_all = ["from", "*"]
            .iter()
            .any(|word| has_direct_token(node, word));
        let word = if from_all { "yield_from" } else { "yield" };
        self.protocol_boundary(self.span(node), SourceProtocolKind::Yield, word, &children)
    }

    /// Preserve a language protocol boundary until a contract proves it can be
    /// interpreted as a shared semantic operation.
    pub(crate) fn protocol_boundary(
        &mut self,
        span: Span,
        protocol: SourceProtocolKind,
        tag: &str,
        children: &[NodeId],
    ) -> NodeId {
        debug_assert!(
            is_protocol_boundary_tag(tag),
            "protocol boundary tag `{tag}` missing from PROTOCOL_BOUNDARY_TAGS — coverage \
             reporting would misclassify it as a lowering gap",
        );
        self.record_source_fact(span, SourceFactKind::Protocol(protocol));
        self.raw(tag, span, children)
    }

    /// Tag a detection unit.
    pub(crate) fn push_unit(&mut self, root: NodeId, kind: UnitKind, name: Option<Symbol>) {
        self.push_unit_with_origin(root, kind, name, UnitOrigin::unknown());
    }

    /// Tag a detection unit with language-neutral source-origin facets.
    pub(crate) fn push_unit_with_origin(
        &mut self,
        root: NodeId,
        kind: UnitKind,
        name: Option<Symbol>,
        origin: UnitOrigin,
    ) {
        self.units.push(Unit {
            root,
            kind,
            name,
            origin,
        });
    }

    /// The innermost node of a kind around `node`.
    pub(crate) fn enclosing<'n>(&self, node: TsNode<'n>, kind: &str) -> Option<TsNode<'n>>
    where
        'a: 'n,
    {
        let is_kind = |outer: &TsNode| outer.kind() == kind;
        match self.tree {
            Some(tree) => tree.parents(node).find(is_kind),
            None => std::iter::successors(node.parent(), TsNode::parent).find(is_kind),
        }
    }

    /// Collect a CST node's named children into a `Vec` (decouples from the
    /// tree cursor so the borrow checker stays happy during recursion). Comments
    /// are skipped everywhere — they are never semantic and would otherwise land
    /// as `Raw` noise.
    pub(crate) fn named_children(n: TsNode<'a>) -> Vec<TsNode<'a>> {
        let count = n.named_child_count() as u32;
        if count <= 3 {
            // A cursor allocates, which costs more than to count from the first child again.
            let children = (0..count).filter_map(|i| n.named_child(i));
            return children.filter(|&c| !is_comment(c)).collect();
        }
        let mut cursor = n.walk();
        let mut children = Vec::with_capacity(count as usize);
        let mut to_come = count;
        let mut more = cursor.goto_first_child();
        while more {
            let child = cursor.node();
            if child.is_named() {
                to_come -= 1;
                if !is_comment(child) {
                    children.push(child);
                }
            }
            more = to_come > 0 && cursor.goto_next_sibling();
        }
        children
    }
}
