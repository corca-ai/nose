//! Which object a variable holds, not only what it looks like.
//!
//! After `a = []; b = []` both variables have the value `[]`, but `a.append(x)` changes one of
//! them. An object keeps the plain value until something may have changed it. Equal objects are
//! numbered in the order in which they are read, so names and the order of declarations do not
//! matter. `d += e` in Python is the same question: it changes a list that others may hold.

use super::*;

/// `[value, number]`: an object that is not, or no longer, just any object with this value.
const OBJECT_TAG: u64 = 0x4F42_4A45_4354;
/// `[operation]`: `d += e` on something that may be changed in place.
const IN_PLACE_TAG: u64 = 0x494E_504C_4143;

/// The objects that variables hold at some point of the current path.
#[derive(Clone, Default)]
pub(super) struct Objects {
    /// The object of each variable that was assigned; a parameter has one of its own.
    held: FxHashMap<u32, Object>,
    /// Objects with equal values, in the order in which they were first read.
    read: Vec<ObjectRead>,
}

#[derive(Clone, Copy)]
struct ObjectRead {
    value: ValueId,
    object: Object,
    /// The number of effects before the first read. Later effects may have changed the object.
    since: u32,
}

fn equal_since(read: &[ObjectRead], value: ValueId, object: Object) -> Option<u32> {
    let same = |read: &&ObjectRead| read.value == value && read.object == object;
    read.iter().find(same).map(|read| read.since)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Object {
    id: u32,
    /// Made by `b = a` in a language where that copies a struct.
    copy: bool,
}

impl Objects {
    /// After `if`: what the branch `other` read or assigned counts as well.
    pub(super) fn join(&mut self, other: &Self) {
        for &read in &other.read {
            if equal_since(&self.read, read.value, read.object).is_none() {
                self.read.push(read);
            }
        }
        for (&cid, &object) in &other.held {
            self.held.entry(cid).or_insert(object);
        }
    }
}

impl<'a> Builder<'a> {
    /// Note that the variable `cid` was assigned what `source` evaluates to.
    pub(super) fn hold_object(&mut self, cid: u32, source: NodeId) {
        let from = self.assigned_variable(source);
        let copies = self.assignment_copies();
        let object = match from {
            Some(from) if !copies => self.object_of(from),
            _ => {
                self.next_object += 1;
                Object {
                    id: self.next_object,
                    copy: from.is_some(),
                }
            }
        };
        self.reads.objects.held.insert(cid, object);
    }

    /// The variable whose object `x = <source>` passes on: `y`, or `y` in `x = y = []`.
    fn assigned_variable(&self, source: NodeId) -> Option<u32> {
        match (self.il.kind(source), self.il.node(source).payload) {
            (NodeKind::Var, Payload::Cid(cid)) => Some(cid),
            (NodeKind::Assign, _) => self.assigned_variable(*self.il.children(source).first()?),
            _ => None,
        }
    }

    /// Whether `value` may be the object that `cid` holds, as in `b = []`, `b or c` and
    /// `b if c else d`.
    fn can_pass_on(&self, value: NodeId, cid: u32) -> bool {
        let kids = self.il.children(value);
        let parts = match (self.il.kind(value), self.il.node(value).payload) {
            (NodeKind::BinOp, Payload::Op(Op::And | Op::Or)) => kids,
            (NodeKind::If, _) => kids.get(1..).unwrap_or_default(),
            (NodeKind::Block, _) => kids.last().map_or(&[][..], std::slice::from_ref),
            _ => return self.assigned_variable(value) == Some(cid),
        };
        parts.iter().any(|&part| self.can_pass_on(part, cid))
    }

    fn object_of(&self, cid: u32) -> Object {
        let unassigned = Object {
            id: u32::MAX - cid,
            copy: false,
        };
        let held = self.reads.objects.held.get(&cid);
        held.copied().unwrap_or(unassigned)
    }

    /// Whether `b = a` makes a second object where `a` is a struct or an array.
    fn assignment_copies(&self) -> bool {
        matches!(
            self.il.meta.lang,
            Lang::C | Lang::Go | Lang::Rust | Lang::Swift
        )
    }

    /// What tells the object in the variable `cid` apart from others with the same `value`, or 0
    /// for the first one as long as nothing can have changed it.
    pub(super) fn object_number(&mut self, cid: u32, value: ValueId) -> u32 {
        let new = matches!(self.nodes[value as usize].op, ValOp::Seq(_) | ValOp::Hof(_));
        let object = self.object_of(cid);
        // `struct s d;` or `b = a`.
        let is_struct = self.assignment_copies() && (object.copy || self.is_null_value(value));
        if !(new || is_struct && self.stores_into(cid)) {
            return 0;
        }
        let effects = self.reads.effects();
        let read = &mut self.reads.objects.read;
        let mut equal = read.iter().filter(|read| read.value == value);
        let count = equal.clone().count();
        let known = equal.position(|read| read.object == object);
        let changed = equal_since(read, value, object).is_some_and(|since| since < effects);
        if known.is_none() {
            read.push(ObjectRead {
                value,
                object,
                since: effects,
            });
        }
        let number = known.unwrap_or(count) as u32 * 2 + u32::from(object.copy);
        number * 2 + u32::from(changed)
    }

    pub(super) fn numbered_object(&mut self, value: ValueId, number: u32) -> ValueId {
        if number == 0 {
            return value;
        }
        let number = self.int_const(number);
        self.mk(ValOp::Opaque(OBJECT_TAG), vec![value, number])
    }

    /// Whether the function stores to a field or an element of the variable `cid`.
    fn stores_into(&mut self, cid: u32) -> bool {
        if self.stored_variables.is_none() {
            let scope = self.function_around_unit();
            let mut stored = FxHashSet::default();
            self.collect_stored(scope, &mut stored);
            self.stored_variables = Some(stored);
        }
        let stored = self.stored_variables.as_ref();
        stored.is_some_and(|stored| stored.contains(&cid))
    }

    fn collect_stored(&self, node: NodeId, stored: &mut FxHashSet<u32>) {
        let kids = self.il.children(node);
        let changed = match (self.il.kind(node), kids.first()) {
            (NodeKind::Assign, Some(&target)) => Some(target),
            // `b.append(x)` changes a Swift array, which `b = a` copied.
            (NodeKind::Call, Some(&callee)) if self.il.meta.lang == Lang::Swift => Some(callee),
            _ => None,
        };
        if let Some(cid) = changed.and_then(|target| self.variable_below(target)) {
            stored.insert(cid);
        }
        for &kid in kids {
            self.collect_stored(kid, stored);
        }
    }

    /// `a` in `a.x` and `a[i].y`.
    fn variable_below(&self, place: NodeId) -> Option<u32> {
        let mut base = place;
        while matches!(self.il.kind(base), NodeKind::Field | NodeKind::Index) {
            base = *self.il.children(base).first()?;
        }
        match (self.il.kind(base), self.il.node(base).payload) {
            (NodeKind::Var, Payload::Cid(cid)) if base != place => Some(cid),
            _ => None,
        }
    }

    fn function_around_unit(&self) -> NodeId {
        let root = self.unit_root.unwrap_or(self.il.root);
        self.param_domain_scope(root).unwrap_or(root)
    }

    /// Python's `d |= e` changes the dictionary, set or list that `d` names. Keep that visible
    /// unless `d` is a number, a string or an object that nothing else holds.
    pub(super) fn change_in_place(&mut self, assign: NodeId, cid: u32, result: ValueId) {
        if self.il.meta.lang != Lang::Python || !self.is_compound(assign) {
            return;
        }
        let value = self.il.children(assign)[1];
        let operand = self.il.children(value)[1];
        if self.is_plain_literal(operand) || self.is_own_or_plain(cid) {
            return;
        }
        let change = self.mk(ValOp::Opaque(IN_PLACE_TAG), vec![result]);
        self.push_effect(change);
    }

    /// `d += e` lowers to `d = d + e`, where the sum has the span of the whole statement.
    fn is_compound(&self, assign: NodeId) -> bool {
        let value = self.il.children(assign)[1];
        let span = self.il.node(assign).span;
        if self.il.kind(value) != NodeKind::BinOp
            || self.il.children(value).len() != 2
            || self.il.node(value).span != span
        {
            return false;
        }
        let source = self.il.source.as_deref().map_or(&[][..], |s| s.bytes());
        let text = source.get(span.start_byte as usize..span.end_byte as usize);
        let is_name = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || !c.is_ascii();
        let mut after = text.unwrap_or_default().iter().skip_while(|c| is_name(c));
        let operator = after.by_ref().take_while(|c| **c != b'=');
        let operator = operator.copied().collect::<Vec<u8>>();
        let operator = operator.trim_ascii();
        !operator.is_empty() && operator.iter().all(|c| b"+-*/%&|^<>@".contains(c))
    }

    fn is_plain_literal(&self, node: NodeId) -> bool {
        self.il.kind(node) == NodeKind::Lit
            && !matches!(self.il.node(node).payload, Payload::Lit(LitClass::Null))
    }

    /// Whether every value the variable starts with is a number or a string, or a new object
    /// that the function does not hand to anything else.
    fn is_own_or_plain(&mut self, cid: u32) -> bool {
        let scope = self.inline_stack.last().copied();
        if let Some(&known) = self.plain_variables.get(&(scope, cid)) {
            return known;
        }
        let scope = scope.unwrap_or_else(|| self.function_around_unit());
        let mut uses = VariableUses::default();
        self.collect_uses(scope, cid, &mut uses);
        let domain = self.param_domain.get(&cid);
        let plain_parameter = domain.is_some_and(|domain| {
            domain.is_integer_or_number()
                || domain.is_string()
                || *domain == DomainEvidence::Boolean
        });
        let plain = if uses.is_parameter {
            plain_parameter && !uses.starts_unknown
        } else {
            uses.starts && !uses.starts_unknown && (!uses.starts_as_object || !uses.is_handed_on)
        };
        self.plain_variables
            .insert((self.inline_stack.last().copied(), cid), plain);
        plain
    }

    fn names_inside(&self, node: NodeId, cid: u32) -> bool {
        self.il.node(node).payload == Payload::Cid(cid)
            || self
                .il
                .children(node)
                .iter()
                .any(|&kid| self.names_inside(kid, cid))
    }

    fn collect_uses(&self, node: NodeId, cid: u32, uses: &mut VariableUses) {
        let kids = self.il.children(node);
        let names = |node: NodeId| {
            self.il.kind(node) == NodeKind::Var && self.il.node(node).payload == Payload::Cid(cid)
        };
        match self.il.kind(node) {
            NodeKind::Param => uses.is_parameter |= self.il.node(node).payload == Payload::Cid(cid),
            NodeKind::Assign if kids.len() == 2 => {
                uses.is_handed_on |= self.can_pass_on(kids[1], cid);
                if names(kids[0]) && !self.is_compound(node) {
                    uses.starts = true;
                    match self.il.kind(kids[1]) {
                        NodeKind::Lit => uses.starts_unknown |= !self.is_plain_literal(kids[1]),
                        NodeKind::BinOp | NodeKind::Seq | NodeKind::HoF => {
                            uses.starts_as_object = true;
                        }
                        _ => uses.starts_unknown = true,
                    }
                } else if self.il.kind(kids[0]) == NodeKind::Seq {
                    let mut written = Vec::new();
                    crate::variable_writes::written_variables(self.il, kids[0], &mut written);
                    uses.starts_unknown |= written.contains(&cid);
                }
            }
            NodeKind::Loop if kids.len() >= 3 => {
                let mut written = Vec::new();
                crate::variable_writes::written_variables(self.il, kids[0], &mut written);
                uses.starts_unknown |= written.contains(&cid);
            }
            NodeKind::Call if matches!(self.il.node(node).payload, Payload::Builtin(_)) => {}
            // A function that is called later sees the change.
            NodeKind::Lambda => {
                uses.is_handed_on |= kids.iter().any(|&kid| self.names_inside(kid, cid));
            }
            NodeKind::Call | NodeKind::Seq | NodeKind::KwArg => {
                uses.is_handed_on |= kids.iter().any(|&kid| self.can_pass_on(kid, cid));
            }
            _ => {}
        }
        for &kid in kids {
            self.collect_uses(kid, cid, uses);
        }
    }
}

/// How a function uses one variable.
#[derive(Default)]
struct VariableUses {
    is_parameter: bool,
    starts: bool,
    starts_as_object: bool,
    starts_unknown: bool,
    is_handed_on: bool,
}
