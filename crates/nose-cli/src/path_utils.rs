use anyhow::Result;
use nose_il::Corpus;
use std::path::{Component, Path, PathBuf};

/// Borrow a slice of owned `PathBuf`s as `&Path` references — the form the detection entry
/// points take. Used by every analysis/refactor subcommand that holds its input paths as a
/// `Vec<PathBuf>`.
pub(crate) fn paths_as_refs(paths: &[PathBuf]) -> Vec<&Path> {
    paths.iter().map(|p| p.as_path()).collect()
}

/// Warn (to stderr) when discovery turned up nothing, so a mistyped path or an
/// unsupported tree doesn't masquerade as "no duplication found". Returns true if
/// the corpus is empty (caller may choose to stop early).
pub(crate) fn warn_if_empty(corpus: &Corpus, paths: &[PathBuf]) -> bool {
    if corpus.files.is_empty() {
        warn_no_files(paths);
        return true;
    }
    false
}

/// Render `file` relative to `cwd` when it sits underneath it; otherwise leave it
/// as-is (an absolute path outside cwd is more useful whole than mangled).
pub(crate) fn relativize(file: &str, cwd: &Path) -> String {
    Path::new(file)
        .strip_prefix(cwd)
        .ok()
        .and_then(|p| p.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| file.to_string())
}

pub(crate) fn relativize_loc(loc: &mut nose_detect::Loc, cwd: &Path) {
    map_loc_paths(loc, |file| Some(relativize(file, cwd)));
}

/// Rewrite every path a location carries; `None` leaves that path alone.
pub(crate) fn map_loc_paths(loc: &mut nose_detect::Loc, rewrite: impl Fn(&str) -> Option<String>) {
    if let Some(file) = rewrite(&loc.file) {
        loc.file = file;
    }
    let body = loc.copied_body.as_mut();
    let in_body = body.and_then(|body| body.enclosing_unit.as_mut());
    for parent in loc.enclosing_unit.as_mut().into_iter().chain(in_body) {
        if let Some(file) = rewrite(&parent.file) {
            parent.file = file;
            parent.refresh_unit_key();
        }
    }
}

/// An absolute root as spelled from the working directory. `/` as a working directory (a
/// container default) is no anchor for the tree below it.
pub(crate) fn relative_to_cwd<'a>(root: &'a Path, cwd: &Path) -> Option<&'a Path> {
    cwd.parent()?;
    root.strip_prefix(cwd).ok()
}

/// Spell absolute roots below the working directory relative to it, so `nose query $PWD/src`
/// and `nose query src` analyze identically.
pub(crate) fn cwd_relative_roots(roots: &[&Path]) -> Vec<PathBuf> {
    let cwd = std::env::current_dir().ok();
    roots
        .iter()
        .map(|root| {
            let relative = cwd.as_deref().and_then(|cwd| relative_to_cwd(root, cwd));
            match relative {
                Some(relative) if relative.as_os_str().is_empty() => PathBuf::from("."),
                Some(relative) => relative.to_path_buf(),
                None => root.to_path_buf(),
            }
        })
        .collect()
}

/// Stderr notice that discovery found nothing — so a mistyped path or unsupported
/// tree doesn't masquerade as "no duplication found".
/// A named path that doesn't exist is a usage error, not an empty analysis: a typo'd
/// path in a CI gate must fail loudly instead of passing on a 0-file report.
/// "Exists but contains no supported files" stays a warning (`warn_no_files`).
pub(crate) fn require_paths_exist(paths: &[PathBuf]) -> Result<()> {
    let missing: Vec<String> = paths
        .iter()
        .filter(|p| !p.exists())
        .map(|p| p.display().to_string())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    anyhow::bail!("path does not exist: {}", missing.join(", "))
}

pub(crate) fn warn_no_files(paths: &[PathBuf]) {
    let joined = paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    eprintln!(
        "warning: no supported source files found under: {joined}\n  \
         (supported extensions: py/pyi, js/jsx/mjs/cjs, ts/tsx/mts/cts, go, rs, java, c/h, rb, swift, css, vue/svelte/html/htm, md/markdown)"
    );
}

/// Make a path absolute and collapse dot components without requiring it to exist.
/// Callers that need physical containment must also resolve symlinks.
pub(crate) fn absolute_lexical(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut cleaned = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                cleaned.pop();
            }
            other => cleaned.push(other.as_os_str()),
        }
    }
    Some(cleaned)
}

/// Quote one shell word for runnable CLI navigation, including embedded apostrophes.
/// A path as a SARIF `uri`, which is an RFC 3986 reference: `#`, `%`, spaces and non-ASCII
/// bytes are percent-encoded, and an absolute path becomes a `file:` URI.
pub(crate) fn file_uri(path: &str) -> String {
    let absolute = Path::new(path).is_absolute();
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    let mut uri = String::with_capacity(path.len());
    if absolute {
        uri.push_str(if path.starts_with('/') {
            "file://"
        } else {
            "file:///"
        });
    }
    for byte in path.bytes() {
        // A colon in a relative reference would read as a scheme.
        if byte.is_ascii_alphanumeric()
            || b"/-._~!$&'()*+,;=@".contains(&byte)
            || (byte == b':' && absolute)
        {
            uri.push(byte.into());
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// [`shell_quote`] only when the shell would otherwise change the word.
pub(crate) fn shell_word(value: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:,@%+".contains(c);
    let safe = value
        .chars()
        .enumerate()
        .all(|(index, c)| plain(c) || (index > 0 && matches!(c, '~' | '=')));
    if safe && !value.is_empty() {
        value.into()
    } else {
        shell_quote(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_encode_only_what_a_reference_cannot_hold() {
        for (path, uri) in [
            ("src/a-b_c.py", "src/a-b_c.py"),
            ("../a+b/(x)/@y.py", "../a+b/(x)/@y.py"),
            ("a:b/c d#1?.py", "a%3Ab/c%20d%231%3F.py"),
            ("50%25/é.py", "50%2525/%C3%A9.py"),
        ] {
            assert_eq!(file_uri(path), uri);
        }
        #[cfg(unix)]
        assert_eq!(file_uri("/a b/c:d.py"), "file:///a%20b/c:d.py");
    }

    #[test]
    fn shell_words_are_quoted_only_when_needed() {
        for plain in [".", "crates/a-b_c", "id=0a1b", "a~b"] {
            assert_eq!(shell_word(plain), plain);
        }
        for (word, quoted) in [
            ("", "''"),
            ("my app", "'my app'"),
            ("~x", "'~x'"),
            ("a>1", "'a>1'"),
            ("it's", "'it'\"'\"'s'"),
        ] {
            assert_eq!(shell_word(word), quoted);
        }
    }
}
