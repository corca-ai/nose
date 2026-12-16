//! Keep formal files as source documents. Only the contiguous detector
//! consumes their text. There are no executable units or binding facts.
use nose_il::{FileId, FileMeta, Il, IlBuilder, Lang, NodeKind, Payload, Span};

pub(crate) fn lower(file: FileId, path: &str, src: &[u8], lang: Lang) -> anyhow::Result<Il> {
    let text = std::str::from_utf8(src)?;
    let mut positions = 0;
    for line in text.lines() {
        positions += line.split_whitespace().count().max(1);
        anyhow::ensure!(positions <= 2_000_000, "formal source token limit exceeded");
    }
    let mut b = IlBuilder::new(file);
    let span = Span::new(
        file,
        0,
        src.len().try_into()?,
        1,
        text.lines().count().max(1) as u32,
    );
    let root = b.add(NodeKind::Module, Payload::None, span, &[]);
    Ok(b.finish(
        root,
        FileMeta {
            path: path.into(),
            lang,
        },
        vec![],
        vec![],
    ))
}
