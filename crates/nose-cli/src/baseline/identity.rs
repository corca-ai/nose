//! Ids of families and members.
//!
//! An id stands for the source at its places, not for line numbers, so it stays when lines are added
//! above them. It changes with the file, the name or the source of a place, and with a further copy.

use super::{format_key, fragment_kind_name, unit_kind_name};
use nose_detect::{Loc, RefactorFamily};
use std::collections::HashMap;

/// Hashes fields one after the other, each with an end mark.
struct FieldHash(u64);

impl FieldHash {
    fn new() -> Self {
        Self(crate::fnv::OFFSET_BASIS)
    }

    fn mix(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = crate::fnv::mix(self.0, b as u64);
        }
        self.0 = crate::fnv::mix(self.0, 0xff);
    }
}

/// What a place is, except for which one of the equal places in its file.
fn source_hash(loc: &Loc) -> FieldHash {
    let mut h = FieldHash::new();
    h.mix(loc.file.as_bytes());
    h.mix(loc.lang.as_bytes());
    h.mix(unit_kind_name(loc.kind).as_bytes());
    h.mix(name_without_line(loc).as_bytes());
    h.mix(loc.fragment_kind.map_or("", fragment_kind_name).as_bytes());
    h.mix(loc.reason_code.unwrap_or_default().as_bytes());
    h.mix(&[u8::from(loc.is_fragment)]);
    match &loc.source_region {
        Some(region) => h.mix(region.content_digest.as_bytes()),
        None => {
            h.mix(&loc.start_line.to_le_bytes());
            h.mix(&loc.end_line.to_le_bytes());
        }
    }
    h
}

/// A Ruby test block without a label is named by its line, such as `setup:12`.
fn name_without_line(loc: &Loc) -> &str {
    let name = loc.name.as_deref().unwrap_or_default();
    match name.rsplit_once(':') {
        Some((method, line)) if line.bytes().all(|b| b.is_ascii_digit()) => method,
        _ => name,
    }
}

fn member_key(loc: &Loc) -> u64 {
    let mut h = source_hash(loc);
    h.mix(&loc.occurrence.to_le_bytes());
    h.0
}

pub(crate) fn member_id(loc: &Loc) -> String {
    format_key(member_key(loc))
}

pub(crate) fn family_key(f: &RefactorFamily) -> u64 {
    let mut members: Vec<u64> = f.locations.iter().map(member_key).collect();
    members.sort_unstable();
    let mut h = FieldHash::new();
    for member in members {
        h.mix(&member.to_le_bytes());
    }
    h.0
}

/// Number the places with the same source in a file, for all families of an analysis at once.
pub(crate) fn number_occurrences(families: &mut [RefactorFamily]) {
    let lines = |loc: &Loc| (loc.start_line, loc.end_line);
    let mut places: HashMap<u64, Vec<(u32, u32)>> = HashMap::new();
    for loc in families.iter().flat_map(|family| &family.locations) {
        places
            .entry(source_hash(loc).0)
            .or_default()
            .push(lines(loc));
    }
    for same in places.values_mut() {
        same.sort_unstable();
        same.dedup();
    }
    for loc in families.iter_mut().flat_map(|family| &mut family.locations) {
        let before = places[&source_hash(loc).0].partition_point(|&place| place < lines(loc));
        loc.occurrence = before as u32;
    }
}

/// The id that versions up to 0.22.1 gave, for ignore files that name it.
pub(crate) fn legacy_family_key(f: &RefactorFamily) -> u64 {
    let mut members: Vec<_> = f.locations.iter().map(LineKey::from_location).collect();
    members.sort_unstable();
    let mut h = FieldHash::new();
    for member in members {
        member.mix_into(&mut |bytes| h.mix(bytes));
    }
    h.0
}

/// A place by its lines, as versions up to 0.22.1 identified it.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct LineKey<'a> {
    file: &'a str,
    lang: Option<&'a str>,
    start_line: Option<u32>,
    end_line: Option<u32>,
    kind: Option<&'a str>,
    name: &'a str,
    is_fragment: Option<bool>,
    fragment_kind: Option<&'a str>,
    reason_code: Option<&'a str>,
}

impl<'a> LineKey<'a> {
    fn from_location(loc: &'a Loc) -> Self {
        Self {
            file: &loc.file,
            lang: Some(&loc.lang),
            start_line: Some(loc.start_line),
            end_line: Some(loc.end_line),
            kind: Some(unit_kind_name(loc.kind)),
            name: loc.name.as_deref().unwrap_or_default(),
            is_fragment: Some(loc.is_fragment),
            fragment_kind: loc.fragment_kind.map(fragment_kind_name),
            reason_code: loc.reason_code,
        }
    }

    fn mix_into(&self, mix: &mut impl FnMut(&[u8])) {
        mix(self.file.as_bytes());
        mix_opt_str(mix, self.lang);
        mix_opt_u32(mix, self.start_line);
        mix_opt_u32(mix, self.end_line);
        mix_opt_str(mix, self.kind);
        mix(self.name.as_bytes());
        mix_opt_bool(mix, self.is_fragment);
        mix_opt_str(mix, self.fragment_kind);
        mix_opt_str(mix, self.reason_code);
    }
}

fn mix_opt_str(mix: &mut impl FnMut(&[u8]), value: Option<&str>) {
    match value {
        Some(value) => {
            mix(b"some");
            mix(value.as_bytes());
        }
        None => mix(b"none"),
    }
}

fn mix_opt_u32(mix: &mut impl FnMut(&[u8]), value: Option<u32>) {
    match value {
        Some(value) => {
            mix(b"some");
            mix(&value.to_le_bytes());
        }
        None => mix(b"none"),
    }
}

fn mix_opt_bool(mix: &mut impl FnMut(&[u8]), value: Option<bool>) {
    match value {
        Some(true) => mix(b"true"),
        Some(false) => mix(b"false"),
        None => mix(b"none"),
    }
}

#[cfg(test)]
mod tests;
