//! The functions whose meaning is being found, each used by the one before it.
//!
//! Functions that use each other have no meaning of their own. Which of them is asked for first
//! must not matter, so all functions of such a circle are found, as Tarjan's algorithm does it.
use rustc_hash::FxHashMap;

#[derive(Default)]
pub(super) struct Following {
    /// The first byte of each function, and the place of the first one here that it reaches.
    open: Vec<(u32, usize)>,
    /// Functions of a circle that is not complete, with the same place.
    waiting: FxHashMap<u32, usize>,
}

impl Following {
    pub(super) fn depth(&self) -> usize {
        self.open.len()
    }

    pub(super) fn is_last(&self, function: u32) -> bool {
        self.open.last().is_some_and(|&(last, _)| last == function)
    }

    /// Whether `function` is being followed. The last one here reaches it.
    pub(super) fn meets(&mut self, function: u32) -> bool {
        let is_function = |&(open, _): &(u32, usize)| open == function;
        let place = self.open.iter().position(is_function);
        if let Some(place) = place.or(self.waiting.get(&function).copied()) {
            self.reach(place);
        }
        place.is_some()
    }

    fn reach(&mut self, place: usize) {
        if let Some((_, first)) = self.open.last_mut() {
            *first = place.min(*first);
        }
    }

    pub(super) fn enter(&mut self, function: u32) {
        self.open.push((function, usize::MAX));
    }

    /// Leave the last function. Says whether it uses itself by way of another one.
    pub(super) fn leave(&mut self) -> bool {
        let Some((function, first)) = self.open.pop() else {
            return false;
        };
        let place = self.open.len();
        if first < place {
            self.waiting.insert(function, first);
            self.reach(first);
        } else {
            self.waiting.retain(|_, &mut first| first < place);
        }
        first <= place
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which functions are found to be in a circle if `from` is asked for first.
    fn in_circles(uses: &[&[u32]], from: u32) -> Vec<bool> {
        fn follow(uses: &[&[u32]], at: u32, state: &mut Following, known: &mut Vec<Option<bool>>) {
            state.enter(at);
            for &next in uses[at as usize] {
                if !state.is_last(next) && !state.meets(next) && known[next as usize].is_none() {
                    follow(uses, next, state, known);
                }
            }
            known[at as usize] = Some(state.leave());
        }
        let mut state = Following::default();
        let mut known = vec![None; uses.len()];
        let count = uses.len() as u32;
        for at in (0..count).map(|at| (at + from) % count) {
            if known[at as usize].is_none() {
                follow(uses, at, &mut state, &mut known);
            }
        }
        known.into_iter().map(|it| it == Some(true)).collect()
    }

    #[test]
    fn circles_do_not_depend_on_the_order() {
        let uses: [&[u32]; 7] = [&[2, 1], &[2], &[0], &[3, 0], &[5], &[4, 6], &[]];
        let circles = [true, true, true, false, true, true, false];
        for from in 0..uses.len() as u32 {
            assert_eq!(in_circles(&uses, from), circles, "from {from}");
        }
    }
}
