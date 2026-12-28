/// Directories that conventionally hold vendored, generated, or built code.
const GENERATED_DIRECTORIES: [&str; 9] = [
    "vendor",
    "third_party",
    "third-party",
    "deps",
    "node_modules",
    "dist",
    "build",
    "gen",
    "generated",
];

/// File-name markers of generated output, each with a `.` or a `_` in front.
const GENERATED_FILE_MARKERS: [&str; 6] = [
    ".min.",
    ".pb.",
    "_pb2",
    ".g.dart",
    ".d.ts", // TS ambient declarations: not extractable refactor targets (often generated)
    ".generated.",
];

/// Whether a path follows a vendored / generated / third-party convention.
///
/// Directory markers match whole path components, so `myvendor/` and `codegenerated/` stay
/// ordinary source. The path is judged as given: pass one relative to the analyzed root, or
/// the location of the checkout takes part in the answer.
pub fn is_generated_path(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path).as_bytes();
    has_directory(path, &GENERATED_DIRECTORIES)
        || (0..file.len())
            .filter(|&at| matches!(file[at], b'.' | b'_'))
            .any(|at| {
                let is_here = |marker: &&str| {
                    let text = file[at..].get(..marker.len());
                    text.is_some_and(|text| text.eq_ignore_ascii_case(marker.as_bytes()))
                };
                GENERATED_FILE_MARKERS.iter().any(is_here)
            })
}

/// Dependency or output code whose nested blocks are too costly to mine as separate units.
pub(crate) fn is_bulk_dependency_path(path: &str) -> bool {
    is_generated_path(path) || has_directory(path, &["external"])
}

fn has_directory(path: &str, names: &[&str]) -> bool {
    let mut components = path.split('/');
    components.next_back(); // the file itself
    components.any(|component| {
        let is_it = |name: &&str| name.eq_ignore_ascii_case(component);
        names.iter().any(is_it)
    })
}

#[cfg(test)]
mod tests {
    use super::{is_bulk_dependency_path, is_generated_path};

    #[test]
    fn directory_markers_match_whole_components() {
        for path in [
            "vendor/x.go",
            "a/vendor/x.go",
            "src/gen/api.py",
            "build/app.js",
            "web/dist/app.js",
            "Generated/Model.swift",
            "deps/lib.c",
            "a/Third_Party/x.c",
        ] {
            assert!(is_generated_path(path), "generated: {path}");
        }
        for path in [
            "src/myvendor/x.go",
            "src/codegenerated/x.py",
            "src/build.rs",
            "src/vendor",
            "src/builder/x.rs",
            "src/regen/x.rs",
        ] {
            assert!(!is_generated_path(path), "ordinary source: {path}");
        }
    }

    #[test]
    fn file_markers_match_the_file_name_only() {
        for path in [
            "a/app.min.js",
            "a/api.pb.go",
            "a/api_pb2.py",
            "a/x.d.ts",
            "a/App.Min.js",
        ] {
            assert!(is_generated_path(path), "generated: {path}");
        }
        assert!(!is_generated_path("site.min.d/app.js"));
    }

    #[test]
    fn bulk_dependency_paths_add_external_directories() {
        assert!(is_bulk_dependency_path("lib/external/x.js"));
        assert!(!is_generated_path("lib/external/x.js"));
    }
}
