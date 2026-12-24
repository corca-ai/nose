use super::*;

/// Python async iteration/context protocol boundaries must stay distinct even
/// when both units are already inside an async function. This pins the
/// `async for`/`async with` source-protocol boundaries themselves rather than
/// relying on the outer `async def` boundary.
#[test]
fn query_mode_semantic_rejects_unproven_python_async_protocol_lifecycle_convergence() {
    let project = TempProject::new("py_async_protocol_lifecycle_boundary");
    project.write(
        "async_for.py",
        "async def first(xs):\n    async for x in xs:\n        return x\n    return None\n",
    );
    project.write(
        "sync_for.py",
        "async def first(xs):\n    for x in xs:\n        return x\n    return None\n",
    );
    project.write(
        "async_with.py",
        "async def use(cm):\n    async with cm:\n        return 1\n",
    );
    project.write(
        "sync_with.py",
        "async def use(cm):\n    with cm:\n        return 1\n",
    );

    let json = project.query_semantic_min_json();
    for pair in [
        ["async_for.py", "sync_for.py"],
        ["async_with.py", "sync_with.py"],
    ] {
        assert!(
            !family_contains_all(&json, &pair),
            "Python async lifecycle protocol boundary must not merge with the sync form for {pair:?}: {json}"
        );
    }
}

/// The loop is also a unit of its own, and that unit has to include the `async`.
#[test]
fn an_async_loop_differs_from_the_plain_loop_as_a_block() {
    let project = TempProject::new("py_async_loop_block");
    let function = |name: &str, keyword: &str| {
        format!(
            "async def {name}(xs, out):\n    {keyword} x in xs:\n        y = x.a * 5 + x.b\n        out.push(y - 2, x.c * 3)\n    return out.{name}\n"
        )
    };
    project.write("async_for.py", &function("first", "async for"));
    project.write("sync_for.py", &function("second", "for"));
    project.write("other_sync_for.py", &function("third", "for"));

    let json = project.query_semantic_min_json();
    assert!(
        !family_contains_all(&json, &["async_for.py", "sync_for.py"]),
        "`async for` must not equal `for`: {json}"
    );
    assert!(
        family_contains_all(&json, &["sync_for.py", "other_sync_for.py"]),
        "equal plain loops still match: {json}"
    );
}

#[test]
fn query_mode_semantic_rejects_unproven_python_async_comprehension_convergence() {
    let project = TempProject::new("py_async_comprehension_boundary");
    project.write(
        "async_comp.py",
        "async def collect(xs):\n    return [x async for x in xs]\n",
    );
    project.write(
        "sync_comp.py",
        "async def collect(xs):\n    return [x for x in xs]\n",
    );

    let json = project.query_semantic_min_json();
    assert!(
        !family_contains_all(&json, &["async_comp.py", "sync_comp.py"]),
        "Python async comprehension protocol boundary must not merge with sync comprehension: {json}"
    );
}
