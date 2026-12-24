//! Unproven operations: position-free for ranking, distinct per unit for equality.
use crate::{retarget_units, units_of_file, DetectOptions, UnitFeat};
use nose_il::{FileId, Interner, Lang};

/// `items.includes` has an unknown receiver, so its result is unproven. In `both`, the
/// salted value also feeds a condition, a compacted formula and a loop recurrence.
const SOURCE: &str = "export function use(value, extra) {
  if (extra.includes(value)) { return value; }
  return value * extra;
}
export function both(items, value) {
  let total = 0;
  for (const item of items) { total += item.includes(value) ? 1 : 2; }
  return total > 3 && items.includes(value);
}
export function plain(value, extra) { return value * extra + 7; }
";

fn units(path: &str, file: u32, source: &str) -> Vec<UnitFeat> {
    let interner = Interner::new();
    let il = nose_frontend::lower_source(
        FileId(file),
        path,
        source.as_bytes(),
        Lang::JavaScript,
        &interner,
    )
    .unwrap();
    let options = DetectOptions {
        min_lines: 1,
        min_tokens: 1,
        ..Default::default()
    };
    let mut units = units_of_file(&il, &interner, &options);
    units.retain(|unit| unit.name.is_some());
    units
}

fn hashes(unit: &UnitFeat) -> Vec<u64> {
    let mut all = [&unit.value[..], &unit.returns, &unit.cond_sinks].concat();
    all.extend(unit.anchors.iter().map(|anchor| anchor.hash));
    all
}

#[test]
fn unproven_values_never_match_another_unit() {
    let first = units("a.js", 0, SOURCE);
    // The same index and offsets, which are all that a position can tell.
    let second = units("b.js", 0, SOURCE);
    for (a, b) in first.iter().zip(&second) {
        let name = a.name.as_deref().unwrap();
        if name == "plain" {
            assert!(a.review_value.is_none());
            assert_eq!(a.value, b.value, "proven copies still match");
            continue;
        }
        let unproven = &a
            .review_value
            .as_ref()
            .expect("unproven operation")
            .unproven;
        assert_ne!(a.value, b.value, "{name}");
        assert_ne!(a.returns, b.returns, "{name}");
        // Values shared by the two copies are the ones that need no assumption.
        let shared = hashes(a)
            .into_iter()
            .filter(|hash| hashes(b).contains(hash));
        assert!(shared.into_iter().all(|hash| !unproven.contains(&hash)));
        assert!(hashes(a).iter().all(|hash| !unproven.contains(hash)));
    }
}

#[test]
fn signatures_do_not_depend_on_file_order_offsets_or_path() {
    let moved = format!("// header\n\n{SOURCE}");
    let first = units("a.js", 0, SOURCE);
    let second = units("lib/b.js", 9, &moved);
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a.minhash, b.minhash);
        assert_eq!(a.signature_values(), b.signature_values());
    }
}

#[test]
fn retargeted_units_equal_units_extracted_at_the_new_path() {
    let mut moved = units("a.js", 0, SOURCE);
    retarget_units(&mut moved, "");
    retarget_units(&mut moved, "b.js");
    for (moved, fresh) in moved.iter().zip(&units("b.js", 4, SOURCE)) {
        assert_eq!(moved.path, fresh.path);
        assert_eq!(hashes(moved), hashes(fresh));
    }
}
