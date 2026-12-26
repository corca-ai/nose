use super::Il;
use crate::ident::is_js_identifier_continue;
use crate::intern::{stable_symbol_hash, Interner, Symbol};
use crate::node::{NodeKind, Payload};
use crate::span::FileId;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

pub(super) type DefinitionIndex = HashMap<FileId, FileDefinitions>;

/// Names one source file defines anywhere: units, modules, blocks, parameters
/// and assignment targets.
#[derive(Debug, Default)]
pub struct FileDefinitions {
    /// Stable hashes of the full defining texts.
    pub name_hashes: HashSet<u64>,
    /// Defining texts that are not one plain JS identifier, such as a
    /// destructuring pattern. Only these can contain a name without equalling it.
    pub compound_texts: HashSet<Symbol>,
}

impl Il {
    /// Names defined in `file`, or `None` when it defines none. Indexed on first
    /// use, because callers ask once per call site; arena edits drop the index.
    pub fn file_definitions(&self, interner: &Interner, file: FileId) -> Option<&FileDefinitions> {
        self.definition_index
            .get_or_init(|| self.build_definition_index(interner))
            .get(&file)
    }

    fn build_definition_index(&self, interner: &Interner) -> DefinitionIndex {
        let units = self
            .units
            .iter()
            .filter_map(|unit| Some((self.node(unit.root).span.file, unit.name?)));
        let nodes = self.nodes.iter().filter_map(|node| {
            let target = match node.kind {
                NodeKind::Module | NodeKind::Block | NodeKind::Param => node,
                NodeKind::Assign if node.child_len > 0 => {
                    self.node(self.edges[node.child_start as usize])
                }
                _ => return None,
            };
            let name = match target.payload {
                Payload::Name(name) => name,
                Payload::Cid(cid) => *self.cid_names.get(cid as usize)?,
                _ => return None,
            };
            Some((node.span.file, name))
        });
        let mut index = DefinitionIndex::default();
        for (file, name) in units.chain(nodes).collect::<HashSet<_>>() {
            let text = interner.resolve(name);
            let definitions = index.entry(file).or_default();
            definitions.name_hashes.insert(stable_symbol_hash(text));
            if !text.chars().all(is_js_identifier_continue) {
                definitions.compound_texts.insert(name);
            }
        }
        index
    }
}
