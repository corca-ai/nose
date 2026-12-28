//! What a property's value may hold, where that decides which spellings are equal.

/// Whether a color name in the value of `property` is a color, and not a name that the author
/// chose, as in `animation-name: tan`.
pub(super) fn takes_color(property: &str) -> bool {
    [
        "color",
        "background",
        "border",
        "outline",
        "shadow",
        "text-stroke",
    ]
    .iter()
    .any(|part| property.contains(part))
        || matches!(
            property,
            "fill" | "stroke" | "column-rule" | "text-decoration" | "text-emphasis"
        )
}

/// Properties whose value is an integer, where `1.0` is invalid.
pub(super) fn is_integer_property(property: &str) -> bool {
    matches!(
        property,
        "z-index" | "order" | "orphans" | "widows" | "column-count" | "-webkit-line-clamp"
    )
}

/// Properties where `0px` and `0` are not the same: they take a number and no length, or, in
/// `flex: 1 0`, read the bare zero as the shrink factor.
pub(super) fn keeps_zero_units(property: &str, tokens: usize) -> bool {
    matches!(
        property,
        "flex-grow" | "flex-shrink" | "opacity" | "font-weight"
    ) || (tokens < 3 && (property == "flex" || property.ends_with("-flex")))
}
