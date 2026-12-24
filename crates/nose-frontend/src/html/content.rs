//! The content of an element: child elements, the text that renders between them, and Svelte
//! blocks grouped into [`NodeKind::HtmlControl`].

use super::text::{
    add_text, flow_text, literal_braces, spell_expressions, svelte_pieces, Edge, Piece,
};
use super::{lower_element, tag_name};
use crate::lower::Lowering;
use nose_il::{NodeId, NodeKind, Payload, Span, UnitContainerKind};
use tree_sitter::Node as TsNode;

#[derive(Clone, Copy)]
pub(super) struct Context {
    /// Inside `<pre>` or `<textarea>`, where the renderer keeps whitespace.
    pub(super) pre: bool,
    /// The edge the parent shows to its content.
    pub(super) inside: Edge,
    pub(super) container_kind: UnitContainerKind,
    /// The parent itself.
    pub(super) span: Span,
}

/// Lower the children of an element whose content is the source range `from..to`.
pub(super) fn lower_content(
    lo: &mut Lowering,
    nodes: &[TsNode],
    mut from: usize,
    to: usize,
    context: Context,
) -> Vec<NodeId> {
    let mut blocks = Blocks::new(context);
    let source = |lo: &Lowering, from: usize, to: usize| lo.exact_text(from..to).to_owned();
    let mut text = String::new();
    let mut span: Option<Span> = None;
    let mut before = context.inside;
    for &node in nodes {
        match node.kind() {
            // Text and entities stay in the range up to the next element, which also holds the
            // whitespace the grammar leaves out.
            "text" | "entity" => {
                let own = lo.span(node);
                span = Some(span.map_or(own, |first| join(first, own)));
            }
            // Not rendered. Scripts and styles are analyzed as regions of their own.
            "comment" | "doctype" | "erroneous_end_tag" | "script_element" | "style_element" => {
                text.push_str(&source(lo, from, node.start_byte()));
                from = node.end_byte();
            }
            kind => {
                text.push_str(&source(lo, from, node.start_byte()));
                from = node.end_byte();
                let own = lo.span(node);
                let after = match kind {
                    "element" => Edge::outside(&tag_name(lo, node, context.container_kind)),
                    _ => Edge::Inline,
                };
                blocks.push_text(lo, &text, before, after, span.unwrap_or(own));
                let child = match kind {
                    "element" => lower_element(lo, node, context.pre, context.container_kind),
                    other => lo.raw(other, own, &[]),
                };
                blocks.content().push(child);
                text.clear();
                span = None;
                before = after;
            }
        }
    }
    text.push_str(&source(lo, from, to));
    let span = span.unwrap_or(context.span);
    blocks.push_text(lo, &text, before, context.inside, span);
    blocks.finish(lo)
}

fn join(first: Span, last: Span) -> Span {
    Span {
        end_byte: last.end_byte,
        end_line: last.end_line,
        ..first
    }
}

/// An open Svelte block, with the lowered content so far.
struct Block {
    kind: &'static str,
    span: Span,
    children: Vec<NodeId>,
}

struct Blocks {
    context: Context,
    open: Vec<Block>,
    children: Vec<NodeId>,
}

impl Blocks {
    fn new(context: Context) -> Self {
        Self {
            context,
            open: Vec::new(),
            children: Vec::new(),
        }
    }

    /// The content of the innermost open block.
    fn content(&mut self) -> &mut Vec<NodeId> {
        let block = self.open.last_mut().map(|block| &mut block.children);
        block.unwrap_or(&mut self.children)
    }

    fn push_text(&mut self, lo: &mut Lowering, text: &str, before: Edge, after: Edge, span: Span) {
        let pieces = svelte_pieces(text);
        let last = pieces.len() - 1;
        for (index, piece) in pieces.into_iter().enumerate() {
            match piece {
                Piece::Text(raw) => {
                    let before = if index == 0 { before } else { Edge::Inside };
                    let after = if index == last { after } else { Edge::Inside };
                    if let Some(text) = self.rendered(raw, before, after) {
                        add_text(lo, &text, span, self.content());
                    }
                }
                Piece::Open { kind, header } => {
                    let children = vec![header_node(lo, &header, span)];
                    self.open.push(Block {
                        kind,
                        span,
                        children,
                    });
                }
                Piece::Branch(header) => {
                    if let Some(block) = self.open.last_mut() {
                        block.children.push(header_node(lo, &header, span));
                    }
                }
                Piece::Close => self.close(lo, span),
            }
        }
    }

    fn rendered(&self, raw: &str, before: Edge, after: Edge) -> Option<String> {
        let text = match self.context.container_kind {
            UnitContainerKind::SvelteComponent => spell_expressions(raw, "{"),
            UnitContainerKind::VueSfc => literal_braces(&spell_expressions(raw, "{{")),
            _ => literal_braces(raw),
        };
        if self.context.pre {
            return (!text.is_empty()).then_some(text);
        }
        // Vue drops whitespace between elements when it holds a line break.
        let dropped = self.context.container_kind == UnitContainerKind::VueSfc
            && raw.contains('\n')
            && raw.trim_ascii().is_empty();
        flow_text(if dropped { "" } else { &text }, before, after)
    }

    fn close(&mut self, lo: &mut Lowering, end: Span) {
        if let Some(block) = self.open.pop() {
            let kind = Payload::Name(lo.sym(block.kind));
            let span = join(block.span, end);
            let control = lo.add(NodeKind::HtmlControl, kind, span, &block.children);
            self.content().push(control);
        }
    }

    /// Close the blocks malformed markup left open, so nothing is dropped.
    fn finish(mut self, lo: &mut Lowering) -> Vec<NodeId> {
        while let Some(block) = self.open.last() {
            let span = block.span;
            self.close(lo, span);
        }
        self.children
    }
}

/// What a control repeats over or depends on. `near` abstracts it like any literal.
pub(super) fn header_node(lo: &mut Lowering, header: &str, span: Span) -> NodeId {
    let header = Payload::Name(lo.sym(header));
    lo.add(NodeKind::Lit, header, span, &[])
}
