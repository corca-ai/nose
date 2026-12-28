use super::support::*;

const DEPTH: u32 = 64;

fn param_var(b: &mut IlBuilder, cid: u32) -> NodeId {
    b.add(NodeKind::Var, Payload::Cid(cid), sp(10 + cid), &[])
}

fn neg(b: &mut IlBuilder, line: u32, value: NodeId) -> NodeId {
    b.add(
        NodeKind::UnOp,
        Payload::Op(Op::Neg),
        sp(1000 + line),
        &[value],
    )
}

fn bin(b: &mut IlBuilder, op: Op, line: u32, operands: [NodeId; 2]) -> NodeId {
    b.add(NodeKind::BinOp, Payload::Op(op), sp(2000 + line), &operands)
}

/// Special cases evaluate operands, reject the shape and hand over to a path that evaluates them
/// again. Without sharing that takes 2^DEPTH steps, so a regression shows up as a hang.
#[test]
fn nested_operands_are_evaluated_once_per_environment() {
    type Wrap = fn(&mut IlBuilder, u32, NodeId, NodeId) -> NodeId;
    let shapes: [(&str, Wrap); 3] = [
        ("a + -(inner)", |b, line, inner, a| {
            let negated = neg(b, line, inner);
            bin(b, Op::Add, line, [a, negated])
        }),
        ("a in (inner)", |b, line, inner, a| {
            bin(b, Op::In, line, [a, inner])
        }),
        ("-(inner + a)", |b, line, inner, a| {
            let sum = bin(b, Op::Add, line, [inner, a]);
            neg(b, line, sum)
        }),
    ];
    for (shape, wrap) in shapes {
        let interner = Interner::new();
        let mut b = IlBuilder::new(FileId(0));
        let mut root = param_var(&mut b, 0);
        for line in 0..DEPTH {
            let a = param_var(&mut b, 1);
            root = wrap(&mut b, line, root, a);
        }
        let il = finish_test_il(b, root, Lang::Python);
        let mut builder = Builder::new(&il, &interner);
        let x = builder.mk(ValOp::Input(0), Vec::new());
        let y = builder.mk(ValOp::Input(1), Vec::new());
        let env = FxHashMap::from_iter([(0, x), (1, y)]);
        let value = builder.eval(root, &env);
        assert!(
            builder.eval_memo.is_empty(),
            "{shape}: a frame outlived its environment"
        );
        // Values remembered for one environment must not answer for another.
        let swapped = FxHashMap::from_iter([(0, y), (1, x)]);
        assert_ne!(builder.eval(root, &swapped), value, "{shape}");
        assert_eq!(builder.eval(root, &env), value, "{shape}");
    }
}
