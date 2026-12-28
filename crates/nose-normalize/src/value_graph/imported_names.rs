//! Where a file gets a name from.
use super::*;
use nose_il::DefinitionKind;

/// A name together with where the file gets it from, if it is an imported one.
pub(super) fn imported_name(il: &Il, interner: &Interner, name: Symbol) -> Option<u64> {
    // No other language imports a name into the scopes of a file.
    if matches!(il.meta.lang, Lang::C | Lang::Ruby) {
        return None;
    }
    let (file, inner) = il.name_scopes.split_first()?;
    let hash = interner.symbol_hash(name);
    let owner = match il.meta.lang {
        // `File::open` is of the imported `File`.
        Lang::Rust => interner.resolve(name).split_once("::"),
        Lang::Java => interner.resolve(name).split_once("\\new"),
        _ => None,
    };
    let owner = owner.map_or(hash, |(owner, _)| stable_symbol_hash(owner));
    // A field hides a static import, which may well be a method.
    if il.meta.lang == Lang::Java && inner.iter().any(|it| !it.definitions(owner).is_empty()) {
        return None;
    }
    let from = |scope: &nose_il::NameScope| {
        let mut definitions = scope.definitions(owner).iter();
        definitions.find_map(|it| match it.kind {
            DefinitionKind::Import(from) => Some(from),
            DefinitionKind::Type(from) if il.meta.lang == Lang::Java => Some(from),
            _ => None,
        })
    };
    // The modules of a file in Rust have their own imports.
    let modules = inner.iter().filter(|scope| scope.owner == 0);
    let of_module = || match il.meta.lang {
        Lang::Rust => modules.filter_map(from).reduce(nose_il::unread_hash),
        _ => None,
    };
    let from = from(file).or_else(of_module).or_else(|| {
        // Any other type of Java is one of the package, by the same name as if it were imported.
        let name = interner.resolve(name).trim_end_matches("\\new");
        let is_type = il.meta.lang == Lang::Java
            && name.starts_with(|c: char| c.is_uppercase())
            && name.contains(|c: char| c.is_lowercase())
            && !nose_il::is_language_name(Lang::Java, name);
        match file.beyond {
            nose_il::Beyond::From(package) if is_type => Some(nose_il::unread_hash(package, owner)),
            _ => None,
        }
    })?;
    Some(nose_il::unread_hash(hash, from))
}
