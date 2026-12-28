//! The contracts by the hashes that evidence records hold. Every use of a record looks them up, and
//! to write out and hash all the keys takes long, so each table is made once.
use super::contract_ids::library_api_contract_ids;
use super::*;
use crate::library_api::contract_keys::library_api_contract_id_key;
use rustc_hash::FxHashMap;
use std::sync::{LazyLock, OnceLock};

struct Ids {
    by_hash: FxHashMap<u64, LibraryApiContractId>,
    hashes: FxHashMap<LibraryApiContractId, u64>,
}

static IDS: LazyLock<Ids> = LazyLock::new(|| {
    let mut ids = Ids {
        by_hash: FxHashMap::default(),
        hashes: FxHashMap::default(),
    };
    for id in library_api_contract_ids() {
        let hash = hash_of(id);
        ids.by_hash.entry(hash).or_insert(id);
        ids.hashes.insert(id, hash);
    }
    ids
});

type Callees = FxHashMap<(LibraryApiContractId, u64), LibraryApiCalleeContract>;

/// By the language.
static CALLEES: [OnceLock<Callees>; Lang::Html as usize + 1] =
    [const { OnceLock::new() }; Lang::Html as usize + 1];

fn hash_of(id: LibraryApiContractId) -> u64 {
    stable_symbol_hash(&library_api_contract_id_key(id))
}

pub fn library_api_contract_id_hash(id: LibraryApiContractId) -> u64 {
    let known = IDS.hashes.get(&id).copied();
    known.unwrap_or_else(|| hash_of(id))
}

pub(in crate::library_api) fn library_api_contract_id_from_hash(
    hash: u64,
) -> Option<LibraryApiContractId> {
    IDS.by_hash.get(&hash).copied()
}

pub(in crate::library_api) fn library_api_callee_contract_for_hash(
    lang: Lang,
    id: LibraryApiContractId,
    hash: u64,
) -> Option<LibraryApiCalleeContract> {
    let callees = CALLEES[lang as usize].get_or_init(|| {
        let mut callees = Callees::default();
        for &id in IDS.hashes.keys() {
            for callee in library_api_callee_contracts_for_id(lang, id) {
                let hash = library_api_callee_contract_hash(callee);
                callees.entry((id, hash)).or_insert(callee);
            }
        }
        callees
    });
    callees.get(&(id, hash)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A contract that the list lacks has no entry in the tables.
    #[test]
    fn every_contract_of_a_method_call_is_listed() {
        let languages = [
            Lang::Python,
            Lang::Rust,
            Lang::Java,
            Lang::Ruby,
            Lang::Swift,
        ];
        for lang in languages.into_iter().chain([Lang::Go, Lang::JavaScript]) {
            for &id in IDS.hashes.keys() {
                for callee in library_api_callee_contracts_for_id(lang, id) {
                    let hash = library_api_callee_contract_hash(callee);
                    let found = library_api_callee_contract_for_hash(lang, id, hash);
                    assert_eq!(found, Some(callee), "{id:?}");
                    let id_hash = library_api_contract_id_hash(id);
                    assert_eq!(library_api_contract_id_from_hash(id_hash), Some(id));
                }
            }
        }
    }
}
