//! Digests of source lines.

use anyhow::{Context, Result};
use std::collections::HashMap;

const DIGEST_PREFIX: &str = "fnv1a64";

/// Reads each file once, however many places of it are asked for.
#[derive(Default)]
pub(crate) struct SourceDigests {
    files: HashMap<String, Option<FileLines>>,
}

impl SourceDigests {
    pub(crate) fn digest(&mut self, file: &str, start: u32, end: u32) -> Result<String> {
        if !self.files.contains_key(file) {
            self.files.insert(file.to_owned(), FileLines::read(file));
        }
        let lines = self.files[file]
            .as_ref()
            .and_then(|lines| lines.range(start, end))
            .with_context(|| format!("reading source for baseline member {file}:{start}-{end}"))?;
        Ok(format!("{DIGEST_PREFIX}:{:016x}", hash(lines)))
    }
}

/// The lines as bytes, split like [`str::lines`]: a source need not be valid UTF-8.
struct FileLines {
    text: Vec<u8>,
    ends: Vec<usize>,
}

impl FileLines {
    fn read(file: &str) -> Option<Self> {
        let text = std::fs::read(file).ok()?;
        let mut end = 0;
        let ends = text
            .split_inclusive(|&byte| byte == b'\n')
            .map(|line| {
                end += line.len();
                end
            })
            .collect();
        Some(Self { text, ends })
    }

    /// Lines `start..=end`, from 1.
    fn range(&self, start: u32, end: u32) -> Option<impl Iterator<Item = &[u8]>> {
        let first = start.saturating_sub(1) as usize;
        let last = (end as usize).min(self.ends.len());
        (first < last).then(|| {
            (first..last).map(|at| {
                let from = if at == 0 { 0 } else { self.ends[at - 1] };
                let line = &self.text[from..self.ends[at]];
                line.strip_suffix(b"\r\n")
                    .or_else(|| line.strip_suffix(b"\n"))
                    .unwrap_or(line)
            })
        })
    }
}

fn hash<'a>(lines: impl Iterator<Item = &'a [u8]>) -> u64 {
    let mut h = crate::fnv::OFFSET_BASIS;
    for &b in b"nose-baseline-member-source-v1" {
        h = crate::fnv::mix(h, b as u64);
    }
    h = crate::fnv::mix(h, 0xff);
    for line in lines {
        for &b in line {
            h = crate::fnv::mix(h, b as u64);
        }
        h = crate::fnv::mix(h, b'\n' as u64);
    }
    h
}
