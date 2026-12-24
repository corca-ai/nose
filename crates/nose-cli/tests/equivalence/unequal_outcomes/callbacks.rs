use super::*;

pub(super) const APART: &[Pair] = &[
    (
        "return after a guard",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.filter(x => { if (x > 0) { return x < 10; } return false; }); }
         function g(xs: number[]) { return xs.filter(x => { if (x > 0) { return x < 10; } return true; }); }",
    ),
    (
        "rust closure with a guard",
        Lang::Rust,
        "fn f(xs: &[i32]) -> bool { xs.iter().any(|&x| { if x < 0 { return false; } x < 10 }) }
         fn g(xs: &[i32]) -> bool { xs.iter().any(|&x| { if x < 0 { return false; } x < 20 }) }",
    ),
    (
        "swift closure with a guard",
        Lang::Swift,
        "func f(_ xs: [Int]) -> [Int] { return xs.filter { x in if x < 0 { return false }; return x < 10 } }
         func g(_ xs: [Int]) -> [Int] { return xs.filter { x in if x < 0 { return false }; return x < 20 } }",
    ),
    (
        "java lambda with a guard",
        Lang::Java,
        "class T { long f(java.util.List<Integer> xs) { return xs.stream().filter(x -> { if (x < 0) { return false; } return x < 10; }).count(); }
         long g(java.util.List<Integer> xs) { return xs.stream().filter(x -> { if (x < 0) { return false; } return x < 20; }).count(); } }",
    ),
    (
        "value after an effect",
        Lang::Rust,
        "fn f(a: i32, log: &mut Vec<i32>) -> i32 { let b = if a > 3 { log.push(a); a * 2 } else { a }; b + 1 }
         fn g(a: i32, log: &mut Vec<i32>) -> i32 { let b = if a > 3 { log.push(a); a * 3 } else { a }; b + 1 }",
    ),
    (
        "statement whose value is dropped",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.filter(x => { x > 1; }); }
         function g(xs: number[]) { return xs.filter(x => x > 1); }",
    ),
    (
        "loop in a filter",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.filter(x => { let n = x; while (n > 9) { n = n - 7; } return n > 1; }); }
         function g(xs: number[]) { return xs.filter(x => { let n = x; return n > 1; }); }",
    ),
    (
        "loop in a map",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.map(x => { let n = x; while (n > 9) { n = n - 7; } return n; }); }
         function g(xs: number[]) { return xs.map(x => x); }",
    ),
    (
        "loop over another captured value",
        Lang::Rust,
        "fn f(a: i32, n: i32) -> i32 { let k = a + n; let b = if a > 3 { let mut c = a; while c > k { c -= k; } c } else { a }; b + 1 }
         fn g(a: i32, n: i32) -> i32 { let k = a * n; let b = if a > 3 { let mut c = a; while c > k { c -= k; } c } else { a }; b + 1 }",
    ),
    (
        "fold without a seed",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.reduce((a, x) => a + x * x); }
         function g(xs: number[]) { return xs.reduce((a, x) => a + x * x, 0); }",
    ),
];

pub(super) const EQUAL: &[Pair] = &[
    (
        "guard and ternary",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.filter(x => { if (x > 0) { return x < 10; } return false; }); }
         function g(xs: number[]) { return xs.filter(x => x > 0 ? x < 10 : false); }",
    ),
    (
        "guarded fold and loop",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.reduce((a, x) => { if (x < 0) { return a; } return a + x; }, 0); }
         function g(xs: number[]) { let s = 0; for (const x of xs) { if (!(x < 0)) { s += x; } } return s; }",
    ),
    (
        "same loop in a map",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.map(x => { let s = 0; for (const y of [1, 2, 3]) { s += y * x; } return s; }); }
         function g(ys: number[]) { return ys.map(q => { let t = 0; for (const y of [1, 2, 3]) { t += y * q; } return t; }); }",
    ),
    (
        "seeded fold and loop",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.reduce((a, x) => a + x * x, 0); }
         function g(xs: number[]) { let s = 0; for (const x of xs) { s += x * x; } return s; }",
    ),
    (
        "same fold without a seed",
        Lang::TypeScript,
        "function f(xs: number[]) { return xs.reduce((a, x) => a + x * x); }
         function g(ys: number[]) { return ys.reduce((s, y) => { return s + y * y; }); }",
    ),
    (
        "conditional post-increment",
        Lang::C,
        "int f(struct B *z) { if (z->p >= z->end) return 0; return *z->p++; }
         int g(struct B *z) { return z->p >= z->end ? 0 : *z->p++; }",
    ),
];
