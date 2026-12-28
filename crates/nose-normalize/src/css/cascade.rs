//! Which properties set a common longhand, so that their order in a rule matters.

/// Whether two different properties may set the same longhand. A wrong `true` costs only the
/// order independence of the two; there is no wrong `false` for the shorthands known here.
pub(super) fn may_overlap(a: &str, b: &str) -> bool {
    // An unexpanded statement such as `@apply` or `@include` may set anything.
    if a.starts_with('@') || b.starts_with('@') {
        return true;
    }
    if a.starts_with("--") || b.starts_with("--") {
        return false;
    }
    let (a, b) = (unprefixed(a), unprefixed(b));
    // Two spellings of one property: `-webkit-transform` and `transform`.
    if a == b {
        return true;
    }
    covers(a, b) || covers(b, a) || share_a_side(a, b) || share_an_axis(a, b)
}

/// The property name without a vendor prefix, and under its current name.
pub(super) fn unprefixed(property: &str) -> &str {
    let name = property
        .strip_prefix('-')
        .and_then(|rest| rest.split_once('-'))
        .map_or(property, |(_, name)| name);
    match name {
        "grid-gap" => "gap",
        "grid-row-gap" => "row-gap",
        "grid-column-gap" => "column-gap",
        "word-wrap" => "overflow-wrap",
        "page-break-before" => "break-before",
        "page-break-after" => "break-after",
        "page-break-inside" => "break-inside",
        _ => name,
    }
}

/// Whether `shorthand` sets `property`: by name (`margin` and `margin-top`), or by the table.
fn covers(shorthand: &str, property: &str) -> bool {
    let is_within = |outer: &str| {
        property
            .strip_prefix(outer)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    };
    let others: &[&str] = match shorthand {
        "all" => return !matches!(property, "direction" | "unicode-bidi"),
        "columns" => &["column-width", "column-count"],
        "flex-flow" => &["flex-direction", "flex-wrap"],
        "font" => &["line-height"],
        "gap" => &["row-gap", "column-gap"],
        "grid-area" => &["grid-row", "grid-column"],
        "place-content" => &["align-content", "justify-content"],
        "place-items" => &["align-items", "justify-items"],
        "place-self" => &["align-self", "justify-self"],
        "white-space" => &["text-wrap"],
        _ => &[],
    };
    is_within(shorthand) || others.iter().any(|other| is_within(other))
}

/// The box sides (or corners) a property sets, and what it sets there.
struct Sides<'a> {
    group: &'a str,
    aspects: u8,
    /// `top`, `right`, `bottom`, `left`.
    physical: u8,
    /// `block-start`, `block-end`, `inline-start`, `inline-end`.
    logical: u8,
}

fn share_a_side(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (sides(a), sides(b)) else {
        return false;
    };
    // Which physical side a logical one is depends on the writing mode.
    let mixed = (a.physical != 0 && b.logical != 0) || (a.logical != 0 && b.physical != 0);
    a.group == b.group
        && a.aspects & b.aspects != 0
        && (mixed || a.physical & b.physical != 0 || a.logical & b.logical != 0)
}

fn sides(property: &str) -> Option<Sides<'_>> {
    const GROUPS: [&str; 5] = [
        "scroll-margin",
        "scroll-padding",
        "margin",
        "padding",
        "inset",
    ];
    let of = |group, aspects, side: &str| {
        let (physical, logical) = side_bits(side)?;
        Some(Sides {
            group,
            aspects,
            physical,
            logical,
        })
    };
    if matches!(property, "top" | "right" | "bottom" | "left") {
        return of("inset", 1, property);
    }
    if let Some(corner) = property
        .strip_prefix("border")
        .and_then(|p| p.strip_suffix("-radius"))
    {
        return of("border-radius", 1, corner.trim_start_matches('-'));
    }
    if let Some(rest) = property.strip_prefix("border") {
        let (side, aspects) = [("-color", 1), ("-style", 2), ("-width", 4)]
            .into_iter()
            .find_map(|(suffix, aspect)| Some((rest.strip_suffix(suffix)?, aspect)))
            .unwrap_or((rest, 7));
        return of("border", aspects, side.trim_start_matches('-'));
    }
    let group = GROUPS
        .into_iter()
        .find(|group| property.starts_with(group))?;
    of(group, 1, property[group.len()..].trim_start_matches('-'))
}

fn side_bits(side: &str) -> Option<(u8, u8)> {
    Some(match side {
        "" => (15, 15),
        "top" | "top-left" => (1, 0),
        "right" | "top-right" => (2, 0),
        "bottom" | "bottom-right" => (4, 0),
        "left" | "bottom-left" => (8, 0),
        "block" => (0, 3),
        "inline" => (0, 12),
        "block-start" | "start-start" => (0, 1),
        "block-end" | "start-end" => (0, 2),
        "inline-start" | "end-start" => (0, 4),
        "inline-end" | "end-end" => (0, 8),
        _ => return None,
    })
}

/// `width` and `inline-size`, `overflow-x` and `overflow-inline`: one names a physical axis,
/// the other a logical one, and the writing mode decides whether they are the same.
fn share_an_axis(a: &str, b: &str) -> bool {
    let (Some((a, a_is_logical)), Some((b, b_is_logical))) = (axis(a), axis(b)) else {
        return false;
    };
    a == b && a_is_logical != b_is_logical
}

fn axis(property: &str) -> Option<(&str, bool)> {
    [
        ("inline-size", true),
        ("block-size", true),
        ("width", false),
        ("height", false),
        ("-inline", true),
        ("-block", true),
        ("-x", false),
        ("-y", false),
    ]
    .into_iter()
    .find_map(|(suffix, is_logical)| Some((property.strip_suffix(suffix)?, is_logical)))
}

#[cfg(test)]
mod tests {
    use super::may_overlap;

    #[test]
    fn properties_that_set_a_common_longhand_overlap() {
        for (a, b) in [
            ("margin", "margin-top"),
            ("margin-inline", "margin-left"),
            ("inset", "top"),
            ("inset-block-start", "bottom"),
            ("border-top", "border-color"),
            ("border-block", "border-left-width"),
            ("border-radius", "border-top-left-radius"),
            ("border-start-end-radius", "border-top-left-radius"),
            ("font", "line-height"),
            ("flex-flow", "flex-direction"),
            ("gap", "row-gap"),
            ("grid-gap", "column-gap"),
            ("grid-area", "grid-row-start"),
            ("columns", "column-count"),
            ("place-items", "align-items"),
            ("all", "color"),
            ("-webkit-transform", "transform"),
            ("-webkit-mask", "mask-image"),
            ("min-width", "min-inline-size"),
            ("overflow-x", "overflow-block"),
            ("@apply", "color"),
        ] {
            assert!(may_overlap(a, b) && may_overlap(b, a), "{a} / {b}");
        }
    }

    #[test]
    fn independent_properties_do_not_overlap() {
        for (a, b) in [
            ("margin-top", "margin-bottom"),
            ("margin-block-start", "margin-inline-end"),
            ("margin", "padding"),
            ("top", "left"),
            ("border-top", "border-bottom"),
            ("border-top-color", "border-top-width"),
            ("border-color", "border-radius"),
            ("border-top-left-radius", "border-top-right-radius"),
            ("width", "height"),
            ("width", "min-inline-size"),
            ("columns", "column-gap"),
            ("all", "--color"),
            ("all", "direction"),
            ("font-size", "line-height"),
        ] {
            assert!(!may_overlap(a, b) && !may_overlap(b, a), "{a} / {b}");
        }
    }
}
