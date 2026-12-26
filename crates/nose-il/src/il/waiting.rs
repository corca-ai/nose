//! Arenas that wait for a later step with little memory.

use super::Il;

impl Il {
    /// Use little memory until [`Self::recall`]: without the lookups and without what `raw`, the
    /// arena that this one was made from, also knows. Returns how many records of evidence it left
    /// to `raw`.
    pub fn forget(&mut self, raw: &Il) -> usize {
        let contents = self.edit();
        contents.unread = Vec::new();
        contents.global_names = Vec::new();
        contents.name_scopes = Vec::new();
        contents.nodes.shrink_to_fit();
        contents.edges.shrink_to_fit();
        if !contents.evidence.starts_with(&raw.evidence) {
            return 0;
        }
        contents.evidence = contents.evidence.split_off(raw.evidence.len());
        raw.evidence.len()
    }

    /// Know again what [`Self::forget`] left to `raw`, `records` of evidence among it.
    pub fn recall(&mut self, raw: &Il, records: usize) {
        let contents = self.edit();
        contents.unread.clone_from(&raw.unread);
        contents.global_names.clone_from(&raw.global_names);
        contents.name_scopes.clone_from(&raw.name_scopes);
        let known = raw.evidence[..records].to_vec();
        let own = std::mem::replace(&mut contents.evidence, known);
        contents.evidence.extend(own);
    }
}
