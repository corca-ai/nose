//! How much of what the product calls `exact` the oracle has compared.
//!
//! The units come from the product's own extraction, so units that the oracle cannot run, or does
//! not look at, count as well.
use super::{
    concrete_hosted, differing_behavior_inputs, same_domain_contract, same_observed_behavior,
    sort_disagreements, SoundnessDisagreement,
};
use crate::verify_collect::VerifyRec;
use nose_detect::ExactTerms;
use nose_il::Corpus;
use rayon::prelude::*;
use std::collections::HashMap;

/// Units that have an `exact` partner, by the best comparison with one of them. Pairs would be the
/// wrong measure: one group of a thousand equal HTML elements has half a million.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ExactPairs {
    /// Both ran on the same inputs and gave concrete results.
    pub(crate) compared: usize,
    /// Both ran on the same inputs, but a result is symbolic or the type of an input is unknown.
    pub(crate) compared_weakly: usize,
    pub(crate) not_compared: usize,
    /// Pairs with different concrete results that the gate on claimable units does not see.
    pub(crate) false_merges: Vec<SoundnessDisagreement>,
    /// Pairs that differ in the weak comparison.
    pub(crate) differing: Vec<SoundnessDisagreement>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Comparison {
    None,
    Weak,
    Concrete,
}

/// A unit that some other unit can be `exact` with.
struct ExactUnit<'a> {
    file: String,
    lines: (u32, u32),
    value: Vec<u64>,
    terms: ExactTerms,
    ran: Option<&'a VerifyRec>,
}

/// Units that behave alike in every comparison.
struct Class<'u, 'a> {
    first: &'u ExactUnit<'a>,
    size: usize,
}

impl ExactPairs {
    pub(crate) fn of(corpus: &Corpus, no_cfg_norm: bool, recs: &[VerifyRec]) -> Self {
        let options = nose_detect::DetectOptions {
            cfg_norm: !no_cfg_norm,
            // The value alone decides here.
            shape_features: false,
            minhash_k: 0,
            ..Default::default()
        };
        let mut ran = HashMap::new();
        for rec in recs {
            let place = (rec.file.as_str(), rec.start, rec.end, rec.fp.as_slice());
            ran.entry(place).or_insert(rec);
        }
        let units = corpus.files.par_iter().flat_map_iter(|il| {
            let units = nose_detect::units_of_file(il, &corpus.interner, &options);
            units.into_iter().filter_map(|unit| {
                let terms = ExactTerms::of(&unit)?;
                let lines = (unit.start_line, unit.end_line);
                let place = (unit.path.as_str(), lines.0, lines.1, unit.value.as_slice());
                Some(ExactUnit {
                    ran: ran.get(&place).copied(),
                    file: unit.path,
                    lines,
                    value: unit.value,
                    terms,
                })
            })
        });
        Self::count(&units.collect::<Vec<_>>())
    }

    pub(crate) fn total(&self) -> usize {
        self.compared + self.compared_weakly + self.not_compared
    }

    /// What the absence of a false merge means.
    pub(crate) fn verdict(&self) -> &'static str {
        if self.total() == 0 {
            "NOTHING TO CHECK: the product reports no exact pair here"
        } else if self.compared + self.compared_weakly == 0 {
            "NOT CHECKED: no exact pair could be compared"
        } else if self.compared == 0 {
            "NO DIFFERENCE FOUND, but no exact pair could be compared by its results"
        } else if !self.differing.is_empty() {
            "SOUND: no false merges among the pairs compared by result; see the traces below"
        } else {
            "SOUND: no false merges among the compared pairs ✓"
        }
    }

    fn count(units: &[ExactUnit<'_>]) -> Self {
        let mut by_value: HashMap<&[u64], Vec<&ExactUnit<'_>>> = HashMap::new();
        for unit in units {
            by_value.entry(&unit.value).or_default().push(unit);
        }
        let mut pairs = Self::default();
        for members in by_value.into_values().filter(|members| members.len() > 1) {
            let classes = classes(&without_nested(members));
            let mut best: Vec<Option<Comparison>> = vec![None; classes.len()];
            for (i, a) in classes.iter().enumerate() {
                if a.size > 1 {
                    best[i] = best[i].max(pairs.compare(a.first, a.first));
                }
                for (j, b) in classes.iter().enumerate().skip(i + 1) {
                    let comparison = pairs.compare(a.first, b.first);
                    best[i] = best[i].max(comparison);
                    best[j] = best[j].max(comparison);
                }
            }
            for (class, best) in classes.iter().zip(best) {
                match best {
                    Some(Comparison::Concrete) => pairs.compared += class.size,
                    Some(Comparison::Weak) => pairs.compared_weakly += class.size,
                    Some(Comparison::None) => pairs.not_compared += class.size,
                    None => {}
                }
            }
        }
        sort_disagreements(&mut pairs.false_merges);
        sort_disagreements(&mut pairs.differing);
        pairs
    }

    /// `None` when the product does not call the two `exact`. Notes a difference.
    fn compare(&mut self, a: &ExactUnit<'_>, b: &ExactUnit<'_>) -> Option<Comparison> {
        if !a.terms.agree(b.terms) {
            return None;
        }
        let (Some(first), Some(other)) = (a.ran, b.ran) else {
            return Some(Comparison::None);
        };
        if !same_domain_contract(first, other) {
            return Some(Comparison::None);
        }
        let concrete = concrete_hosted(first) && concrete_hosted(other);
        if !same_observed_behavior(first, other) {
            let disagreement = SoundnessDisagreement {
                a: first.loc.clone(),
                b: other.loc.clone(),
                differing_inputs: differing_behavior_inputs(first, other),
            };
            if !concrete {
                self.differing.push(disagreement);
            } else if !(first.claimable && other.claimable) {
                self.false_merges.push(disagreement);
            }
        }
        Some(match concrete {
            true => Comparison::Concrete,
            false => Comparison::Weak,
        })
    }
}

/// A function and its only statement are one piece of code, not a pair. Of the two, one that ran
/// is kept.
fn without_nested<'u, 'a>(mut members: Vec<&'u ExactUnit<'a>>) -> Vec<&'u ExactUnit<'a>> {
    members.sort_by_key(|unit| (&unit.file, unit.lines.0, std::cmp::Reverse(unit.lines.1)));
    let mut kept: Vec<&ExactUnit<'_>> = Vec::new();
    for unit in members {
        match kept.last_mut() {
            Some(last) if last.file == unit.file && unit.lines.1 <= last.lines.1 => {
                if last.ran.is_none() && unit.ran.is_some() {
                    *last = unit;
                }
            }
            _ => kept.push(unit),
        }
    }
    kept
}

fn classes<'u, 'a>(members: &[&'u ExactUnit<'a>]) -> Vec<Class<'u, 'a>> {
    let alike = |a: &ExactUnit<'_>, b: &ExactUnit<'_>| {
        let ran_alike = match (a.ran, b.ran) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                same_domain_contract(a, b)
                    && concrete_hosted(a) == concrete_hosted(b)
                    && a.claimable == b.claimable
                    && same_observed_behavior(a, b)
            }
            _ => false,
        };
        a.terms == b.terms && ran_alike
    };
    let mut classes: Vec<Class<'_, '_>> = Vec::new();
    for &unit in members {
        match classes.iter_mut().find(|class| alike(class.first, unit)) {
            Some(class) => class.size += 1,
            None => classes.push(Class {
                first: unit,
                size: 1,
            }),
        }
    }
    classes
}

#[cfg(test)]
mod tests {
    use super::super::tests::{behavior, rec};
    use super::*;
    use nose_normalize::Value;

    /// The terms of a plain function.
    fn terms() -> ExactTerms {
        let interner = nose_il::Interner::new();
        let source = b"def f(a, b):\n    return a * 2 + b * 3\n";
        let il = nose_frontend::lower_source(
            nose_il::FileId(0),
            "a.py",
            source,
            nose_il::Lang::Python,
            &interner,
        )
        .unwrap();
        let units = nose_detect::units_of_file(&il, &interner, &Default::default());
        units.iter().find_map(ExactTerms::of).unwrap()
    }

    fn unit(line: u32, terms: ExactTerms, ran: Option<&VerifyRec>) -> ExactUnit<'_> {
        ExactUnit {
            file: "a.py".into(),
            lines: (line, line),
            value: vec![1],
            terms,
            ran,
        }
    }

    #[test]
    fn units_count_by_their_best_comparison() {
        let terms = terms();
        let one = rec("one", &[1], behavior(Value::Int(1)), true, 7, &[]);
        let two = rec("two", &[1], behavior(Value::Int(1)), true, 7, &[]);
        let trace = rec("trace", &[1], behavior(Value::Sym(1)), true, 7, &[]);
        let units = [Some(&one), Some(&two), Some(&trace), None, None];
        let units: Vec<_> = (1..).zip(units).map(|(l, r)| unit(l, terms, r)).collect();

        let pairs = ExactPairs::count(&units);

        let counts = (pairs.compared, pairs.compared_weakly, pairs.not_compared);
        assert_eq!(counts, (2, 1, 2));
        assert_eq!(pairs.differing.len(), 1);
        assert!(pairs.false_merges.is_empty());
        assert!(!pairs.verdict().contains('✓'));
    }

    #[test]
    fn results_that_differ_fail_the_gate_even_outside_the_claimable_units() {
        let terms = terms();
        for claimable in [false, true] {
            let one = rec("one", &[1], behavior(Value::Int(1)), claimable, 7, &[]);
            let two = rec("two", &[1], behavior(Value::Int(2)), claimable, 7, &[]);
            let pairs =
                ExactPairs::count(&[unit(1, terms, Some(&one)), unit(2, terms, Some(&two))]);
            // The gate on claimable units reports the pair itself.
            assert_eq!(pairs.false_merges.len(), usize::from(!claimable));
            let gate = super::super::classify_verify_soundness(&[one, two]);
            assert_eq!(gate.false_merges.len(), usize::from(claimable));
        }
    }

    #[test]
    fn a_unit_inside_another_is_no_partner() {
        let terms = terms();
        let mut outer = unit(1, terms, None);
        outer.lines = (1, 5);
        assert_eq!(ExactPairs::count(&[outer, unit(3, terms, None)]).total(), 0);
    }
}
