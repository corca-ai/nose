use super::super::prepare_import_resolution;
use nose_il::{stable_symbol_hash, FileId, Interner, Lang};

/// The rule before records were indexed by name: scan every record and accept
/// a match only when it is the only one.
#[test]
fn indexed_export_lookup_matches_linear_unique_scan() {
    let interner = Interner::new();
    let sources = [
        // Two providers of `crate::twice`, so its names are ambiguous.
        ("demo/src/twice.rs", "pub const LIMIT: i64 = 1;\n"),
        ("demo/src/twice/mod.rs", "pub const LIMIT: i64 = 2;\n"),
        ("demo/src/once.rs", "pub const LIMIT: i64 = 3;\n"),
        ("demo/src/other.rs", "pub const MAX: i64 = 4;\n"),
        // Another crate reuses the module and the name.
        ("away/src/once.rs", "pub const LIMIT: i64 = 5;\n"),
        ("one/tables.py", "LIMIT = 6\nMAX = 7\n"),
        ("two/tables.py", "LIMIT = 8\n"),
    ];
    let files = sources
        .iter()
        .enumerate()
        .map(|(idx, (path, src))| {
            let lang = if path.ends_with(".rs") {
                Lang::Rust
            } else {
                Lang::Python
            };
            crate::lower_source(FileId(idx as u32), path, src.as_bytes(), lang, &interner)
                .expect("lower provider")
        })
        .collect::<Vec<_>>();
    let prepared = prepare_import_resolution(&files, &interner);
    let (contexts, exports) = (&prepared.contexts, &prepared.exports);
    assert_eq!(exports.records().len(), 8);

    let (mut unique, mut ambiguous, mut missing) = (0, 0, 0);
    for importer in 0..files.len() {
        for module in [
            "crate::twice",
            "crate::once",
            "crate::other",
            "tables",
            "one.tables",
        ] {
            for name in ["LIMIT", "MAX", "ABSENT"] {
                let (module_hash, name_hash) =
                    (stable_symbol_hash(module), stable_symbol_hash(name));
                let matches = exports
                    .records()
                    .iter()
                    .filter(|record| {
                        record.exported_hash == name_hash
                            && contexts[record.binding.file_idx]
                                .module_matches_import_from(&contexts[importer], module_hash)
                    })
                    .map(|record| (record.binding.file_idx, record.binding.rhs))
                    .collect::<Vec<_>>();
                let expected = match matches.as_slice() {
                    [only] => {
                        unique += 1;
                        Some(*only)
                    }
                    [] => {
                        missing += 1;
                        None
                    }
                    _ => {
                        ambiguous += 1;
                        None
                    }
                };
                let found = exports
                    .get(contexts, importer, module_hash, name_hash)
                    .map(|binding| (binding.file_idx, binding.rhs));
                assert_eq!(
                    found, expected,
                    "{} imports {module}.{name}",
                    sources[importer].0
                );
            }
        }
    }
    assert!(unique > 0 && ambiguous > 0 && missing > 0);
}
