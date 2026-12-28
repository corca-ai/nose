//! A source file and families of places in it, for tests.

use crate::baseline::{accepted_members, family_key, tests::fragment_family};
use crate::baseline::{Baseline, BaselineEntry, SourceDigests};
use nose_detect::RefactorFamily;

/// Deletes its file when it goes away.
pub(super) struct AcceptedSource(std::path::PathBuf);

impl AcceptedSource {
    pub(super) fn new(name: &str) -> Self {
        let file = format!("nose_accepted_{name}_{}.py", std::process::id());
        Self(std::env::temp_dir().join(file))
    }

    pub(super) fn write(&self, lines: impl Iterator<Item = String>) {
        let text: String = lines.map(|line| line + "\n").collect();
        std::fs::write(&self.0, text).unwrap();
    }

    /// A family of the places from a first to a last line.
    pub(super) fn family(&self, places: &[(u32, u32)]) -> RefactorFamily {
        let starts: Vec<u32> = places.iter().map(|place| place.0).collect();
        let mut family = fragment_family(&starts);
        for (loc, place) in family.locations.iter_mut().zip(places) {
            loc.file = self.0.to_str().unwrap().to_owned();
            loc.end_line = place.1;
        }
        family
    }

    /// A baseline that accepts families of the source as it is now.
    pub(super) fn accept(&self, families: &[&[(u32, u32)]]) -> Baseline {
        let entry = |places: &&[(u32, u32)]| {
            let family = self.family(places);
            BaselineEntry {
                key: family_key(&family),
                members: accepted_members(&family, &mut SourceDigests::default()).unwrap(),
            }
        };
        Baseline {
            entries: families.iter().map(entry).collect(),
            written_by: None,
            analysis: None,
        }
    }
}

impl Drop for AcceptedSource {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
