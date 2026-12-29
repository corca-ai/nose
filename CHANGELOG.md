# Changelog

All notable changes to nose are documented here. Format loosely follows
[Keep a Changelog](https://keepachangelog.com/); pre-1.0, so minor versions may
break.

## [Unreleased]

## [0.23.0] - 2026-12-28

### Upgrading from 0.22

nose finds more in this release, and its `exact` is stricter. The same code gives another report.

| If you use | What happens | What to do |
|---|---|---|
| `--fail-on new` with a baseline | It can fail although your code is the same. | Review what is new, then run the same command with `--write-baseline` instead of `--fail-on new`. The old file still works until then. |
| `--fail-on any` | It can fail where it passed: the default list is about a third longer. | Fix or [ignore](docs/structured-ignores.md) what is new, or start with a [baseline](docs/continuous-integration.md#baselines--incremental-adoption). |
| `family_id` in `nose.ignore.json` | All ids are different. An old one still applies until the lines of the code move. | Run `nose query` once. It prints the new id for each old one that still applies. |
| A script that reads the exit status | An error, such as a missing file, is now 2. Only a gate that found something is 1. | Handle 2 as an error. |
| A script that keeps family or member ids | All ids are different. | Collect them again. |
| `--cache-dir` | The cache is rebuilt once. | Nothing. |
| A semantic pack that allows only versions below 0.23.0 | nose exits with an error that names the pack. | Check the pack, raise `compatibility.nose`, and write its [lock](docs/semantic-packs.md) again if you use one. |

### All changes

- Keep a family accepted if every line of it is source that a baseline has accepted and nobody has
  changed, also if another version of nose groups it differently. A baseline now also records the
  version that wrote it, and `--fail-on new` says if it was another one. Existing files stay valid.
- Keep accepted duplicates accepted when their lines move. One line added at the top of a file used
  to make `--fail-on new` report all of its duplicates again. Existing baselines work without being
  written again. One more copy in the same file is still reported.
- Keep them accepted as well when their file is renamed, moved or split. A copy of a file that is
  still there is reported.
- Family ids now stand for the source and no longer for line numbers, so an entry of
  `nose.ignore.json` stays valid when lines are added above. All ids are different from before.
  Entries with an old id still apply as long as the lines are the same, and nose prints the new id
  for each. If a gate fails, nose also names the entries whose id names no family any more.
- Exit with 2 instead of 1 if nose cannot do its work, such as for a missing baseline or a wrong
  path. 1 now always means that a requested gate found something.
- Record the settings of the analysis in a baseline, and name the ones that differ if
  `--fail-on new` fails.
- Bind self-duplication approvals to region content and ownership instead of
  source positions. Unrelated line shifts retain approval; changed bodies need
  review even at unchanged positions. Keep new, missing and budget checks.
- Cross-compile an x86_64 Windows GNU release archive on Linux, and run it on Windows before each
  release.
- Reuse complete `--save-analysis` results with `--cache-dir` when all source
  contents, membership, analysis settings and the engine are unchanged.
  Large captures can skip repeated feature loading and global comparison.
- Never reuse cached results of another version of nose. Each cache key now holds a digest of the
  sources nose is built from. Before, a number had to be raised by hand for each change of the
  analysis, and a missed one brought back old results.
- Fix `exact` claims for functions that differ in what happens around a point that can suspend or
  leave the function (`await`, `yield`, Rust's `?`, Swift's `try`): a value read, a call or a
  division before or after it.
- Fix `exact` claims for functions that differ only in the name of a local variable, if other code
  sees that name: `locals()`, `eval`, `dir()`, Ruby's `binding`, a C macro with `#v`, Rust's
  `dbg!` and `stringify!`.
- Fix `exact` claims for functions with the same source if a name in it stands for something else at
  each place: a Python default or decorator whose variable is set again in between, and a C or Rust
  macro that is defined again, also one that another macro uses.
- Fix `exact` claims that mixed up a local variable with something outside of the same name. A
  variable of a block, lambda or loop now has its name only there (`xs.map(a => a.go()); a`), in Java
  and Ruby a call `max(a, b)` no longer counts as the variable `max`, and a variable that only an
  inner function reads is compared too.
- Fix `exact` claims for functions that use a constant or function of another type in each file,
  such as `K / 2` with `const K float64 = 3` and with `const K = 3`, and for Rust closures that
  differ in `move` if they change what they capture.
- Fix `exact` claims for code that differs in what lowering read without a trace: the end of a Rust
  block that drops a guard, a guard that lives as long as its statement, `defer` in Swift's
  `do { }`, the suffix of `1u16`, `#ifdef` and `#ifndef`, Java's `assert`, Python's `is` and `==`,
  `a || b` as a number in C, a Go array that `q := a` copies, `x => { a: 1 }` and `x => ({ a: 1 })`,
  Ruby's `"a": 1` and `"a" => 1`, and a file that sets `JSON.parse`.
- Fix `exact` claims for classes whose methods differ in the order or number of their calls, for
  a call in a loop that is made once more after it, for a division that can fail before a call, and
  for `xs[p.y] = p.h()` in Python and Rust, where the right side runs first.
- Report `if (c) return a; return b` and `return c ? a : b` as `exact` also when `a` or `b` calls
  something.
- Show a family that repeats something within one place, also if that place as a whole is like
  another one. The larger family used to hide it.
- Show duplicates that were folded away under an entry about something else. An overlapping family
  is now folded only under a visible one that shows at least half of the lines at at least half of
  its places. Before, two common places were enough, also through a chain of other folded families,
  so a family of 66 places could disappear behind one that showed two of them, and a copy of 100
  lines behind a helper of nine lines in it.
- Find a copy that starts within another copy, and keep copies of a part of a function apart from
  copies of all of it. Both used to end up in one family of places with little in common, which
  the default list leaves out.
- The default list holds more families than before, about a third more in 18 projects, so
  `--fail-on any` can fail where it passed.
- Show only the copied lines of functions that start alike and go on differently. Such a family used
  to cover all of the functions, and the default list left it out for having too little in common.
- Rank copies of two or three lines, such as constructors, lower. The order counts the lines that a
  helper saves, and now leaves out the two that the helper needs itself.
- Reduce cold-analysis proof lookup overhead with faster internal span and
  lexical indexes and direct resolution of positional evidence ids. Preserve
  sparse/duplicate-id precedence and live dependency validation.
- Fix `exact` claims for units that differ only in what the normalized code leaves out:
  parameter, return and local types, default values, `*rest` and keyword-only parameters,
  constructed Go types and JSX event handlers. nose now records all source text that lowering
  did not read and compares it before it claims `exact`. Such pairs are still reported as
  `similar`. Existing caches are rebuilt once.
- Find copies whose called functions, members or types were renamed. `near` compared these names
  as text, against its documentation. On five projects, 73 % instead of 54 % of the copies
  in a test set are found and none is lost.
- Report more equal functions as `exact`: two functions in the same scope of one file that use
  the same names from outside, such as an imported function nose does not know. Before, one such
  name ruled out the claim. In 45 projects this adds about 230 groups to 5,500.
- Report functions and methods with the same source in the same scope of one file as `exact`, also
  when they use constructs nose does not model, such as macros or closures with effects. Functions
  that keep state of their own, use their own name or line, or have a decorator are left out.
- Fix `exact` claims for functions that make the same calls in another order and keep the results
  in variables first (`a = g(x); b = h(x)` and `b = h(x); a = g(x)`), for Go's `len` of a string,
  which counts bytes, against lengths in characters, and for Python functions with a default value
  that they keep, such as `seen=[]`.
- Report JavaScript and Ruby functions as `exact` when they differ in the names of parameters
  without types and use names from outside, and Python's `return a, b` and `return (a, b)`.
- Fix `exact` claims for C and Go code that differs only in `&` or `*` before a field or an
  element (`return &e->d` and `return e->d`), for JavaScript and TypeScript code that differs
  only in `new` before an imported name, for text that a grammar does not accept, such as the type
  in Swift's `x: __owned String`, and for Java array parameters with different
  element types (`byte[]` and `char[]`).
- Fix `exact` claims for Go functions that differ only in a returned value after the first
  (`return x, true` and `return x, false`).
- Fix `exact` claims for code that uses two different outer variables with equal initial values,
  such as two lists that start empty (`befores.append(x)` and `afters.append(x)`). The initial
  value now stands for the variable only if the file does nothing but read it; a Swift `var`
  never qualifies.
- Fix `exact` claims for operators whose one operand changes what the other one reads
  (`n++ < n` and `n > n++`, `a[0]++ * a[0]` and `a[0] * a[0]++`).
- Fix `exact` claims for functions that differ in when a value is read, stored or changed: a field,
  an outer variable, `*p` or an element read before or after a call; a list that two loops fill;
  Python's `xs += [c]` and `xs = xs + [c]`; the order of calls and assignments in a `try` body that a
  handler can see; a variable that only one branch sets; and a store to a variable that an earlier
  closure reads (`t.on(() => b); b = 2`). A call now also counts as a possible change of a variable
  whose address was stored (`q = &p; fill(q)`) or that an inner function assigns.
- Report far more equal functions as `exact`. nose refused the claim for a call on anything but a
  variable (`a.b().c()`, `xs[0].f()`, `f(x)(y)`), `await`, `yield`, Rust's `?`, Swift's `try`, literals
  with escapes, C's `sizeof`, `x in xs` of an unknown collection, and Python's unpacking, slices,
  `@classmethod`, `@staticmethod` and `@property`. It now models them. In 11 projects nose
  now refuses 33 % instead of 64 % of the functions before it compares them.
- Fix `exact` claims for functions that use a name from an import relative to their file
  (`from .a import go`, `import "./a"`, `use super::a`) and stand in different directories, for
  Rust paths through different imported modules of one name, for C functions with a `static`
  local variable, and for JavaScript's `const g = a.k; g(x)` and `a.k(x)`, which differ in `this`.
- Report Python and JavaScript functions as `exact` across files if the names they use from outside
  are names of the language, such as `isinstance` or `JSON`, and across the classes of one file.
  Python functions with the same decorators in the same scope can be `exact` too.
- Fix `exact` claims for functions that store to variables of the same name in different files or
  functions.
- Fix `exact` claims for Rust code that differs in `&` or `*` before an argument or the object of
  a method, such as `(*a).clone()` and `a.clone()`.
- Report more equal functions as `exact` across files and types. nose now looks up what an outer name
  stands for: an import, a constant, a function or macro of the file, a field of the type, or a name
  of the language or package. Functions that nose cannot model in full, and very small ones, are
  `exact` if their source is the same and each name in it stands for the same. In 12 projects,
  3,700 `exact` groups become 4,900.
- Fix `exact` claims for C and Go functions that call a function which each file only declares, such
  as `void handle(FILE *);`. Its body can be another one in each program.
- Fix `exact` claims for Python functions whose default values name something else in each file
  (`def f(a, k=LIMIT)`).
- Read `import { f } from "a"` and `import { f, g } from "a"` alike, and the same in Python. A name
  was only resolved if its statement imported nothing else.
- Tell the names of an unpacking loop apart: `for x, y in a` gave both the same value, so uses of
  `x` and `y` looked alike in `near` as well.
- Read hexadecimal, octal and binary literals beyond a digit as their value in more languages, so
  `0xFF` and `255` match, and tell Swift's `try`, `try?` and `try!`, and `yield` and `yield from`,
  apart.
- Fix `exact` claims for functions that differ in the attributes or names in JSX, a condition of
  `#if`, the sign or an escape of a default value, the direction of a loop, Python's
  `raise ... from` and `try ... else`, a character and a string (`'a'` and `"a"`), or the blocks and
  grouping inside a nested body that nose does not model.
- Report functions as `exact` that test the opposite condition with swapped branches
  (`if not x: return a` before `return b`, and `if x: return b` before `return a`) for any type.
- Read a Go `return` without values as a return of the named results. Functions that assign them
  differently counted as `exact`, and `return` and `return n` did not match.
- Compare more outer names by what they refer to: classes in `catch` and `rescue`, paths in Rust
  macros and format strings, names in Ruby, and `Set` or `Map` tables that a file sets once.
- Fix `exact` results that depended on the order of the functions in a file, if some of them call
  each other or themselves.
- Fix cached results that could show another one of two nested tags with the same lines.
- Score and group candidates with less work, and more of it on all threads. Conditions of `exact`
  claims are only worked out for functions whose value another function has too.
- Keep a proven `exact` pair visible when a similar copy exists: the pair is now also reported
  as a family of its own instead of only as part of a `similar` family.
- Fix analysis that never finished on short nested source: runs of `-` or `+`,
  nested compound assignments and updates, long `??` chains, chains of operators
  without a core operator (`@`, `>>>`), and nested signed sums or membership tests.
  Work now grows linearly with nesting. The same holds for a `match`, `switch`, `case`, `if let`,
  destructuring or chained comparison inside the value that another one tests; 22 levels used to
  take gigabytes of memory.
- Analyze very large single files faster: same-file definitions, evidence records and
  direct call targets are now looked up by key instead of by scanning the file for each
  call. A Python file with 4,000 small functions took 4.8 s instead of 21 s of CPU time.
  Results are unchanged.
- Fix gates that passed when they should not: a failing `--fail-on` no longer exits 0
  when the reader closes the pipe, and `base=` no longer misses divergent edits because
  of git diff settings, `-diff` attributes or file names that git quotes.
- Fix cached and `--watch` results that differed from a clean run: unproven copies
  reported as exact, results that depended on file order or offsets, and missed changes
  to local C headers, test or dependency directories, semantic-pack locks and new Go
  package imports. Existing caches are rebuilt once.
- Fix a `--watch` crash on projects with Vue, Svelte or HTML files, and notice
  `.git/info/exclude`.
- Fix path handling: a checkout below a directory named `build`, `vendor` or `tests` no
  longer counts as generated or test code; `nose.ignore.json` paths match in the `base=`
  view from a subdirectory; `at=FILE:LINE` opens the named file; printed follow-up
  commands quote their roots; SARIF locations are percent-encoded URIs, with `file://`
  for absolute paths.
- Fix baselines for sources that are not valid UTF-8, generated-header detection in files
  over 64 KiB with non-ASCII text, and `base=REF --format markdown`.
- Fix `nose-ignore` above Python and Ruby classes and Rust attributes. It only counts in
  comments and no longer affects the next function.
- Fix `<script>` and `<style>` extraction after a regex with a quote, an uppercase closing
  tag, a self-closing block or an HTML template. `lang="tsx"` uses the TSX grammar, and
  blocks that hold data are not analyzed as JavaScript.
- Stop reporting an imported constant as a copy of the file that defines it.
- Fix exact matches between functions that behave differently because a construct was
  dropped or simplified on the way in:
  - All C-family languages: `switch` fallthrough, `default` order and `break`, `do`/`while`,
    labels, `goto`, octal literals, comments inside parentheses, and the value of `i++`.
  - JavaScript and TypeScript: `?.`, spread arguments, tagged templates and generators.
  - Java: casts, `instanceof` types, constructed classes, `catch` types, `finally`, resources,
    `synchronized`, `yield` and `for` loops with several updates.
  - Go and C: parallel assignment, type assertions, conversions, variadic calls, results of
    multi-value calls, C casts, and `#if`/`#else` arms.
  - Swift: `else`, `guard`, comma conditions, `for ... where`, `repeat`, `switch` exits, tuple
    bindings, `catch` patterns, optional chaining, one-sided ranges, `inout` arguments and
    properties written without `self.`.
  - Ruby: `unless`, `until`, `rescue` types, `ensure`, `&.`, splats, block arguments, instance,
    class and global variables, `defined?`, heredoc text, and values of `break` and `next`.
  - Rust: `let ... else`, casts, labels, `break` values, positional patterns, names bound by a
    pattern, struct types and fields, `[x; n]`, `static mut`, and operators inside macros.
  - Python: `m[i, j]`, exception types, `finally`, `for ... else`, `global` and `nonlocal` names, and `case`
    patterns with several elements, a sign or a guard.
- Fix exact matches that ignored part of the behavior during normalization: loop updates that
  only the loop reads, values that a compared loop, `if` or `try` leaves behind, `and`/`or`
  guards in another order, indices that do not cover the collection, nested loops over one
  collection, `continue` in a `for` loop, `try` against plain sequences, callback bodies after
  their first statement, folds without a seed, operands with side effects in another order,
  Python and Ruby `|` on collections, conditions used as Booleans or as `1`/`0`, defaults that
  are computed eagerly or lazily, the source of a `len(...)`, float minimum and maximum,
  integer constants beyond 64 bits, and values read by closures and spreads.
- Fix exact matches between functions that call something a different number of times or on the
  other side of an effect, that read a field, element or length before and after a statement
  that changes it, or that differ in an unused lookup or division that can fail.
- Do not read a field, global or outer variable as a constant when another function changes it:
  with `size = 10` and a method that sets `size`, `size * k` counted as an exact copy of `10 * k`.
  Stores to a Java field without `this.`, a Go package variable or an outer JavaScript variable
  are kept; they used to vanish like stores to an unused local.
- Group Swift and Python expressions by the operator precedence of the language: `a && b || c`,
  `w & mask == 0` and `-a + b` in Swift, `a & b ^ c` in Python. Chains with a custom Swift operator
  next to others are never reported as exact. Keep Swift `nil` in tuples, blocks, patterns and
  interpolations, and count `&+=` on a property without `self.` as a store.
- Fix exact matches between loops that count or repeat a constant over different collections,
  between an `async for` and a plain `for`, and between a value read before and after its variable is
  rebound: by a loop, a `with`, `except` or `catch` name, an assignment inside an expression, a
  closure, or an `&x` argument in C, Go, Rust and Swift.
- Fix exact matches between JSX, Vue, Svelte or HTML fragments that differ in a condition, loop
  source, component name or rendered whitespace, and between CSS rules that differ in `!important`,
  the order of overlapping properties, nested rules, at-rules, commas, strings, `@apply` or an
  earlier Tailwind `--value(..)` declaration.
- C: keep stores to globals and `static` locals, and calls of functions known only by a prototype;
  functions that differ there no longer match exactly. In C, Go, JavaScript and TypeScript, a
  variable declared in a block no longer hides a store to an outer variable of the same name.
- Java and C: a number suffix is part of the value. `1L << n` no longer matches `1 << n` exactly, nor
  `x * 0.1f` `x * 0.1`. JavaScript `for await` no longer matches `for ... of`, and Go and C literals
  keep their field names.
- In Rust, Swift, Go and JavaScript/TypeScript, an inner variable with the name of an outer one no
  longer counts as the same variable, and a Go or JavaScript store to an outer variable is kept when
  a block in the function declares the same name. Functions with different results were reported as
  exact copies.
- Rust functions that take different parts of a tuple or struct parameter are no longer equal, and
  `except name:` in Python compares the variable, not its spelling.
- HTML, Vue, Svelte, JSX and CSS files that are not UTF-8: values that differ only in bytes that do
  not decode are no longer equal.
- Exact matching no longer treats a variable as its initial value when another file can store to it:
  Java fields that are neither `final` nor `private`, Go package variables, and C globals that are
  neither `const` nor `static`.
- Python: `except*` differs from `except`, every caught type counts, and a set differs from a list.
  Rust: the explicit types of a method call count, so `parse::<i8>()` differs from `parse::<u8>()`.
- Do not treat names declared without a value as equal: C prototypes, Go `var` declarations and
  Java fields.
- Report the equal arms of two `switch`, `match` or `case` statements at their own lines, not at
  those of the whole statement.
- Compare the whole statement when a loop, `if`, `try` or `do` block is matched on its own.
  `for (i = 0; …)` counted as an exact copy of `for (i = 1; …)`, `if x := first(); …` of
  `if x := last(); …`, and two `do` loops with one condition matched whatever their bodies did.
- Do not list a family again when a larger one covers all of its copies at places other than the
  larger family's first.
- Fix Markdown duplicates: `exact` now needs the same text, code and link targets; adding copies no
  longer hides a family; a `#` line inside a code fence is no heading; sections are found inside much
  longer ones and in mixed scripts; and `removable` counts only what is shared.
- Report a broken source file that sends the parser into endless error recovery, instead of
  never finishing. One such Rust line was enough to block a whole scan.
- Analyze large Java, JavaScript and Rust files faster: `this.field` types, shadowed names, test
  functions and struct fields are collected once per file.
- Analyze functions with thousands of assignments and comparisons faster: one function with 4,000 of
  each takes about 40 % of the CPU time it took.
- Analyze deeply nested JavaScript callbacks without re-reading the inner ones at every level: a file
  with 400 levels took 4.7 s and takes 0.1 s.
- **Changed:** unknown `surface=`, `lang=` and `group=` values, empty filter values and
  blank `--exclude` globs are errors. `reinvented` rejects filters, gates and report
  formats that it cannot apply. `file=` selects by the exact path of the representative
  copy, like `group=file`; use `path~` for substrings.
- **Changed:** families that lie wholly in vendored or generated paths (`vendor/`, `deps/`,
  `node_modules/`, `dist/`, `build/`, `gen/`, `*.min.*`, …) are listed as `surface=generated` with
  `all`; they used to be dropped without a trace. A directory counts only by its whole name, at
  any level: a top-level `deps/` now does, `myvendor/` no longer does.
- **Changed:** `lines`, `dup` and the five-line minimum of a `copy-paste` family count the lines of
  the copied run, not of the function or file around it.
- Keep copies visible that a larger, looser family covers. When the larger one was `shallow` or
  `hidden`, the default list showed neither. Twelve equal lines in two otherwise different functions
  could go missing that way.
- Find copy-paste that an unrelated place masked. Each fragment was compared only with the first
  place that starts like it; now with up to eight. A copy that goes on longer than an earlier one is
  reported in full, and a run no longer overlaps its own copy in repeated code.
- Score `near` candidates and compare Markdown sections faster, with the same results.
- Keep the same one of a method and its body, which have the same lines, with and without a cache.
- `nose verify` says how many of the units that nose calls `exact` it has compared, including
  functions that are `exact` because they use the same outer names. It no longer prints `SOUND`
  when no results were compared, and lists `exact` pairs whose symbolic traces differ apart from
  the other leads.
- Update `serde` to 1.0.230 and `serde_json` to 1.0.157, which fix RUSTSEC-2026-0649,
  RUSTSEC-2026-0650 and RUSTSEC-2026-0659. The previous `serde` release was withdrawn.
- Projects with large generated pages, such as API documentation in HTML, take less time to rank and
  score. The results are the same.
- Read each syntax tree once into a compact list, and build the tables of library functions once per
  run. Seven projects take about 20 % fewer CPU instructions than with
  0.22.1, although more is compared. The results are the same.
- Analyze projects with less work, above all large Java projects: `near` gives up a pair as soon as
  it cannot reach the threshold, each file is walked once for most checks, surfaces are
  classified once, and to find runs of JS and TS imports only the start of a file is parsed again.
  The results are the same.
- Fix `exact` claims for functions that differ in what runs or when: a call whose result nothing
  uses, in a condition or a loop; a call before or after a loop, `break` or `if`; what ends the inner
  and what the outer of two loops; the order of nested loops over two sources; a read before or after
  a store in the same iteration or branch; and text joined in another order.
- Fix `exact` claims for functions whose local variable only unread text names, such as a variable
  that a Java anonymous class uses or a Go constant in an array type.
- Fix `exact` claims for functions that differ in a Rust attribute the language does not define
  (`#[retry(3)]`, `#[tokio::test(flavor = "multi_thread")]`), or in where the name of a Java
  annotation or Rust attribute comes from, and for a Java static import that a class of the file
  hides. `@Nullable` and the like say nothing about what a method does and no longer count.
- Report functions as `exact` that differ only in a variable that nothing reads, and in an early
  `return` in one or the other branch of an `if`.
- Lower the type of a C declaration such as `item_t *a = b;` as a type, not as a second variable.
- Fix `exact` claims for functions that differ in what fails and when: `xs[i]`, `a / b` or a field of
  something that may be null before or after a call, what a handler or `finally` then sees, and calls
  on one side of `and`, `or` or a conditional expression.
- Fix `exact` claims for functions that differ in what a name stands for: an import whose name is
  only used inside an argument, a closure or an anonymous class; a Rust type with other
  `impl` blocks; what a called function calls in turn, and long called functions; another
  version of a Java class with the same name; and functions with one name in several Go programs of a
  directory.
- Report functions as `exact` that are compared as written and differ in comments, layout or the names
  of local variables, and more functions with `assert`, `async` or `defer` in them.
- Read C variables of an inner block as variables of their own, and an assignment as a value.
- Read files with CRLF line ends or a byte order mark like any other.
- Fix three ends of the whole run by one file: Ruby text of more than 255 bytes right after `<<`
  (`out <<"..."`), a `#[test]` with nothing after it, and `{:w$}` after some characters in a Rust
  format.
- Fix analysis that took minutes for a chain of Go or C calls that take `&x`, for many `n++` and for
  many `a = b && f(a)` in one function.

## [0.22.1] - 2026-11-22

- Skip repeated JS/TS function-body shadowing scans when the file prefix is
  valid UTF-8 and contains no binding. Preserve function-local shadowing when
  earlier bytes cannot be decoded. (#1016)

## [0.22.0] - 2026-11-16

- Add `nose query --include-inline-suppressed` to analyze units marked with
  `nose-ignore`, including live reports, JSON, watch, and saved comparisons (#1014).
  Default queries still respect inline markers; other admission and reporting
  filters remain unchanged. Cache identities bind the policy, and saved analysis
  profiles record `inline-suppression=respect|include`. Recapture both sides with
  `include` when enforcing duplicate growth regardless of source markers.

## [0.21.1] - 2026-11-13

- Build Apple Silicon release archives on the supported macOS 15 runner.

- Update the zstd dependency family to patched releases for RUSTSEC-2026-0391,
  RUSTSEC-2026-0398, RUSTSEC-2026-0403, and RUSTSEC-2026-0410.

- Preserve string content at delimiter boundaries, including Ruby and JavaScript
  string fragments. Keep undecoded prefixed/escaped literals opaque rather than
  aliasing their source spelling with a different string value (#1003). Distinguish
  Ruby symbols from strings while retaining static-name shadowing guards.
- Preserve evaluation and truthiness of trailing continue and empty-branch guards
  through normalization and value-graph extraction (#1005).
  Keep Python loop-else, deletion, synchronous context managers, and assertions
  exact-ineligible until their effects are modeled (#1004).
- Report byte-identical admitted source files in semantic and near queries with
  a copy-paste witness, including files consisting of small functions (#1009).
- Preserve identical Markdown families across candidate frequency caps (#999),
  and use script-aware token counts for prose admission (#1002).
- Support Markdown-only and empty-root watch sessions (#1000). Commit each watch
  revision and release its disk lease between revisions so cache budget maintenance
  and explicit administration can run safely (#1001). Invalidate affected caches.

- Support explicit content polling for query watch sessions on filesystems and
  restricted runtimes without native notifications. CI test gates use the real
  polling backend while retaining all watch integration assertions.

- Emit a JSON receipt when accepting a whole-population baseline, and retain
  the original gate and selection in explicit higher-work query recovery.
- Classify conventional tsd `test-d` paths as test evidence and invalidate
  older derived-unit caches. Clarify structured ignores, cache diagnostics,
  bounded navigation and independent archived-source verification.

- Guide JSON callers from live family detail through explicit capture and review
  recording, requiring caller-supplied filenames, decisions and reasons. Reopen
  the exact written target and replace stale review-status filters.
- Reject query terms on whole-population baseline writes and make first-review
  capture commands omit incompatible reporting suppressions. Clarify the query
  capture/review workflow and archived source layouts in help.
- Discover bounded live surrounding-code inspection from family detail, and
  explain stale comparison addresses with explicit review recovery.
- Distinguish incomplete candidate search, capture coverage and explicit source
  verification. Explain uncertain observations before human comparison counts;
  JSON also summarizes unavailable source files and affected capture sides.

- Make candidate-list commands open source comparisons directly and distinguish
  list previews from family detail. Bound long human and Markdown source excerpts
  with explicit clipping notices and a command to inspect collected JSON evidence.
- Guide first-time caller reviews through one saved analysis, avoiding an unnecessary
  second identical capture while preserving explicit capture-bound review records.
- Analyze Rust fixtures containing raw ANSI escapes in valid strings or comments
  instead of misclassifying their entire source file as highlighted terminal output.
  Invalidate older source-analysis caches so previously skipped fixtures are
  rediscovered on warm runs as well as clean analyses.

- Clarify saved-analysis source differences when bounded line alignment shows
  no changed lines, and provide a JSON action for complete verified source bodies
  with the same selection and explicit source directories.

## [0.21.0] - 2026-09-08

- Adopt the expanded-analysis implementation as the prospective performance
  baseline. Complete analysis and additional evidence can cost more than 0.20:
  the controlled Alamofire default sample measured 2.54 s versus 3.96 s.
  This accepted tradeoff preserves complete results; subsequent regressions keep
  the existing 5% and 5 ms limits. See the release qualification for scope and
  absolute latency/resource measurements.

- Compress repeated candidate relations while preserving every accepted edge,
  source constraint and connected-seed rule. Reduce query JSON copying and
  repeated navigation lookups, preserving all fields and output order.
- Share exact multiset and anchor intersections across dense comparisons, and
  select connected seeds with bounded streaming queues. Avoid redundant syntax
  budget walks and repeated normalization index invalidation.
- Keep dense accepted relations and reported-site evidence compressed through
  grouping and ranking. Rust report APIs use `AcceptedEdges` and explicit
  `GroupEdges` coordinates. Large site graphs materialize once when their edges
  are read; CLI JSON and pair-evidence policies are preserved.
- Prepare independent site mappings in parallel and batch identical exact
  evidence into sparse block masks, retaining ordered scores and witness winners.

- Reuse candidate inputs and established exact-group proofs, avoid hashing
  ineligible exact-scoring inputs, and construct evidence by group. Preserve
  alignment scores and identity bytes while reducing allocation and repeated work.
- Reuse proven exact-value candidate classes, project complete isolated rows onto
  reported sites, and encode large JSON lists in parallel without changing bytes
  or first-winner evidence rules.
- Store certified complete site relations as a site count and one exact score,
  preserving ordered edges while avoiding redundant graph construction. Carry
  uniform non-nested source relations to ranking to reuse its existing site mapping.
- Resolve enclosing contexts per file in parallel, reuse group evidence for exact
  edge classification, and reduce duplicate evidence directly for two reported sites.
  Avoid redundant file tables and per-node child copies during parameter inference;
  preserve source identities, admission rules and ordered evidence winners.
- Certify complete uniform explicit relations before expanding their edges, and
  collect small groups without nested parallel setup. Preserve source exclusions,
  exact scores and complete query output.

- Share scoring across relocated anchor evidence, retain prepared intersections
  for mostly unique inputs, and estimate sparse comparisons from both feature
  lengths. Prepare large accepted targets in parallel and union dense candidate
  neighborhoods with exact bitsets, preserving complete query output.

- Index accepted target positions only for files represented by the source row,
  and retain row structure through scoring instead of flattening and regrouping
  every relation. Reduce dense-analysis memory while preserving every target,
  ordered score, source exclusion and complete query output.

- Stop C-header admission parsing when every remaining parse necessarily contains
  a syntax error, while preserving clean-tree validation and parser reuse safety.
- Reuse exact scoring inputs and repeated score sums without changing sequential
  floating-point rounding or complete accepted-pair evidence.

- Avoid repeated Rust scope traversal for type references without a matching Tokio
  runtime import, preserving the existing type-evidence and shadowing checks.

- Preserve member navigation limits and expose source-opening commands in member
  lists; distinguish family comparison evidence from selected-member inspection.
- Inspect bounded surrounding source with `member-context=N`, retaining the
  original matched region and using available context space at file boundaries.
- Reopen new saved-analysis observations using captured live family handles;
  repair external-root source lookup and report actual verified/unavailable reads.
- Explain folded and displayed query populations and omit redundant recording
  guidance after successfully saving a caller review.

- Connect saved-analysis review to explicit hash-verified source inspection and separate,
  caller-owned review records with conservative applicability checks.
- Explain extraction support and scope evidence; add member facets and recovered-overlap
  explanations while preserving family identity and full-family metrics.


- Make query sorting preserve family selection and overlap representatives; stop ranking zero-invariant source matches as extractable helpers.
- Distinguish cross-language computation matches from callable reuse, propagate Rust test context into nested/cached regions, and add scope/evaluation exploration routes.
- Keep human analysis comparisons concise, with explicit observations and readable member counts; reveal capture context through `full` while retaining incomplete-source diagnostics.

- Capture admitted code-family analyses with `query --save-analysis FILE` and explore
  their changes offline with `query --before FILE --after FILE`: reason/evidence facets,
  before/after observations and runnable next commands. Separate versioned artifacts
  preserve coverage and ambiguity; existing query/baseline/gate contracts are unchanged.

- Add source-region snapshots and bounded, explicit cross-snapshot correspondence
  with `nose regions snapshot/compare`; preserve ambiguity and separate evidence
  continuity from caller-owned review decisions.
- Query JSON v10 adds nullable SHA-256 region and review-content signatures that
  survive location-only changes and preserve copy multiplicity. Existing family,
  baseline, ignore, and SARIF identities are unchanged. Non-base integrations must
  accept schema 10 (base queries remain schema 8); see `docs/region-identity.md`.

- Complete review keys for abstraction templates, connected/bounded regions, and
  locked external near/exact packs, including content-pinned dependency and receipt
  evidence. Correct pre-release v10 key churn from occurrence-salted analysis and
  whole-file syntax container spans. Unit/stream cache schema v5 rebuilds older
  cached features; detection and navigation identities retain their contracts.

### Fixed
- Explain duplicate-member growth separately from scope and pack-fact changes in
  saved analyses; retain the conservative review-evidence checks.
- Preserve skipped-source diagnostics for offline coverage inspection, prioritize
  recheck observations, and separate total/selected/shown counts. Labeled next actions
  preserve format and view and offer explicit budget/empty-selection recovery.
- Summarize member correspondence in full analysis details and expose complete base
  candidate evidence through a context-preserving JSON action before the gate action.
- Make saved-analysis witness facet links executable and accept canonical witness
  kinds plus existing query aliases; advertise canonical values in capabilities.
- Preserve moved-region candidates when the original current function or file is
  missing, independently of unavailable semantic-change evidence.
- Show bounded original-region candidates across changed files in `base=` semantic
  evidence. Competing byte-identical occurrences make weak range alignment advisory;
  actual named edits retain their evidence, and the divergence gate is unchanged.
- Bound recursive oracle calls independently of execution steps, reporting a
  budget exclusion instead of overflowing the stack on nonterminating recursion.
- Accept long generated type/operator chains in pinned real-world corpora while
  retaining explicit parse-depth and candidate-work limits. Deduplicate overlapping
  LSH pairs before allocation, and avoid approximate candidate work in exact-only scans.
- Fail incomplete source discovery/reads instead of reporting a passing CI gate,
  including when reusable cache entries exist.
- Refresh watch dashboards for Markdown, ignore, and external configuration changes;
  derive replacement code snapshots and digests from the same session generation.
- Invalidate IL indexes automatically on mutation and preserve the flat serialized
  arena format. Evidence append callers can use `Il::push_evidence`.
- Respect explicit Markdown roots beneath vendor/build-named ancestors, and aggregate
  accepted Markdown pairs once per component instead of rescanning all pairs per family.
- Repair corrupt cache entries through replacement on every platform.
- Preserve all LSH candidate pairs in dense buckets instead of losing pairs at 49 units;
  deduplicate identical band memberships before emission. Dense buckets cost quadratic work.
- Validate detection/scoring configuration per analysis and bind cached scores to its
  effective values. Group witness construction now uses typed evidence variants while
  preserving the existing JSON fields.

### Changed
- Extend the offline TypeScript oracle to primitive-key Map/Set membership and size,
  with source-checked projections and Node calibration. Value lookup, iteration, and
  mutation remain outside this projection; source-analysis cache artifacts are rebuilt.
- Add a reproducible development profiler for real-corpus clean/cold/warm equivalence,
  runtime, memory, leaf edits, and watch crash recovery.
- Centralized auxiliary development-tool versions and checksummed
  macOS/Linux assets in one checked policy, with a read-only doctor, explicit
  idempotent bootstrap, exact hosted CI consumption, drift self-tests, and
  scheduled upstream-update reporting.
- Added a checked documentation lifecycle catalog and freshness gate for every
  wiki page, with explicit current-guide, maintained-reference, decision,
  active-roadmap, and historical-record routing. Current guidance now stays on
  the primary indexes while append-only experiment, dogfooding, release, audit,
  and closeout evidence is routed through a dedicated historical index.
- Moved divergent-edit tier, taxonomy, reason, and default-gate decisions into
  a deterministic `nose-detect` policy boundary with focused owner tests, while
  retaining CLI JSON/SARIF, Git, exit-status, and user-workflow contracts.
- Added fail-closed, report-only pull-request change routing backed by the
  checked gate registry, historical/synthetic path matrices, auditable route
  receipts, and a stable aggregate qualification result. Main, release,
  unknown, deleted, renamed, dependency/toolchain, CI-policy, and shared
  semantic changes retain complete qualification; no gate skips are enabled.
- Split hosted workspace test compilation from execution: pull requests use a
  dev-semantic `ci-test` profile without unused debug data, while main,
  nightly, local-full, and release qualification retain the full optimized
  workspace suite. Optimized executable contracts now build in parallel.
- Added job-scoped, read-only hosted CI timing receipts and summaries with job,
  named-gate, fan-in wall-time limiter, runner/toolchain, and recent p50/p95
  data. Superseded commits now cancel only within the same pull request; main,
  release, scheduled, and unrelated runs retain full execution.
- Collapsed the public `JavaTypeReference` simple-name resolution model to its
  only supported policy: an imported, unshadowed type name. Removed
  `JavaSimpleTypeResolution`, made the reference coordinates private, and
  exposed read-only accessors; downstream struct literals and direct field
  access must use `JavaTypeReference::imported_unshadowed` and its accessors.

## [0.20.0] - 2026-07-22

### Added
- Qualified the final v0.20.0 product tree against the checksum-verified published
  v0.19.0 binary (#943). The checked [release evidence](docs/release-evidence-0.20.0.md)
  binds all-120 default/semantic/no-pack and frozen base-view query gates, 30-replay
  cache and watch campaigns, and complete same-commit Soundness Lab nightly/deep
  evidence; every blocking gate passes with no unresolved runtime signal, false
  merge, canon violation, cache-history mismatch, or material performance regression.
- Made `--cache-dir` transactional, corruption-safe, concurrent, compact, and bounded (#876).
  Immutable checksummed records now commit through one complete generation pointer; interrupted
  or concurrent writers cannot expose partial state, corrupt/oversized entries recompute, and
  a 5 GiB default budget evicts performance data without changing results. New stable
  `nose cache status|prune|clear` commands and `--cache-max-bytes` / `[query].cache-max-bytes`
  expose storage control without deleting unrelated files.
- Added local `nose.semantic-pack-lock.v1` project authorization for typed v1
  semantic packs. `nose semantic-pack lock/status` content-pin manifest identity,
  semantic digest, selected rows/channels, dependency files, and optional receipts;
  query validates configured locks before analysis, rejects stale/escaped/conflicting
  decisions independent of load order, and can admit dependency-backed near rows or
  receipt-backed, separately attributed external-claim exact collection factories.
  v0 and unlocked v1 remain metadata-only. External packs are local, explicit opt-ins,
  disabled by default, and data-only: nose adds no provider-code execution, registry,
  network resolver, installer, or parser plugin. A shipped Vavr 0.9.x `List.of`
  reference pack demonstrates the complete lock, receipt, attribution, and rollback
  workflow without claiming builtin certification.
- Closed the #847 divergent-edit precision-first cycle without overstating readiness.
  Direct changed-to-skipped targets, bounded semantic-change evidence, and pair-local
  variant signals now give users more precise review context, while one internal policy
  decision keeps human, JSON, SARIF, and exit status aligned. No admissible v3 policy had
  development support, so the blind population remains sealed and v2 stays opt-in. The
  official-v0.19.0 closeout is output-compatible after removing reviewed additive evidence
  but misses the runtime gate at +8.74% control-adjusted; default-on enforcement is not
  recommended.
- Added fail-closed Soundness Lab PR, nightly, deep-campaign, and 0.20 release
  gates. Nightly evidence covers every pinned repository exactly once, retains artifacts on
  failure, binds shards to one source commit and binary, fully diffs non-blocking advisory
  disagreements against the published v0.19.0 binary, and rejects missing artifacts, changed
  pins, timeouts, false merges, canon violations, coverage regressions, unregistered claims,
  unguarded Tier-A cells, and unattributed exclusions. Deterministic shard evidence is separated
  from diagnostic logs, release failures retain a summary, and the release commit's product tree
  must match the checked binding.
- Kept mixed-exit fragments distinct from whole functions in exact fingerprints. A conditional
  fragment that may return or throw but can also fall through no longer collides with a whole
  function whose completion has different enclosing-control behavior; the Soundness Lab found
  and reproduced this boundary across pinned repositories. The audit oracle now distinguishes
  explicit throw from ordinary evaluation errors independently of the product classifier, and
  cache schema v12 prevents pre-fix feature entries from being reused.
- Committed the #846 held-out review inputs without publishing their source. The
  official v0.19.0 replay reproduces 54 queries, 1,564 candidate commitments, and the
  exact 214-family sealed selection, then creates three persona-specific packets outside
  Git. Only secret-nonce whole-packet hashes are public before voting. Three independent
  reviews rejected two earlier drafts—the second was still source-fingerprintable
  214/214—so the accepted contract explicitly promises procedural product-metadata
  blindness, not identity hiding from a reviewer who searches public source. All three
  votes must freeze together and blind-ID arbitration must freeze before reveal.
- Closed the #845 dev-only residual-ranking experiment with a fully judged no-go. Three
  independent blind reviewers labeled all 219 frozen frontier families; exact tuple
  agreement covered 129 and an independent arbiter resolved all 90 worthiness-or-reason
  disagreements. The exact-key-only overlay gives every one of 46 formulas 100% top-10
  truth coverage on every repository. Current is 387/658 (58.81%); the best
  coverage-guarded formula is 449/658 (68.24%), 12 hits short of 70%, and leaves C at
  44/90 (48.89%), one hit below the language floor. Repository-CV out-of-fold is
  416/658 (63.22%). No proposal or signal is retained, held-out stays closed, and product
  code, ranking, surfaces, family membership, and worthy recall remain unchanged.
- Froze the judgment-blind #845 residual-ranking calibration and complete dev top-up
  frontier. The full 29,348-family universe evaluates 46 unique transparent formulas,
  rejects ambiguous overlap labels, uses exact reported-position gates and deterministic
  total orders, and remains explicitly evidence-incomplete rather than treating missing
  labels as product failures. A non-adaptive 219-family panel packet covers every
  unresolved top-10 position of every formula and therefore every repository CV fold.
  The packet contains no judgments; held-out remains closed and product behavior is
  unchanged until the separately committed panel result decides go or no-go.
- Recorded the checked #844 proof/actionability no-go. Three independent source reviews
  agree that removing the proven-channel protection reaches only 60% non-action precision
  on its direct frozen boundary (0% for `trivial`, 75% for `shallow-extraction`), while
  the broader exact/subdag cohort reaches 42.19% and contains 37 worthy helper,
  parameterization, data-table, and base-extraction hard negatives. Each reviewer's
  five-judgment record is source-packet bound, and future admission requires a 90% point
  precision and one-sided 95% Wilson lower-bound gate. CI reconstructs the no-go and zero
  product drift from the #841 taxonomy, normalized executable-code identity, and the
  checked #843 behavior, quality, and official-v0.19.0 performance evidence.
- Classified strict declaration-only type contracts as reason-coded `declaration` output
  (#843). The all-member rule consumes existing language-neutral origin facets for Java,
  TypeScript, Rust, and Swift; incomplete, narrowed, runtime/data/implementation,
  default-body, extension, enum, schema, and unknown evidence stays fail-open. All five
  frozen positives move, eight worthy hard negatives stay `default`, 54,754 dev families
  and their order remain stable, and full-universe worthy recall remains 2716/2849 with
  zero regressions. Among currently labeled default positions, interim dev P@10 rises
  from 58.05% to 59.04% while the worthy-hit count stays 382; replacement-label coverage
  is 98.33% for #845/#846 to close before a final precision claim. Existing frontend
  facets now truthfully mark Java field initializers, Rust defaults/macros/attributes,
  and parser-recovered Swift bodies. The official-v0.19.0 all-dev result is +0.42% raw /
  +0.35% adjusted; the exact 66 -> 25 -> 6 -> 2 repository escalation across
  3 -> 9 -> 21 -> 40 iterations ends -0.69% adjusted with no material regression.
- Classified source-coherent Jazzy documentation as reason-coded generated output (#842).
  Every HTML member must carry both a Jazzy asset and an Apple/Dash symbol anchor within
  a bounded 64 KiB head; missing, partial, unreadable, and hand-written lookalikes stay on
  their ranked surface. All 30 frozen head/deep positives move to `generated`, the three
  worthy HTML hard negatives remain `default`, and `all top=0` preserves ordered family
  IDs and every non-surface field. Default-only slices also remain visible when a generated
  primary leaves that view, including equivalent and negated surface filters. Only
  Alamofire changes across 66 dev repositories. The official-v0.19.0 all-dev comparison
  is -1.26% raw / -1.72% control-adjusted; the exact 3 -> 9 -> 21 -> 40 focused chain
  finishes -1.02% adjusted, with no material aggregate, repository, or stage regression.
  CI reconstructs cohort/corpus summaries from bound per-repository hashes and recomputes
  every performance escalation edge from raw reports.
- Added the complete #841 dev default-head failure taxonomy and bounded-lever contract.
  The published v0.19.0 output is re-bound at all 658 positions to full raw families,
  source bounds, truth and disjoint mechanical buckets, origin/generated/ranking/path
  cross-tabs, and rejected heuristics. Three independent source audits each confirmed
  all 20 Jazzy-generated and four strict declaration-only deep positives as
  non-actionable, while worthy HTML, incomplete/missing origin, reusable-body, and 35
  proof-backed refactorings remain hash-bound hard negatives. Generated provenance and
  strict declaration-only type contracts clear the 90% gate for #842/#843; blanket
  exact/subdag exemption removal is frozen as a #844 no-go. Held-out source remains
  closed, and CI reconstructs the compact decision overlay from its checked dev-only
  label projection, 8.1 MB core, standalone truth-free audit packets, and all three raw
  vote files. Exact nested schemas and #840/live source bindings replay raw-derived
  facets, predicates, buckets, frozen deep/audit cohorts, bounded generator evidence,
  and audit-key uniqueness rather than trusting dependent hashes. Frozen v5-dev and
  generated-evidence/packet-set commitments, exact command provenance, and a
  source-locked one-time vote rebind reject consistently rehashed substitutions and
  synthetic prior judgments while keeping ordinary CI independent of ignored corpus
  checkouts.
- Added the split-safe v7 default-head label runway (#840): every v6-unmatched
  dev top-10 family plus deterministic rank 11–30 repository samples now have
  independent three-persona votes and explicit arbitration, while a pre-hashed
  held-out selection exposes neither source nor judgment. The precision-only
  overlay raises dev label coverage from 66.41% to 100%, preserves byte-frozen
  v5/v6 and worthy recall, and reveals the complete 58.05% dev default-head
  baseline for the bounded #841 failure taxonomy. Exact held-out schemas reject
  unknown or value-encoded source/judgment data and held-out overlays. Repository
  identity, commits, and match counts are bound to the hashed corpus and candidate
  commitments. The exact manifest binds its byte and family projection to frozen
  v6, CI replays the complete raw-vote-to-component evidence chain and verifies
  the evaluation sidecar, and split-local bootstrap streams keep unchanged
  held-out intervals independent from dev label growth.
- Split the product-quality evaluator's user-facing default-head precision from
  full-universe worthy recall (#839). The published v0.19.0 binary now anchors a
  hash-identified 120-repository baseline; executable default-list ID-and-order
  and complete bare-dashboard top-five/summary parity, uncached measurement,
  per-surface counts, explicit
  historical `all` compatibility mode, and deterministic reports prevent future
  ranking work from measuring the wrong query surface.

## [0.19.0] - 2026-07-13

### Added
- Expanded proof-backed Type-4 equivalence coverage across common collection and
  quantifier idioms: Python counterexample loops and `all`, JavaScript/TypeScript
  `every`, Rust `Iterator::all`, Ruby `Enumerable#any?`/`all?`, and Swift
  `allSatisfy`, membership, empty checks, and string prefix/suffix checks now
  converge only when receiver identity, callback coordinates, effects, dispatch,
  and language-specific safety obligations are proven.
- Preserved every accepted pair endpoint through overlapping family-site folding
  (#817), so a valid refactoring candidate is no longer lost merely because its
  span collapses into a larger displayed site.
- Added pair-local connected witnesses (#821) and bounded same-unit windows (#832)
  as separate, budgeted near-match routes. They recover coherent refactoring
  candidates that do not share one exact fragment while keeping ordinary accepted
  pairs, work limits, deduplication, ranking, and output attribution explicit.
- Added the durable #791/#799 blocked-surface closeout. The checked snapshot
  records all 7 frozen rows resolved, all 12 required neutral facts
  `modeled-controlled`, 358/358 executable expectations, the unchanged 29/29
  real-frontier replay, 7 unchanged target packets, and no exact-admission-ready
  packet. No focused fixture or probe is promoted as new real-corpus evidence.
- Added the controlled Swift `Dictionary` default-subscript slice for #798.
  Import-free plain parameters written as `[K: V]`, unshadowed
  `Dictionary<K, V>`, or `Swift.Dictionary<K, V>` now converge with existing
  absence-preserving map defaults when receiver, key, and fallback are direct
  immutable parameter coordinates. Wrong coordinates, `??`, lazy call/operator
  defaults and lazy-versus-hoisted calls, `inout` mutation, custom Dictionary
  types, visible/conditional/alias-targeted subscript overloads, imports,
  macros, aliases, `Swift` namespace shadows, comment-qualified extensions, and
  property-wrapped or modified parameters remain split. The executable Type-4
  suite is 358/358 and the open
  surface audit now has zero rows.
- Added controlled Java and Swift flat-map aggregate slices for #797. Java
  `Arrays.stream(...).flatMap(...).reduce(seed, step)` now converges with the
  equivalent nested reduction when one-level sources, optional outer/inner
  guards, emitted values, identity, step, callback effects, and `Arrays`
  dispatch are proven. Swift eager `flatMap(...).allSatisfy(...)` now converges
  with equivalent nested counterexample loops over direct bracket-array
  parameters, with at most one admitted pure filter on each traversal
  coordinate and standard `flatMap`/`filter`/`map`/`allSatisfy` dispatch.
  Changed guards, seed, step, source/cardinality, depth, terminal predicate,
  effects, and custom dispatch stay split. Maps in which neither the contribution
  nor a carried guard retains a bound inner element remain source-bound and
  opaque so captured or constant emissions cannot erase repetition count;
  repeated same-source or derived coordinate aliases and recursive Java
  `flatMap` depth also remain closed. Swift `reduce`
  remains closed pending separate fold/operator/overload/trap proof. Explicit
  reducers and method-terminal
  predicates that ignore their bound flattened value stay opaque so source
  cardinality and empty-input behavior cannot disappear, and a disjoint
  two-argument callback overload does not suppress the standard unary
  `allSatisfy` surface. The
  executable Type-4 suite is 341/341.
- Added a controlled Swift one-level `flatMap` slice for #796: eager unary
  callbacks over direct language-core-proven plain bracket-array parameters may
  expose either that inner collection or one admitted inner `map`. The dedicated
  proof preserves outer/inner traversal order, emitted-value coordinates, and
  exactly one flatten layer. Derived, nominal, attributed, or modified sources;
  zero/recursive depth; reordered traversal; changed values or sources; effects;
  imports; property-wrapped or parser-recovered callback parameters; lexically
  unrelated parameter proofs; and same-file/cross-file custom `flatMap`/`map`
  dispatch remain split. Surviving raw Swift `flatMap` selectors cannot borrow
  opaque exact-call identity; the executable Type-4 suite is 314/314.
- Added a controlled Swift `compactMap` option-emission slice for #795: eager unary
  callbacks converge with explicit filtered emission only over a direct, attribute- and modifier-free
  function parameter carrying language-core bracket-array (`[T]`) source evidence when the same callback-bound
  `Bool` is the drop condition and emitted value opposite a single `nil` branch. Nominal or
  custom receivers, captured or Optional values, custom nil-literal channels, changed or
  derived/aliased sources, effects, custom/cross-file `compactMap`/`map`/`filter` methods
  and callable properties,
  parameter attributes/modifiers/property wrappers, imports, type aliases, macros, retroactive nil-literal conformances, and overloadable
  expressions remain split; the executable Type-4 suite is 300/300.
- Added the #820 post-#817 missed-worthy frontier: snapshot-aware validation that preserves
  #816, exact combined dev/held-out evaluation and zero-regression comparison, regenerated
  raw stages, chronology- and source-bound dev decisions, a held-out-source-free mechanical
  confirmation, and the bounded connected-witness follow-up #821.
- Added the #816 current missed-worthy frontier audit: complete nose 0.18.0
  reproduction provenance, exact v5-worthy recall counts, a frozen seven-language
  dev source audit, raw extraction/candidate/accepted stage evidence, one-time
  held-out confirmation, a #809 current-baseline/noise envelope, and the bounded
  #817 follow-up for preserving already-accepted pair coverage through family
  folding, including the omitted-route protocol deviation and deferred head cost.
- Added the v6 product-label composite: a hash-checked, split-safe overlay of 115
  current top-10 judgments (including all 15 real Swift repositories) on the frozen
  v5 pool, with durable selection/source provenance, panel votes and arbitration,
  precision-only eligibility, improved top-10 match coverage, and an exact v5
  reproduction artifact.
- Added a bounded base/head semantic regression CI gate with a pinned seven-repository
  language-balanced corpus, exact intentional-output declarations, same-binary noise
  controls, 5%/5 ms repository and stage thresholds, automatic focused reruns, raw
  provenance artifacts, and a deterministic Ruby superlinear-scan tripwire.

### Fixed
- Fixed performance-regression identity on Darwin by retaining exact artifact
  SHA-256 while comparing a normalized Mach-O code SHA-256 that excludes
  per-link `LC_UUID` and ad-hoc signature bytes. The official v0.18.0 binary now
  anchors the #829 baseline; current head is 4.61% faster on the checked
  seven-repository slice while reporting 464 additional families. The same pass
  shares Rust map-default evidence fixture setup and tightens the substantial
  self-duplication budget from 30 families to 29 without product-output drift.
- Hardened higher-order callback admission so free/global reads, JavaScript
  default/rest/destructured parameters, spread, `instanceof`, and BigInt-ambiguous
  arithmetic; Ruby splat/non-plain parameters and map-key hashing; plus Swift
  contextual literals, nominally ambiguous operators, and overloadable/trapping
  surfaces, casts, and capture lists remain split unless their purity coordinates are
  proven. Ruby dynamic regex interpolation, nonlocal return, and runtime definitions,
  plus JavaScript/TypeScript runtime class heritage, stay closed. Equality-shaped
  operators require a unique source identity, and nested HOF callbacks are rechecked
  whenever their own obligation is weaker than the enclosing transform obligation.
  Callback variable proof now follows cached lexical binders, stops at intervening
  parameter/assignment/destructuring/foreach shadows, and never crosses a fresh
  function's alpha-renaming namespace on numeric canonical-id coincidence.
- Restored the v5 product-quality evaluation workflow against query JSON schema v7,
  added a strict live schema-drift check, refreshed dev/held-out precision and recall,
  and made frozen-label coverage explicit in a reproducible artifact.
- Restored Ruby query performance after the option absence-channel expansion by
  indexing same-file method-redefinition facts, memoizing InstructionSequence
  resolution, and reusing first-party occurrence evidence without changing product
  output across the pinned 120-repository corpus.

### Performance
- Stabilized the semantic runtime regression smoke by pairing base and head
  measurements back-to-back within each repository, while still reversing pair
  order between iterations, using six focused samples for an exact 3:3 first-run
  balance, and retaining the same-binary control. This prevents runner load or
  temperature drift across the corpus from accumulating on only one binary
  without relaxing the 5%/5ms thresholds.
- Replaced the front-end ANSI artifact detector's repeated 256 KiB adjacent-byte
  scan with an escape-byte prefilter. Exact output is preserved; on the focused
  control-paired Fastlane/Prettier slice, Prettier `lower` improved by about 8%
  and `parse+lower` by about 13.5%, removing the Linux release-smoke outlier.
- Completed the 0.19.0 release pass against the published v0.18.0 Darwin arm64
  binary using the final versioned candidate. The established semantic-only
  surface measured `28,389.31ms -> 28,964.56ms` (`+2.03%`) across all 120 pinned
  repositories. The expanded default surface measured `34,322.88ms ->
  36,159.03ms` (`+5.35%`, approximately `+5.05%` after the same-binary control)
  while returning 9.47% more families.
  Profiling also removed an accepted-coverage reporting hot path: the focused
  Alamofire/Raylib slice improved `6,787.93ms -> 3,591.61ms` (`-47.09%`) with
  identical output, and Alamofire `rank_map` fell from 3,203.7ms to 22.0ms.
  Product-quality metrics exactly reproduced the checked #832 result and the
  recall-loss gate remained at 0 false merges and 0 canon-preservation violations.
  See the [0.19.0 release evidence](docs/release-evidence-0.19.0.md).

## [0.18.0] - 2026-07-06

### Added
- Added #687 divergent gate productization evidence: history-mining artifacts now
  have a validator, hardened provenance/counts, and checked nose-on-nose
  maintainer-pilot summaries that keep history mining offline and the PR gate
  observe-only unless explicitly enforced.
- Added #686 GitHub Actions divergent-edit rollout examples for observe-only
  SARIF reporting and enforcing strict failures, with step-summary counts and
  docs-example validation.
- Added #685 divergent-edit gate hardening fixtures for report-only and suppression
  edges: `base=` now honors config-relative `ignore-file`, malformed ignores fail
  before empty-diff short-circuiting, path/language suppressions keep all-members
  semantics, and copied/new-copy plus deletion/insertion/rename edge cases are pinned.
- Added the #684 divergent-edit strict-policy taxonomy audit: checked policy
  artifacts now record `gate.fail_default`-based tier/taxonomy confusion counts,
  strict false-positive buckets, and strict-positive retention against the
  2026-07-06 labelset, while preserving the runtime v2 strict gate unchanged.
- Added query-base wrapper compatibility guardrails: `nose capabilities` now
  advertises divergent-edit JSON v8, SARIF, `gate.fail_default`, and structured
  ignore support as explicit query capability flags, with tests pinning v8 closed
  enum values and JSON/SARIF policy-field parity.
- Added the #678 semantic-pack default-promotion audit: a checked
  `bench/semantic_pack/default_promotion_audit_678.v1.json` artifact and docs
  page now record the current builtin lane state, row-level coverage refs,
  promotion-candidate decision, rollback requirements, and external
  metadata-only policy.
- Added checked divergent-edit v2 final closeout artifacts for the clean
  `a38ecb8b` replay summary and policy reproduction, and extended
  `eval/divergence_fire/replay.py check-artifacts` to validate that final
  replay evidence instead of relying only on `/tmp` scratch summaries.
- Added the #677 Rust `block_on` residual closeout: the async scheduling
  hard-negative suite now covers nested runtime drive, wrapper-returned
  `Runtime` values, and constructor-assigned runtime fields, with a checked
  artifact documenting why exact `block_on` recovery remains reporting-only.
- Added a divergent-edit history-mining harness for bounded commit-range audits.
  `scripts/divergent-history-mining.py` replays the existing `base=<parent>`
  JSON view in temporary worktrees, emits deterministic
  `nose.divergent_history.v1` JSON, groups repeated findings across commits, and
  documents the offline workflow separately from the PR-time `base=<ref>` gate.
- Added the divergent-edit v2 `new-copy` report-only lane for `base=<ref>`:
  added/copied/renamed current-tree clone relationships now appear in human,
  JSON, and SARIF output with `base_family_id=null`, `current_only[]` current-tree
  provenance, and a non-failing gate.
- Implemented the divergent-edit v2 strict gate for `base=<ref>`: JSON base output
  now emits schema v8 tier/gate fields, SARIF uses tiered rule ids and levels, and
  mixed/test-scope evidence is report-only instead of default-failing.
- Documented the divergent-edit v2 gate contract: strict, review, report-only,
  and suppressed tiers; stable false-fire taxonomy; query-JSON v8 base
  fields; and SARIF rule/severity mapping.
- Added a runtime-triage harness and maintainer runbook for classifying query-runtime
  regressions as noise, capability-growth cost, lower/front-end cost, value-graph cost,
  or mixed hot paths before optimizing. The runtime-triage and query-regression harnesses
  can now select every checked-out corpus repo with `--all-repos`.
- Added a pre-push Cargo target prune step that removes stale
  `target/debug/deps/*.rcgu.o` files before the fast local CI gate, avoiding
  macOS dyld/code-signing stalls when local debug target directories grow very
  large.
- Added a self-test for the Cargo target prune script and a shellcheck gate for
  versioned hooks plus `scripts/*.sh` in local and GitHub CI.

### Changed
- Tightened the dogfooding duplication ratchet from 29 to 26 reviewed
  default-surface families by sharing admission-resolver provenance test
  helpers for Rust `HashMap::from`, Java `Map.of`, and JavaScript `Set`/`Map`
  constructor scenarios.
- Clarified the #681 divergent-edit opt-in gate closeout docs: `gate.fail_default`
  remains the sole default CI authority, the checked strict precision baseline is
  0.562, and non-strict tiers remain advisory.
- Polished divergent-edit v2 CI documentation and output copy: SARIF messages now name
  strict/review/report-only tiers directly, human `base=<ref>` output explains report-only
  reasons more specifically, and CI examples pin detection modes plus `top=0` SARIF uploads.
- Removed the retired `nose-cli` legacy prelude and tightened its ratchet into a
  zero-budget reintroduction guard.

### Fixed
- Fixed divergent-edit diff parsing for source paths containing spaces, so the
  report-only `new-copy` lane preserves the full current-tree path instead of
  splitting `diff --git` headers on whitespace.

### Performance
- Completed the 0.18.0 pre-release performance pass without changing product output:
  inline `nose-ignore` suppression now prescreens candidate marker starts with
  `memchr`, the immediate all-120-repo query regression kept 120/120 hashes,
  family counts, and byte counts identical while measuring `58,555.18ms ->
  57,323.32ms` (`-2.10%`), and the release-candidate `v0.17.0` comparison
  measured `60,162.97ms -> 56,068.77ms` (`-6.81%`) with the `crates`
  recall-loss gate at 0 false merges and 0 canon-preservation violations. See
  the [0.18.0 release evidence](docs/release-evidence-0.18.0.md).
- Recorded #688 divergent-gate product-output and runtime evidence: all 120
  non-`base=` corpus queries kept identical hashes, byte counts, and family
  counts across the #681 productization range, the focused nose slice stayed
  stable, and bounded `base=` replay counts/timings stayed below the runtime
  investigation threshold.
- Verified the #677 Rust `block_on` residual closeout with no product-output
  drift or reproduced runtime degradation: the focused Rust query-regression
  slice kept identical hashes and family counts across `hyperfine`, `nushell`,
  and `tokio`, while same-binary runtime triage measured `1542.89ms ->
  1451.96ms` aggregate median (`-5.89%`).
- Closed the divergent-edit v2 epic with final replay and product-output evidence:
  the 560-record replay completed with 0 errors, v2 strict retained 45/45 confirmed
  v1 missed-propagation positives while improving strict precision from 0.479 to
  0.562, and a 10-repo non-`base=` query regression kept identical product hashes,
  family counts, and byte counts with aggregate median `5957.65ms -> 5930.96ms`
  (`-0.45%`, below the same-binary control's `+1.18%`), so no performance
  degradation was confirmed.
- Completed a 20-commit profile-guided runtime pass after the runtime-triage setup.
  The final all-120-repo run compared `ca48518d` with `a0bfc252` and measured
  `66,498.30ms -> 70,626.21ms` (`+6.21%`) with 120/120 identical product hashes
  and unchanged family counts. A same-binary all-corpus control measured `+7.38%`,
  and a focused 7-iteration recheck of the largest apparent regressions measured
  `14,874.05ms -> 14,551.12ms` (`-2.17%`) with identical hashes, so this pass records
  targeted hot-path wins without a confirmed product-output drift or reproduced broad
  runtime degradation. See the [20-optimization runtime pass](docs/runtime-performance-20-optimizations-2026-07-02.md).

## [0.17.0] - 2026-07-02

### Added
- Added the semantic-kernel recall-loss recovery loop around `nose verify
  --recall-loss-report`, including obligation rollups, deterministic diff
  tooling, checked artifacts, corpus-priority census workflows, and the new
  `oracle_exclusions.by_classification` rollup for distinguishing semantic
  boundary attribution, missing oracle support, path exploration budget, oracle
  cost budget, empty fingerprint, and core-span failures.
- Added and expanded the `nose.protocols.string_affix_predicates` protocol pack
  across Python, Java, Rust, Swift, JavaScript, TypeScript, Go, and Ruby, with
  receiver, direction, mutation, shadowing, offset, and dynamic-affix hard
  negatives.
- Added import-backed immutable provenance and Rust import-snapshot resolution
  for safe provider literals, selected collection factories/constructors,
  same-crate module lookup, one-hop public re-exports, residual boundary
  attribution, and relative `super` resolution.
- Added corpus-driven stdlib audit and prioritization scripts for JS/TS,
  Python, Rust, Swift, Java, and Go, plus first support slices for Go
  `strings.Join` and Java `Optional`. Java `Arrays`/`Collections`, Go
  `sort`/`slices`/`maps`, Python HOF/runtime, Rust stdlib, Swift stdlib, and
  JS/TS builtin coverage are recorded as explicit audit artifacts.
- Added bounded Promise recovery for safe `Promise.resolve`, local
  `.then`/`.catch`/`.finally` continuations, imported settled-value contracts,
  Node `timers/promises` domains and safe payloads, and literal-array
  `Promise.all`, `Promise.allSettled`, `Promise.race`, and `Promise.any`
  aggregate slices. Dynamic iterables, unsafe thenables, executor timing,
  cancellation/liveness, scheduler APIs, interval streams, and broad scheduling
  remain fail-closed.
- Added cross-language scheduling, channel, callback, lifecycle, aggregate, and
  exception-channel obligation reporting across JS/TS, Python, Rust, Go, Java,
  Swift, and Ruby. New executable hard negatives pin Promise, timer, channel,
  async runtime, Future, task, continuation, yield, and exception boundaries.
- Added reporting-only async/runtime coverage for Swift structured concurrency
  and `try`, Java `CompletableFuture`/`Future`/`Executor` receivers, Rust
  `block_on` runtime provenance, Go channel/goroutine/defer protocols, Python
  async lifecycle and generator yield, and Ruby `raise`/`rescue`, Thread/Fiber,
  and block-yield boundaries.
- Added the #653 semantic-kernel capability vocabulary audit and obligation
  label cleanup. The current diagnostics prefer reusable capability and
  `async-*` obligation labels while preserving legacy aliases for historical
  artifacts.

### Changed
- Split exact-admission recall-loss attribution into capability-oriented buckets
  for callee identity, receiver domain, library API occurrence, HOF
  demand/effect, source surface, mutation/effect, unsupported runtime
  boundaries, value-fingerprint floors, import-snapshot misses, and oracle
  exclusions.
- Renamed await, async-function, and async-block diagnostics to language-neutral
  scheduling obligations. Promise-shaped producer and continuation labels now
  describe missing Promise proof, not generic async syntax.
- Refined runtime/protocol diagnostics so units excluded before oracle
  interpretation can still carry diagnostics-only obligation attribution under
  `oracle_exclusions.by_obligation`; top-level `by_obligation` remains limited
  to oracle-interpretable admission rejections.
- Closed the current Promise/scheduling and semantic-admission guardrail cycles
  as measured boundaries: exact admissions are limited to checked safe slices,
  and remaining executor, cancellation, scheduler, interval, lifecycle, and
  cross-language convergence work is represented as named closed obligations.
- Reclassified broad audit buckets that are now accounted for by source-backed
  or proof-backed rows, including Swift `throws/try`, Java Future/Executor type
  mentions, Java stream lifecycle rows, Python generator yield, direct
  `asyncio.sleep`, and Ruby `raise/rescue`.

### Fixed
- Updated the locked `anyhow` dependency to clear `RUSTSEC-2026-0190` in the CI
  advisory gate.
- Fixed repository CI ratchets by splitting overlong Rust files and updating the
  async-mirror query JSON test to assert the documented near/shared-core witness
  contract.
- Fixed `scripts/check-docs.sh` for both `awiki lint --root docs` and awiki
  versions that lint the current wiki directory.
- Hardened JS/TS string-affix receiver proof so wrappers, untyped receivers,
  borrowed prototype calls, custom same-name methods, offsets, shadowed names,
  and `String.prototype` patching stay out of primitive prefix/suffix families.
- Fixed dataflow normalization across `try` boundaries so temporary inlining no
  longer moves a potentially erroring RHS from before a `try` into the catch
  region.
- Fixed release-candidate runtime regressions by indexing imported-binding
  call-target evidence per file, indexing lowering-time domain evidence by anchor,
  lazily building import mutation/use indexes, and using compact Rust module
  identities instead of absolute-path suffix hashes.

### Performance
- Preserved zero false merges and zero canon-preservation violations across the
  checked local `crates` recall-loss gates for this cycle.
- Kept representative product query-regression slices within budget: Java
  `CompletableFuture` constructor reporting measured `-0.45%`, Java receiver
  settlement reporting measured `+0.41%`, Go protocol reporting measured
  `+0.08%`, and the final oracle-exclusion classification report measured
  `+0.34%` median wall time with a `+0.05%` report-size increase.
- Re-ran the hazard release refresh, full local CI, all-pinned-corpus product
  query-regression, and release-level `v0.16.0..HEAD` output/runtime comparison for the 0.17.0
  release candidate. The final all-120-repo query-regression run measured
  `59666.48ms -> 63410.42ms` aggregate median runtime (`+6.27%`), with product
  hash drift in 120 repos and family-count drift in 30 repos. The current
  recall-loss gate passed with 0 false merges and 0 canon-preservation
  violations; `nose 0.16.0` did not yet support `--recall-loss-report`, so
  recall-loss diffs begin from 0.17.0 artifacts. See
  [0.17.0 release evidence](docs/release-evidence-0.17.0.md) for details.

## [0.16.0] - 2026-06-26

### Added
- Added query JSON `graded` and `graded_pair` evidence for on-demand `spotclass`
  enrichment, including same-language shared-core (`subdag`) families that expose
  async/sync `async-mirror` transformations.
- Added the builtin Java Guava immutable collection factory pack for
  `ImmutableList.of`, `ImmutableSet.of`, and `ImmutableMap.of`, with exact
  `com.google.common.collect` import-backed provenance and hard-negative
  boundaries for `copyOf`, missing imports, wrong packages, local type shadows,
  static null elements/key-values, duplicate static map keys, and unsupported
  `ImmutableMap.of` arities.
- Added Java stdlib `Collections` factory contracts for `emptyList`,
  `emptySet`, `singleton`, `singletonList`, `emptyMap`, and `singletonMap`,
  moving those surfaces behind pack-owned factory evidence and fixed-arity
  fail-closed result-domain checks.
- Added Swift stdlib collection factory semantics for `Array(sequence)`,
  `Set(sequence)`, and `Dictionary(uniqueKeysWithValues:)`, with pack-owned
  provenance and hard negatives for shadowed types, wrong labels, tuple-entry
  shape, and duplicate static keys.
- Added Go `strings.Contains` as a string-containment semantic capability
  distinguished from `slices.Contains` by imported namespace proof.
- Added JS/TS `Object.keys` map-key-view semantics for proven static objects,
  sharing the map-key-view capability while keeping dynamic objects, unsafe
  mutation, wrong globals, and unsupported wrappers closed.
- Added Rust `Result` channel capability for `Ok`/`Err` constructor provenance
  and exact-Result `is_ok`/`is_err` predicates, without opening callback,
  defaulting, or panic-like Result APIs.
- Added the sequence-HOF and iterator-materialization capability tranche:
  Rust iterator HOFs, Python iterator builtins, JS/TS Array HOFs, Swift
  Sequence HOFs, and Ruby Enumerable HOFs now use pack/protocol-owned evidence,
  receiver/source proof, callback demand/effect boundaries, and adjacent hard
  negatives. The tranche moved builtin packs 46 -> 48, exact-capable packs
  36 -> 38, positive fixtures 150 -> 177, hard negatives 102 -> 139, and
  conformance refs 252 -> 316.
- Added durable semantic-pack closeout requirements and #533 closeout evidence,
  including linked independent review artifacts, query-regression evidence
  requirements, per-leaf before/after metrics, and explicit process-gap
  labeling for historical missing pre-merge review evidence.
- Hardened the post-#533 iterator/HOF boundary: Python lazy iterator
  materializers now preserve tuple/set/frozenset terminal identity while keeping
  `list(map(...))` convergence, post-lower Python iterator source discovery
  rechecks prior `LibraryApi` records through dependency-closed admission, and
  query coverage pins effectful receiver-HOF callbacks closed.

### Changed
- Tightened `spotclass=leaf-only` to require `graded.equal_modulo_holes=true`, so
  demoted witnesses such as async/sync transformation twins classify as `structural`
  instead of clean parameterization candidates.
- Narrowed the numeric clamp frontier packet: controlled two-comparison and library
  bridge surfaces are now recorded as covered, leaving real-corpus bound-order proof
  as the remaining blocker.
- Strengthened clamp min/max proof so branch-local positive bound-order guards
  can prove the safe `lo <= hi` path while keeping the inverse guard scoped.
- Hardened Swift factory mutation boundaries so mutation-sensitive factory
  evidence stays closed unless the required place/effect proof is present.
- Tightened semantic-pack review discipline: future behavior-changing
  semantic-pack leaf or migration PRs must preserve two durable independent
  review artifacts, resolve blocking findings before merge, and keep product
  query-regression evidence out of scratch-only `/tmp` state.

### Fixed
- Resolved the Rust `Result` API evidence runtime trigger by caching repeated
  proof work around existing pack evidence while preserving clone output; the
  focused `serde_json` comparison stayed at 0 query-regression triggers.

### Performance
- Re-ran product query-regression for the sequence-HOF tranche across the
  selected Rust, Python, JS/TS, Swift, and Ruby representatives. All five leaf
  comparisons recorded 0 investigation triggers. JS/TS `axios` showed a small
  in-budget median wall-time increase (167.22 ms -> 171.97 ms), while the Swift
  and Ruby representatives improved on their saved comparisons.
- Re-ran the hazard release refresh on the 12-repo calibration corpus for
  `nose 0.16.0`. The shipped hazard formula stayed stable (`v5` G1 AUC 0.691,
  logistic G1 AUC 0.659), so no `hazard()` recalibration was needed.

## [0.15.0] - 2026-06-22

### Added
- Added the builtin semantic-pack operating model: compiled builtin pack descriptors,
  query JSON `semantic_packs` provenance, `nose capabilities` semantic-pack support
  fields, and the `nose semantic-pack inventory` report for auditing shipped pack
  ownership, conformance refs, fixture counts, and coverage gaps.
- Added builtin semantic-pack adoption and compatibility reports:
  `nose semantic-pack adoption-gates` for optional/default promotion gates and
  `nose semantic-pack compatibility` for manifest API, installed-version, kernel
  vocabulary, and external-influence policy.
- Added semantic-pack conformance report schema v2 with executable fixture-expectation
  gates and row-level external influence preflight blockers.
- Added documentation for the builtin-first semantic-pack architecture, compatibility
  policy, adoption gates, ecosystem candidate matrix, and the pre-release kernel/pack
  boundary review.

### Changed
- Renamed the current official semantic ownership model from first-party wording to
  builtin semantic packs. The broad `nose.first_party` id remains only as a legacy
  compatibility descriptor; new official language, stdlib, protocol, library, and law
  support should use narrow builtin pack ids.
- Moved active official semantic ownership behind narrow builtin descriptors for
  language packs, stdlib/library slices, protocol packs, and value-graph laws while
  preserving existing product behavior except for additive provenance/reporting
  metadata.
- Kept local external semantic-pack manifests explicit opt-ins and metadata-only.
  Local manifests are validated and reported, but they do not influence clone
  families, ranking, witnesses, exact/near results, or value-law provenance.

### Fixed
- Split Go stdlib namespace-call ownership out of the generic builtin method-call
  compatibility pack into `nose.go.stdlib.namespace_calls`.
- Aligned semantic-pack conformance documentation examples with the current inventory
  and check JSON report shapes.

### Performance
- Kept builtin descriptor and external metadata handling out of per-node and per-unit
  analysis hot paths. The new semantic-pack diagnostics are static/reporting surfaces,
  and adoption/inventory/compatibility reports are checked independently from query
  analysis.

## [0.14.0] - 2026-06-20

### Added
- Added explicit multi-root query analysis with repeatable `nose query --root/-r <path>`, while
  keeping the single positional-root form compatible. `nose capabilities` now advertises
  `query.capabilities.multi_root`.
- Added a hidden `nose gap-impact` research diagnostic that ranks remaining lowering gaps by
  affected files, detection units, unit node/line mass, repositories, and parser-error status
  instead of by Raw count alone.

### Changed
- Tightened the `nose query` machine-readable contract. Query JSON is now schema v4, family
  locations carry member ids, `--baseline` families carry `baseline_status`, query rows expose
  `source_comparable`, family objects carry raw detector `metrics` for evaluation tooling,
  dashboard JSON exposes the stable `families[]` key, verified evidence labels distinguish
  `exact` from `shared-core`, and cross-language rows report repeated semantic volume instead of
  `~0 removable`.
- Redesigned query baselines as schema v2 `accepted-duplication` files with family ids, member
  ids, and member source digests. Pre-v2 baseline arrays are no longer supported; regenerate with
  `nose query <path> --baseline <file> --write-baseline`.
- Production reinvented-helper suggestions that only point at test helpers are now omitted with
  explicit counts.
- Split benchmark corpus pruning internals behind the stable `bench/prune_corpus.py` wrapper,
  moving manifest mechanics into `bench/corpus_prune/core.py` and CLI/self-test orchestration into
  `bench/corpus_prune/cli.py`.

### Fixed
- Corpus lowering now skips source-extension artifacts that are not analyzable source: binary
  files with source suffixes, ANSI-highlighted output files, and obvious C++ `.h` headers that
  were previously routed to the C parser. On the pinned `bench/repos` corpus this cuts parser
  `ERROR` Raw from **56,895** to **25,219** and full lowering-gap Raw from **60,332** to
  **28,444**.
- Closed measured high-impact language-lowering gaps across Python, Go, Java, Swift, Rust, Ruby,
  and TypeScript. The pass covers Python comments/continuations/dict unpack, Go type switches,
  generic/index ambiguity, `iota`, labels, and `fallthrough`, Java declaration/module and unsigned
  shift surfaces, Swift macros/directives/accessors/operators/literals/ranges/selectors/control
  flow, Rust nested constructor patterns, macro token roots, shorthand projections, and `let`
  chains, Ruby regex/case/rescue/lambda/interpolation/operator/modifier forms, and TypeScript
  decorators/static blocks. Ambiguous, type-only, and macro-only syntax is now exact-closed or
  fail-closed instead of leaking actionable Raw wrappers.
- Made checked-out benchmark corpus setup reproducible after pruning: pinned repos are reset
  before pruning, `.DS_Store` is excluded from prune/digest accounting, and the prune manifest was
  refreshed for the fresh-corpus result. Manual corpus-verify runs also have a longer timeout and
  upload logs on cancellation.
- Fixed repository CI by splitting overlong frontend test modules below the file-length ratchet
  limit and cleaning up clippy ratchet failures without changing covered behavior.

### Performance
- Re-ran representative release-build performance gates throughout the lowering work; no
  systematic slowdown was observed. Final post-change wall times on the same workspace were
  `stats bench/repos --top 40` **19.90s**, `gap-impact bench/repos --top 40` **21.97s**,
  `query sympy` **3.80s**, `query raylib` **3.25s**, and `query alacritty` **0.19s**.

## [0.13.3] - 2026-06-19

### Changed
- Removed the legacy report and review CLI surfaces. Use `nose query <path> ...` for clone-family
  exploration and `nose query <path> base=<ref>` for divergent-edit gates.
- Bulk `nose query ... all top=0 --format json` rendering now reuses one source-line cache while
  preserving byte-identical JSON. This keeps the existing all-copies `params` contract but avoids
  re-reading and anti-unifying every family independently during JSON output.
- Rebased the CI line-coverage ratchet to **83%** after the query-only CLI deletion and
  legacy-prelude merge. Current local `cargo llvm-cov --workspace --summary-only` line coverage is
  **83.68%**; keep the workflow and `scripts/check-ci-local.sh` in sync.

### Performance
- Re-profiled the checked-out `bench/repos` corpus with a release build after the render fix:
  **150/150 repos succeeded**, **0 repos >= 4s**, **82.063s total**, max **3.989s** (`sympy`).
  Representative byte-identical stage checks: `raylib` `query_render` **5284.7ms → 67.3ms**,
  `sympy` **778.7ms → 166.7ms**, and `bulma` **3124.8ms → 87.9ms**.

## [0.13.1] - 2026-06-19

### Changed
- **Corpus query speed pass.** A release-build pass over the checked-out `bench/repos` corpus now
  completes **150/150 repos** with **0 repos >= 4s**; the final saved run is
  `target/corpus-query-speed-final8/summary.tsv` (max `sympy` **3.485s**, total **77.06s**).
  The speedup comes from stage-level fixes rather than local micro-tuning: file-indexed ranking
  dedup, family-referenced generated-source classification, bounded non-CSS generated-header reads,
  dependency/large-file block-unit suppression, dense data-like function gating, large-test-fixture
  semantic skip with syntax coverage retained, skipped raw-pair materialization for grouped
  query reports, parallel shared-line IDF, and one-pass Markdown candidate verification.

### Fixed
- **Markdown dashboard verification cost.** `nose query` now computes Markdown TF-IDF cosine,
  containment, and shared-gram substance in one pass per candidate pair. On `curl`, the Markdown
  accept stage dropped from about **2108ms** to **538ms** while preserving the same relation gates.
- **Release workflow drift.** The cargo-dist release workflow now declares its intentional CI
  customization with `allow-dirty = ["ci"]`, and the file-length ratchet tolerates force-updated
  tag events whose previous tag object is no longer fetchable.

### Added
- **Faceted unit-origin metadata + origin-aware clone hints (#453).** IL units now carry compact,
  language-neutral `UnitOrigin` facets — domains (non-exclusive), subkind, body-kind,
  source-granularity, region-kind, container-kind, and evidence-flags — populated conservatively by
  each frontend (Swift, Rust, Java, TypeScript/JSX/TSX, C, CSS, HTML/Vue/Svelte markup). Extraction
  hints are now **projections** from those facets rather than from `UnitKind` alone, so
  declaration/contract clones stop misrendering as implementation inheritance: a Swift `protocol`, a
  Java `interface`/`@interface`, or a Java `record` now reads as "consolidate one shared …
  contract" instead of "extract a shared base class / mixin". Facets are **evidence, not a worth-it
  verdict and not a demotion**: `unknown` is a normal value, missing metadata falls back to the
  legacy hint with no new demotion, and origin is not part of family ids, baselines, or ignore keys.
  Surfaced additively as `locations[].origin` plus a family-view `hint_reasons[]` ("why this hint").

### Changed
- **query-JSON schema bumped to v3** for the additive `locations[].origin` and `hint_reasons[]`
  fields. Existing fields and the `extraction_shape` enum values are unchanged; `nose capabilities`
  advertises `query_json: [3]`. Legacy JSON v1 also surfaces `origin` per location when
  known.
- Swift `actor` declarations are now lowered as type units, so duplicate actors are detected like
  classes/structs (small additive recall; actors lower the same way as other reference types).

## [0.13.0] - 2026-06-18

Adds a **Swift** language frontend and brings **Markdown near-duplicate prose** detection into
`nose query` as a new domain (alongside code, CSS, and HTML), plus a Type-4 soundness fix and a
higher cross-language Type-4 coverage floor. Detection of the existing languages and the
`--format json` query-JSON v2 contract are unchanged.

### Added
- **Swift language frontend (#442).** Swift joins the first-party languages (Python, JavaScript,
  TypeScript, Go, Rust, Java, C, Ruby) with tree-sitter lowering and semantic coverage, so Swift
  copy-paste, renamed, and Type-4 same-logic clones are detected and proven like the others.
- **Markdown same-language near-duplicate prose as a `nose query` domain (epic #435).** `nose
  query` now reports near-duplicate **prose** across Markdown documents alongside code clones. Per
  *capabilities over features*, duplication has **one entry point**, so markdown is surfaced
  through `nose query` exactly as the CSS/HTML declarative track is — a "markdown near-duplicates"
  section in the human dashboard and a top-level `markdown` array under `--format json` — not as a
  separate command. Prose is not code, so it uses a deliberately separate `nose-markdown` engine:
  a character-n-gram pipeline (MinHash-LSH + winnowing + containment candidate generation →
  IDF-weighted TF-IDF verify/rank → line-level Smith-Waterman span witness), not the value-graph
  IL. Reports ranked families with a relation tier + score, an exact **span witness**, and
  orthogonal evidence (**commonness**/DF, removable lines, files). Honesty contract:
  "near-duplicate (score + witness + commonness)", never "same meaning" or "worth removing" —
  boilerplate copies are true duplicates surfaced with high commonness, never suppressed.
  Same-language only (cross-lingual/paraphrase need an LLM, out of scope). Deterministic
  (byte-identical output). Measured against frozen, **LLM-built goldens** (`bench/markdown/`, no
  human in the loop: 3 heterogeneous judges, Fleiss κ 0.70/0.71, anchor self-calibration 1.0):
  PR-AUC 0.995 / R@P95 0.96 on the code-of-conduct corpus, and an honest multi-genre baseline of
  PR-AUC **0.944** / R@P95 **0.74** across 5 doc genres, candidate-recall 1.0. Built on the
  algorithm survey in `docs/markdown-dup-detection-algorithm-survey-2026-06-18.md`. See
  [docs/markdown-duplication.md](docs/markdown-duplication.md).
  (#435 #436 #437 #438 #439 #440 #441 #444)
  - **Field-evaluation precision/usefulness fixes (#443, #447).** (P0) default vendor-dir excludes
    (`node_modules`, `vendor`, `target`, …) + `nose.toml` `exclude` globs, so a non-git project's
    `node_modules` no longer floods the report (one field project went 145 noise families → 0); a
    **min-shared-grams** match-substance floor drops thin overlaps. (P1) strip GFM table
    scaffolding (pipes/separator rows are format, not content); **strong-edge clustering** (weak
    edges corroborate but don't chain mega-families); confidence-weighted ranking. (P2) large
    multi-file clusters are reported as **templated sections** ("skeleton repeated N× across M
    files"), not a clone family — so a templated-doc blob no longer masquerades as one family.
  - **Containment-witness gate (P3, #449).** A size-disparate small-in-large containment match
    must now have a real *contiguous* shared-line block, not just scattered char-gram overlap — a
    small generic stub no longer gets pulled into a large unrelated doc by common-morpheme
    coincidence. Surgical: one field project's spurious mixed-granularity families dropped 8 → 5
    with genuine small-in-large and reworded same-size near-dups preserved.
  - **Synthetic recall-vs-edit-ratio benchmark + recall gate (#443, #450).** The golden gates
    precision; this adds the missing **recall** gate — a deterministic, self-contained benchmark
    (`nose-markdown::synth`, committed base corpus) that injects controlled edits at known ratios
    and asserts recall floors (1.00 / 0.95 / 0.85 / 0.65 at 0/0.1/0.2/0.35 edit ratio), so a
    future change that silently sacrifices recall fails CI.
  - **Multi-domain precision golden + regression gate (#443, #454).** The original precision
    golden was single-genre boilerplate (Contributor Covenant CoC), which over-stated precision.
    Added a frozen **multi-domain** golden — `bench/markdown/corpus-docs/` (165 files across 5
    genres: CLI reference, function/API reference, guides, framework docs, READMEs) +
    `golden.docs.v1.json`, built the same no-human way (Fleiss κ 0.71), wired into a precision
    regression gate (`eval::docs_golden_precision_floor`). The golden-build scripts now take paths
    so any corpus can be golden'd.

### Changed
- **Swift Type-4 exact coverage parity slice.** Swift now has evidence-backed exact-query
  coverage for five previously-open matrix cells: typed `flatMap` vs nested append builders,
  module import identity, `Dictionary[key, default:]` map-default lookup, literal `Int`
  clamp ternaries vs `min(max(...))`, and integer-gated total-order comparison absorption.
  The implementation is deliberately proof-bounded: wrong module/member/key/default
  coordinates, optional `??` defaulting, `Double` clamp forms, and overloaded/String
  comparisons remain adjacent hard negatives. The checked-in Type-4 matrix moves Swift from
  15/24 to 20/24 applicable cells, and focused probes now run through
  `nose query ... witness=exact` rather than the legacy broad-query path.
- **Type-4 coverage floor raised to ≥50%.** The checked-in coverage matrix
  (`bench/type4/coverage_matrix.v1.json`) now keeps every primary language at or above 56% of
  covered applicable cells, backed by new evidence-carrying probes (extract-method-inline,
  numeric tail recursion, …) for C, Go, and others.

### Fixed
- **`structural_fold` reassociation gated to integer heads (#434).** A Lean obligation audit (all
  24) found the right-fold→left-fold loop rewrite — proven sound over `Int` only — could admit a
  float-valued head via the coarse `ValueDomain::Number`, and float `+`/`*` is non-associative, so
  results could change. Added `head_possibly_float` (rejects float literal / `Op::TrueDiv` /
  float-typed param), measured **byte-identical on all 135 corpus repos** (0 recall cost,
  soundness gain), plus added Lean theorems for previously-unproven firing rewrites
  (`eq_commutes`/`ne_commutes`, guard merges, and a `structural_fold` float counterexample).
- **Swift implicit-member lowering gap (#452, #455).** Swift implicit-member expressions now lower
  correctly, closing a coverage gap.

## [0.12.0] - 2026-06-18

Reworks the `nose query` terminal output to match the project's reporting philosophy —
**scope-blind, plain-language, colour-aware** — and sweeps the user-facing docs for drift and
consistency. Detection behavior and the machine contract are unchanged: `--format json` still
emits query-JSON v2 and spells the witness `subdag`.

### Changed
- **`nose query` human-output redesign (#431).** Families now rank purely by extractability,
  **scope-blind** — test and production are treated alike. The old prod-first partition, the
  "(production first)" label, and the pushed `scope=prod` recommendation are gone; `scope`
  stays a neutral filter. The opaque `subdag` witness reads as **`shared-core`** throughout the
  human output, and the confidence line regroups as *proven* (exact + shared-core) /
  *copy-paste* / *similar* with a one-line legend. New **TTY-gated colour** (zero-dependency
  `mod style`): witness tags colour-coded, paths dimmed, symbols bold — disabled under
  `NO_COLOR`, when piped, and for the JSON/Markdown/SARIF formats, with column alignment
  computed on visible width so ANSI never skews the columns. The terse `grammar:` block
  becomes a runnable `explore` cheatsheet.
- **CLI surface cleanup (#431).** The legacy report/review surfaces and the experimental
  `behavioral-gate` are hidden from top-level `--help` (they still work, still warn on a TTY,
  and stay listed under `capabilities.commands.deprecated`); flag docs are self-contained
  instead of "(same as query)"; count nouns are pluralized; empty/single-directory dashboards
  no longer emit dead next-commands.

### Documentation
- **User-facing docs drift, consistency, and IA sweep (#431, #432).** Re-verified every
  user-facing page against the live CLI (clap help, query DSL parser, query JSON,
  capabilities). Reconciled the witness vocabulary (`shared-core` human ↔ `subdag` JSON);
  corrected legacy-JSON-v1-only fields wrongly attributed to query-JSON v2 (`baseline_status`,
  `ignore.expired`, `ignored_families`) and pointed query users at the `since=<baseline>` term;
  clarified that the `top` config key bounds the legacy report only; documented that `sort=sites`/
  `hazard` work under `query` and that `behavioral-gate` is hidden; renamed the usage mode
  section to "Detection modes"; added a canonical "default surface" section; de-duplicated the CSS/HTML
  detail against `languages.md`; gave Vue/Svelte their own extension table; and fixed broken
  cross-links (`awiki lint` clean).

### Notes
- **Control-flow lowering converged on shared `lower.rs` helpers (#430).** The per-language
  `if`/`for`/`while`/`stmt-as-block` lowering for C/Java/JS/TS collapsed onto three
  closure-parameterized helpers; the emitted IL is byte-identical by construction (verified on
  redis/guava/axios/bat/black), eliminating three of nose's own flagged self-clones. No
  behavior change.

## [0.11.0] - 2026-06-17

Adds a **declarative clone-detection track** — CSS and HTML/markup, by computed-style and
rendered-DOM equivalence — alongside the imperative value-graph engine, plus a cross-dialect
markup model that converges the same component across HTML/Vue/Svelte/JSX/TSX.

### Added
- **Declarative CSS clone detection by computed-style equivalence (#413, #415, #416).** CSS is
  now a first-class language on a new DECLARATIVE track that sits *alongside* (not inside) the
  imperative value-graph moat. A new `Lang::Css` + `CssRule`/`CssSelector`/`CssDecl` IL feeds an
  exact fingerprint that is the rule's **canonical computed/declared style** — value
  canonicalization in `css_value` (color `#fff` ≡ `#ffffff` ≡ `white` over the full 148-entry
  named-color table, length `0px` ≡ `0`, box-shorthand collapse, `url()`/`hsl()` spelling
  normalization) and selector/order-independent matching, but **cascade-preserving** (repeated
  property last-wins; shorthand+longhand co-occurrence kept order-sensitive). At-rule preludes
  (`@media`/`@supports`/`@container`) are canonicalized so equivalent conditions converge while
  distinct ones stay apart (closes a latent prelude false merge). Soundness is by construction
  (fingerprint *is* the computed style, no IL rewrite) plus adversarial per-rule batteries and a
  domain-namespaced hash that can never collide with an imperative one; registered as the
  `normalize.css.computed_style` (`empirical-only`) obligation. Measured by a labeled
  benchmark (`tests/css_html_quality.rs`): recall 13/13, soundness 14/14, verify gate 0 false
  merges on the frontend corpus.
- **Declarative HTML markup clone detection by rendered-DOM equivalence (#413).** New
  `HtmlElement`/`HtmlAttr`/`HtmlText` IL; every element subtree is a unit. The exact fingerprint
  is the **canonical rendered DOM** — a recursive subtree hash over lowercased tag + attribute
  *set* + *ordered* children, canon over attribute order, boolean-attr form
  (`disabled` ≡ `disabled=""`), class-token set, tag/attr case, and whitespace
  (`<pre>`/`<textarea>` kept verbatim). Inline `style="…"` reuses the full CSS computed-style
  canon. The structural `near` channel abstracts declarative leaf values, so a repeated component
  shell with different content surfaces as *similar* while identical DOM surfaces as *exact*.
- **`<script>`/`<style>`/markup multi-region files (#413).** A container file
  (`.html`/`.vue`/`.svelte`) lowers to *several* region ILs — `<script>` as JS/TS, `<style>` as
  CSS, the markup tree as HTML — all sharing the container's path, so a duplicated block in a
  component's `<style>` and a standalone `.css` form one cross-file family.
- **Cross-dialect markup clones across HTML/Vue/Svelte/JSX/TSX (#417).** All five dialects lower
  into the *common* declarative markup IL so the same component converges across dialects. JSX/TSX
  now lower to `HtmlElement`/`HtmlAttr`/`HtmlText` (was an imperative Call-tree); a new
  `HtmlControl` node wraps repeat/conditional idioms (Vue `v-for`/`v-if`, Svelte
  `{#each}`/`{#if}`, JSX `.map`/`&&`/ternary). Dialect-idiom normalization
  (`className`→`class`, `htmlFor`→`for`, `router-link`/`Link`→`a`, `to`→`href`, `:src` ≡ `src`)
  runs in the handlers. The exact channel stays sound — a loop wrapper is structurally distinct
  from a single element and **never** exact-merges with it; bound-attribute expressions are kept
  verbatim — so cross-dialect matches land on `near` unless the rendered DOM is genuinely
  identical. Measured on a realworld React+Vue+Svelte corpus: cross-dialect markup families
  0 → 9 (3 three-way), pinned by a six-test adversarial soundness battery.
- **async↔sync twins converge in the near channel — dual-view `await` (#412).** The #1
  real-world Type-4 gap (§K/§CU): an `async fn` and its sync twin (identical body modulo `await`)
  were 0 families. A dual view of the value graph keyed by `Builder.await_transparent` evaluates
  `await e → e` for the fingerprint (twins converge) while the witness keeps an
  `Opaque(VG_PROTOCOL_AWAIT,[e])` wrapper so the graded witness labels them `async-mirror` (a
  transformation, never `equal_modulo_holes`). The exact channel is provably inert
  (`await`→Raw→`exact_safe=false`): verify clean, exact families byte-identical. Synthetic recall
  0 → 6/6, hard-negative FP 0/3; modest real-corpus lift (httpx +1, most twins already converge
  via the anchor path).
- **Rust match-arm payload bindings now converge bound-name copies (#404, #390 follow-up).** A
  match arm's payload binder (the `v` in `Some(v)`) lowers to a projection assignment prepended to
  the body (`v = scrutinee.0`), so it is alpha-canonicalized and `Some(a) => f(a)` ≡
  `Some(b) => f(b)`. Conservative (`rust_bind_arm_pattern`): only unambiguous single-payload
  tuple-struct bindings and named struct-field projections; multi-element/nested patterns stay
  unbound. `nose verify --max-violations 0` clean, cross-variant (`Some` vs `Ok`) stays distinct.

### Changed
- **Compiled/distributed CSS is kept off the default surface (#424, #426).** The frontend gold
  set measured the CSS-framework default surface at ~10% worthy, mostly preprocessor *output*. A
  content-based filter (`looks_compiled_css`) now treats a `.css` carrying a build marker — a
  preserved `/*!` license banner, a versioned header, a trailing `sourceMappingURL`, a sibling
  `.css.map`, or a `.min.css` name — as `generated` (off the default surface), and
  `family_is_compiled_css_pipeline` demotes an all-CSS family with at most one non-compiled member
  (a source partial echoed through source→compiled→minified). Preprocessor *source* files stay on
  the surface; a genuine dedup spanning ≥2 source files stays. Measured on the gold set:
  **0 worthy** dropped, default-surface worthy-rate 20% → 41% (framework 11% → 31%).
- **`nose stats` JSON moved under the tool-wide `--format json` (#420).** The one-off `--json`
  flag is removed (not aliased — one way, not two; pre-1.0 diagnostic command, sole in-repo
  consumer migrated), so `stats` follows the same `--format` contract as `query`/`il`.
- **tree-sitter core upgraded `0.24` → `0.25`, grammars `tree-sitter-c` → `0.24.2`,
  `tree-sitter-python`/`tree-sitter-javascript` → `0.25.0`** (#403, unblocks the reverted
  #399/#400/#401). The bumped grammars compile to grammar ABI 15; core 0.25 accepts ABI **14
  and 15**, so the still-pinned 0.23 grammars (java/ruby/typescript) keep loading
  alongside them. Internal-only — no Rust API changes were needed, and `nose query --format
  json` output is **byte-identical** across the bump on C/Python/JS corpora (the normalizer
  absorbs the CST-shape deltas), with the soundness gate (`verify --max-violations 0`) clean.
  Validated on a `cargo clean` release build (the stale-grammar-object trap that produced the
  #402 false-green; with core at 0.25 both ABI versions load, so it can no longer recur).
- **`tree-sitter-rust` upgraded `0.23` → `0.24.2`** (ABI 15; follows #403). Behavior-neutral:
  `nose query --format json` is **byte-identical** before/after on the Rust dogfood tree
  (`crates/`) and a Rust corpus (alacritty), with the dup-gate and soundness gate clean.
- **`tree-sitter-go` upgraded `0.23` → `0.25.0`** (ABI 15; follows #403), with the required
  **`go.rs` migration**: go 0.25's one structural change is wrapping `block` / switch-case /
  select-case statements in a new `statement_list` node, so the frontend now flattens that
  wrapper (`stmt_children`) — without it every nested statement orphans to Raw, spiking the go
  Raw ratio 0.7% → 29%. With the migration the Raw ratio is **restored to 0.7%** and `nose query`
  output is **byte-identical** to go 0.23 on 12/16 go corpus repos; the remaining four differ by
  ≤4 families from go 0.25's own parse-behaviour refinements (Raw ratio equal-or-lower, soundness
  gate clean — not a lowering regression). (`type_alias` also gained a `type_parameters` field for
  generic aliases; the frontend ignores type declarations, so it has no effect.)

### Fixed
- **False merge closed: JS nullish-coalesce map default (adversarial co-evolution series 10,
  #411, §CT).** A latent oracle-blind merge — JS `m.get(k) ?? d` (nullish coalesce) shared an
  exact fingerprint with the *absence-only* defaults (`has`/`in`/`getOrDefault`/`.get(k, d)`/
  `=== undefined`), though they diverge on a present null-valued key. The null-guarded map default
  now lowers to the faithful `ValueOrDefault` (not `GetOrDefault`), and the `eval.rs`
  `=== undefined`-over-`map.get` exception is dropped. Corpus byte-identical; closes #409, #410.
- **`nose query` report locations bounded to EOF + markdown drill-down (#428: #419, #421, #422).**
  `Frontend::span()` read tree-sitter's `end_position().row + 1` verbatim, so a unit ending in a
  trailing newline reported `end_line = content_lines + 1` (past EOF); the column-0 correction
  already used in `declaration_facts.rs` is now applied, dropping out-of-bounds locations across
  the corpus to 0 (family/location counts unchanged). `id=<fam> --format markdown` now renders the
  all-copies extraction skeleton (and `full` the representative diff), composing with the
  human/JSON views; help/usage/query-json wording corrected so the `value` sort key reads as
  duplicated *volume*, not the `removable` field.
- **`nose query top=0` now shows *all* families**, instead of
  returning an empty result. The dataset build already used `top=0` for "every family"; the
  display paths (`list`, `base`, `reinvented`, and the `--format markdown`/`sarif` report) now
  agree, so `nose query <path> --format sarif top=0` is the complete-upload spelling and query
  fully subsumes truncation control. No `top=` term still defaults to 30.

### Notes
- **value-graph opaque census instrument (#405, #391 prevalence probe).** A hidden
  `nose value-census` (env-gated, zero fingerprint impact) attributes every `ValOp::Opaque` to its
  IL construct — the value-graph analog of `coverage_attribution.py`. Finding (§CS): the #391
  premise was wrong — `m[k]`/`m.get(k)` mint **no** opaque in the value graph (only the *oracle*
  bails to `Value::Err`), so #391 is a convergence/canonicalization problem, not opaque-coverage;
  Index/Field/membership carry ~0 opaque mass and #391 audits below the opaque bar.

## [0.10.0] - 2026-06-15

Breaking: **`nose query` becomes the primary surface and the legacy report/review surfaces are
deprecated** (both still work, with an interactive one-line nudge; removal is slated for a
later release).

### Added
- **`nose query` is now a complete surface** over the same family dataset:
  - **Explorability (#374):** DSL negation (`field!=value` / `path!~substr`), **set-membership
    OR** (`witness=exact,subdag` matches either; `!=` over a comma-set drops all of them), an
    `at=FILE:LINE` selector (a stable family handle across edits), a `same_symbol` evidence field
    + facet (the parallel-variant signal), an `existing_helper` field on `call-existing-helper`
    families (names the member to call — and marks it `role: "existing-helper"` — so it isn't read
    as one more copy to fold), and a `spotclass` facet (`leaf-only` vs `structural`) that
    separates near families whose varying spots are clean value-leaves from those with genuine
    logic divergence (computed on demand from the graded witness — only when queried, for cost).
  - **Analysis flags:** `--mode`/`--min-*`/`--exclude`/`--cache-dir`/`--ignore-file`/
    `--semantic-pack`/`--config`, with the same analysis options.
  - **CI gate:** `--fail-on any`/`new` with `--baseline`/`--write-baseline`, reusing the shared
    gate/baseline/ignore logic — `nose query <path> --fail-on any` is a drop-in gate.
  - **A structured, versioned JSON contract** ([query-json](docs/query-json.md), schema v2)
    across every view, advertised as `capabilities.schemas.query_json`, plus `--format
    markdown`/`sarif` report output (using the shared report formatters over the query selection).
  - **Object model — query the whole dataset, not just families:** `group=` buckets now carry
    summed removable lines and rank by them (`group=dir`/`group=file` is a duplication hotspot
    map), `file` is a new group key, the `family` view emits fold-graph links
    (`subsumes`/`subsumed_by` — the related `id=` handles, not just a count), and a new
    `reinvented` view surfaces the reinvented-helper channel ("call the existing helper") that
    was previously available only in the legacy report.
  - **Decision completeness — act in one turn:** `full` skeletons annotate each varying spot
    with a coarse value-class hint (`⟨param N: literal|name|call|expr|block⟩`) for the helper
    signature (#374 item 6), and the family object carries proof depth — `value_nodes` (the
    shared value-multiset size an exact family proves identical) and per-location
    `shared_subdag` spans (where a sub-dag clone's proven shared computation lives).
  - **Temporality — query the loop, not a snapshot:** `since=<baseline>` exposes each family's
    `status` (`new`/`changed`/`unchanged`) against a saved snapshot as a queryable field —
    `status=new` filter, `group=status` facet, `status` in JSON. Unlike `--baseline` (which
    hides accepted families for the gate), `since=` hides nothing; `since=B status=new
    --fail-on any` is the composable equivalent of `--baseline B --fail-on new`.
  - **Divergent-edit view — `base=<git-ref>`:** the [`nose review`](docs/review.md) pipeline
    surfaced under query. Detects families at the ref and flags the ones a diff changed in one
    copy but not its siblings (a likely un-propagated fix), each item carrying `fire_eligible`
    (the §BV proven-shared-logic verdict); `base=REF --fail-on any` is the CI gate, firing only
    on the proven case. Reuses review's detection verbatim, so the fire precision is identical.
- **Analysis — `nose stats` separates protocol-boundary Raw from lowering-gap Raw (#390).**
  Constructs lowered as deliberate fail-closed boundaries (`await`, `try`/`?`, `defer`, `go`,
  `channel_*`, `select`, `yield`) are `Raw` by design, not coverage gaps. `stats` now reports
  `boundary_raw` (overall + per-language) and tags each unhandled kind `boundary`/`gap`, so the
  lowering worklist (`coverage_attribution.py`) isn't misled into unsoundly "fixing" a boundary.
  Corrected corpus picture: rust/go genuine lowering gap is **0.37%/0.18%** (the rest is
  boundaries); the remaining fixable mass is parse-failure `ERROR` (a grammar axis) and
  low-value C type-level declarations. See experiments §CR.
- **Analysis — Rust constructor patterns now lower as variant tests (#390).** A `match`/`if
  let`/`while let` test on `Some(v)`/`Ok(_)`/`Point { x, y }` lowered the whole pattern to an
  opaque `Raw` node (and split copies differing only in binding name); it now lowers to the
  constructor *path* (the discriminant), parallel to a unit variant like `None`. Measured: corpus
  Rust `Raw` ratio **2.623% → 1.347%**, soundness clean (0 false merges), gold-set Rust
  worthy-recall +1 with no regression elsewhere. (The variant *condition* is now Raw-free;
  whole-family convergence for copies differing only in the bound name needs binding extraction,
  a follow-up.) See experiments §CP (the coverage worklist) and §CQ.
- **The legacy report surface is deprecated** in favour of `nose query`. It still works (an interactive run
  prints a one-line nudge); `capabilities` moves it from `commands.stable` to
  `commands.deprecated`; docs lead with `query`. Removal is slated for a later release.
- **`nose review` is deprecated** in favour of `nose query <paths> base=<ref>` (which runs the
  same detection — a parity test holds them identical). It still works (interactive nudge);
  `capabilities` moves it to `commands.deprecated`. Removal is slated for a later release.

### Deprecated
- The legacy report surface (and legacy JSON v1 contract) and `nose review` — migrate to `nose query`
  (`query <path>`, `query <path> base=<ref>`) and the query-JSON v2 contract.

### Documentation
- **The docs lead with `nose query`.** README, the wiki [home](docs/home.md),
  [getting-started](docs/getting-started.md), and the full [usage](docs/usage.md) reference now
  present `nose query` as the everyday command — explore, one-shot report (`--format markdown`),
  PR check (`base=<ref>`), CI gate (`--fail-on`), and the versioned JSON contract. The legacy
  report and `nose review` are documented as deprecated aliases, and usage is reordered so the
  primary command and the shared Ranking / detection-mode sections come before the deprecated
  legacy reference. The CLI `--help` text (`long_about`, the primary/legacy summaries) was
  updated to match.
- **Code↔docs drift sweep.** Fixed the [capabilities](docs/capabilities.md) example
  (`commands.stable` no longer lists `review`; `deprecated` adds it; `schemas.query_json` added);
  migrated the [agent-recipe](docs/agent-recipe.md) decision procedure to query-JSON v2 field
  names; added a legacy JSON note to [query-json](docs/query-json.md) pointing to query-JSON v2;
  corrected [clone-types](docs/clone-types.md) (`near` is part of the default surface, not
  opt-in); updated [languages](docs/languages.md) for the #390 boundary/gap Raw split; and
  refreshed the stale `nose query` dashboard examples against the shipped output.

## [0.9.1] - 2026-06-15

Documentation release: lead with `nose query`, and a full code-docs drift sweep. No
behavior change to `query`/legacy report/`review`/`--fail-on` or the legacy JSON v1 contract.

### Changed
- **Docs lead with `nose query`.** README, [home](docs/home.md),
  [getting-started](docs/getting-started.md), [agent-recipe](docs/agent-recipe.md), and
  [design](docs/design.md) §2 now present `nose query` as the interactive/agent exploration
  entry point, with the legacy report framed as the one-shot report plus the frozen JSON contract and
  the `--fail-on` CI gate — both over the same dataset. The legacy report is **not** deprecated.

### Fixed (code-docs drift)
- **Default query mode** in [configuration](docs/configuration.md) said `["syntax","semantic"]`;
  the real default is `["syntax","semantic","near"]` (matches the CLI and `README`).
- **The verify oracle now models IEEE-754 floats** ([oracle-value-model](docs/oracle-value-model.md)
  §1 still said "there is no Float", contradicting #342 and its own §3.3/§6); the input battery's
  "starved `Str` model" narrative was stale (Parts 3–6 ship distinct-string/list, element-mutation,
  float, and int32 rows); the canon-preservation baseline was corrected to 0 and the #369
  up-to-abort attribution untangled from the series-9 cases.
- **"directory" not "module"** in the `getting-started` report-reading guide and the
  `architecture` ranking formula (#363); **all-copies** (not "a pair") shared-line wording.
- **Benchmark reproducer** ([benchmark](docs/benchmark.md)) now passes `--rank extractability`
  (the no-flag default sorts by `value` and won't reproduce the headline P@10); canon-preservation
  described "up to abort" (#369); `extractability` description gains the member-span heterogeneity
  penalty (#365) in [field-evaluation](docs/field-evaluation.md); `clone-types` near threshold
  `0.70`; `query-json` example `surface_counts` includes the always-emitted `generated`/`declaration`/`shallow`.
- **Hazard re-calibration checklist** ([hazard-release-checklist](docs/hazard-release-checklist.md))
  quick-check no longer over-triggers on display-only/reorder changes (e.g. #365/#366) — it compares
  the calibrated feature fields sort-independently, with a display-vs-feature note (`shared_lines` ≠
  `shared_weight`).
- **Legacy JSON v1 contract test** now asserts the always-emitted `shallow` surface count (fixture
  + `support.rs` had drifted); `--show` help lists the `reinvented` view; a stale `family_hint`
  doc-comment said "modules". Experiments log: the duplicate `§CA` anchor was disambiguated
  (default-surface-noise is now `§CO`).

## [0.9.0] - 2026-06-14

### Added
- **`nose query` — a stateless, self-describing exploration surface for agents (#359).** A new
  opt-in subcommand over the *same* family dataset: with no terms it prints a
  landing dashboard, terms slice (`field=value`/`>`/`<`/`path~substr`), facet (`group=FIELD`), or
  open a family (`id=FAM`, add `full` for the all-copies extraction skeleton). Every result is
  self-describing and ends in **runnable `nose query …` next-commands**, so an agent navigates by
  following links — no schema to learn, no `jq` to author. Each row carries the all-copies payoff
  economics (`M/REP shared, Pp · ~N removable`); the surface is production-first, default-surface-
  consistent (`all` widens), folds overlapping slices, and is evidence-never-verdict (unknown
  fields/values error loudly; deterministic). Validated by 4 rounds of LLM-as-judge on 6 corpus
  repos ("a functional superset of the legacy report, more honest per-family"). The legacy report,
  `--fail-on`, and the legacy JSON v1 contract are unchanged; the shared dataset builder is factored out so both share one
  deterministic family build. MCP is deliberately *not* added (a Skill is the intended packaging).
- **Family-level actionability vocabulary in query JSON (#11).** Two new optional fields make a
  family's triage *machine-readable as classification, not a verdict* (no `refactorability_score` /
  `confidence` — that judgment is the consumer's, design §2):
  - `actionability_reason` — why a family is **not** a clean default candidate: `trivial`
    (`mean_lines` ≤ 4, measured 0.95 precision), `shallow-extraction`, `declaration-run`, or
    `generated-source`. Absent for a clean candidate. `trivial` is a new decidable demotion (to
    the `hidden` surface); proven channels never carry it.
  - `extraction_shape` — the decidable structural shape of the fix for a clean candidate
    (`call-existing-helper` / `extract-helper` / `extract-method-from-block` / `consolidate-type`
    / `extract-base-class` / `consolidate-cross-language`) — the same decision the human `→` hint
    renders in prose.

  The judgment-deep half (worthy-fixture vs intentional scaffolding) is deliberately not a code —
  it stays the consumer's call, carried as evidence. `idiomatic-repetition` was evaluated and is a
  measured NO-GO (no decidable rule separates it from real same-file production duplication; see
  the [default-surface-noise-audit](docs/default-surface-noise-audit-2026-06-14.md)).
- **Default-surface honesty: `shallow-extraction` demotion + production-first human report
  (#263, #264, #11).** A fresh-repo head-of-ranking audit
  ([default-surface-noise-audit](docs/default-surface-noise-audit-2026-06-14.md)) measured the
  bare-default query surface as ~58% test-scope token-level copy-paste and only 4–5% proven
  channels. Two measured, principle-respecting levers:
  - Unproven families whose extracted helper would be mostly parameters (`params` ≥ a third of
    `shared_lines`) are classified `shallow` (a new `recommended_surface` value / `surface_counts`
    bucket) and omitted from the default human surface — kept in `--format json --top 0`. The cut
    labeled at 0.89 precision (−34–36% of the default surface on the audit repos), and never fires
    on a proven channel.
  - The human report now leads with production findings and ranks test-scope duplication beneath a
    `── N test-scope families …` separator (or a `+N more` footer under `--top`). `scope` stays a
    context tag, never a worthiness penalty: nothing is dropped — test families stay ranked, in
    JSON, and one `--scope test` away (`--scope prod` hides them).

### Changed
- **Test-scope findings carry a scaffolding triage caveat (#264).** A test-scope family's `→`
  hint now appends "test scaffolding: consolidate only a genuinely shared fixture/helper, not
  per-scenario setup" — Arrange/Act/Assert setup is often duplicated on purpose, so extraction can
  hide each scenario's intent. It is a caveat, not a verdict (the worthy fixture-vs-scaffold call
  is the reader's and is not feature-decidable); `mixed` test↔prod leaks get no caveat, and the
  high-parameter caution still wins when both apply.
- **Report `shared`/`removable` headline on the all-copies basis (#366).** `shared_lines` and the
  derived `~removable` now count lines invariant across **all** of a family's copies (the same
  all-copies anti-unification `nose query` reports), not just the representative pair — which
  over-stated families whose 3rd+ copies diverge (serde's 25-copy `serialize_newtype_variant`
  read `11 shared → ~264 removable`, now `4 → ~96`). Gold-set measured neutral (held-out P@10
  flat, worthy-recall byte-identical; experiments §CL). `params`/`varying_spots` stay
  representative-pair (the all-copies hole count regressed held-out, and it keeps the legacy JSON v1
  `params↔varying_spots` invariant); legacy JSON v1 schema unchanged.
- **Foldability-aware `extractability` ranking (#365).** The default ranking gains a member-span
  **heterogeneity** penalty (`× 1/(1+CV)`, same-language): copies that vary widely in length are
  not one shape, so no single helper folds them — a decidable proxy for signature/arity
  heterogeneity (on the v5 labelset, not-worthy families carry ~2.7× the span CV of worthy ones).
  Demotes the low-foldability family that ranked #1 in most corpus repos (serde's 25 heterogeneous
  `Serializer` methods → #2; the clean numeric writer takes #1). Gold-set measured: held-out P@10
  flat, worthy-recall invariant (the penalty only reorders); experiments §CM.
- **Extraction proposal aligns across all copies (#360).** `--show proposal` and `nose query
  id=FAM full` anti-unify over **all** of a family's copies (not just the two largest), so the
  drafted helper is safe to apply to every copy — pairwise by default, full alignment on drill.
- **Directory terminology (#363).** Human-facing output says "directory/directories": nose's
  spatial unit is the parent directory, not an under-defined "module". The query-JSON `modules`
  field name is kept for v1 compatibility.

### Fixed
- **Canon preservation up to abort (#369).** The soundness oracle's canon-preservation gate
  flagged 4 spurious violations in libsodium `fe25519` limb arithmetic: on impossible inputs (an
  int bound to an array parameter), the unit traps (`ret: Err`) on both the core and full IL,
  differing only in the partial effects recorded before the trap. The gate now judges preservation
  *up to abort* — two aborting runs are equivalent regardless of pre-trap effects — so `nose verify
  --max-violations 0` reads PRESERVED on the pinned corpus again. `Ok→Err`/`Err→Ok`/differing
  results still trip; the soundness/false-merge lane is unchanged. Experiments §CN.

### Notes
- **Measured NO-GOs** (recorded so they are not re-attempted): JSX-markup detector filtering
  (#353) and tier-2 sibling-family folding (#358) were both evaluated and rejected on measurement
  — see the experiment log.

## [0.8.0] - 2026-06-14

### Added
- **Lean obligation for indexed-element read-forwarding (`normalize.value_graph.index_writes`,
  #343).** The #337 read-forwarding now carries a machine-checked proof (analogous to
  `field_writes`): forwarding the just-written `(base, index)` place is sound; a write to a
  distinct place preserves a place's value (so a forward survives a provably-different write);
  and same-place (aliasing) writes are order-sensitive — so a forward must be invalidated on a
  possibly-aliasing write and element writes stay ordered effects. The `proof-obligation` marker
  is restored on `index_state.rs`; the obligation is `proven`.
- **Falsification-driven distinguishing-input search for `nose verify` (`--falsify`, #317).**
  The fixed battery only finds a false merge when a hand-curated row happens to feed the
  distinguishing input (e.g. two distinct strings to two untyped params — the #283-C class).
  `--falsify` institutionalizes that: for each fingerprint-equal group the battery found equal,
  it SEARCHES a value-kind-rich input domain (two distinct strings/lists, int32-wrapping ints,
  float magnitudes, mined constants; seeded/deterministic, budget-bounded) for a row that
  distinguishes two members — a false merge the battery's input starvation missed, counted
  toward `--max-violations`. Unlike broadening the global battery (which manufactures impossible
  type-incoherent rows), it compares group members against each other and never touches the
  canon-preservation check, so the spurious-violation hazard does not arise. Offline/opt-in: the
  query path and the default `verify` gate are unchanged. The engine re-derives the #283-C
  distinguisher by search (regression test) and finds 0 new false merges on the full pinned
  corpus (the value model already separates every checked group). (oracle-value-model §7.)

### Performance
- **Interactive `nose query` no longer pays for the graded witness it does not show.**
  The graded witness (#315) is serialized only by `--format json`; the human and SARIF
  surfaces never render it. Enrichment now runs only when JSON is emitted, so a default
  human query skips it entirely — ~2.8s of a ~4.6s `--mode near` query on netty (3249 near
  families), now ~1.9s. JSON output is unchanged. Referent resolution in the witness is
  also indexed (sorted call-target evidence + a name-by-span map) instead of an
  O(units × evidence) query, and the anti-unification hot path no longer clones argument
  vectors. A `NOSE_TIME`-gated `enrich` stage timing was added.

### Fixed
- **Soundness oracle now witnesses int32 bitwise (#344).** A JS-family `a & b` / `a | b` /
  `a ^ b` / `~a` coerces its operands to int32, so the interpreter (the `nose verify` oracle)
  now evaluates them under int32 wrap (`0xF_0000_0003 & 0xF_0000_0005` is `1`, not the bigint
  `0xF_0000_0001`) instead of arbitrary-precision i64. The query fingerprint already split JS
  bitwise from bigint via the `ToInt32` floor (#283-D); this makes the oracle agree with that
  split rather than be blind to it, widening the verify gate's coverage. Query unchanged (family
  delta 0); a `verify_battery` row with high-bit-overlapping ints makes the wrap observable.
  The deferred **full fixed-width canon** (reconverging JS `a&b` ≡ Java-`int` `a&b`) was
  **measured unnecessary**: disabling the int32 narrowing changes 0 families on the full 105-repo
  pinned corpus, so the floor is the correct stopping point. (oracle-value-model §3.2/§6.)
- **False merge closed: fully-untyped float `+`/`*` associativity — the `Value::Float` kind (#342).**
  `(a+b)+c` and `a+(b+c)` over params with no float marker (`float_assoc.py`) computed different
  floats (`(1e16 + -1e16) + 1 = 1` but `1e16 + (-1e16 + 1) = 0`) yet shared one fingerprint, the
  last open case of the #283 C-float cluster. Closed by shipping both halves of the float value
  kind: the interpreter gained a real IEEE-754 `Value::Float` (an `F64` newtype whose
  behavior-comparison `Eq` canonicalizes NaN/±0), and a `verify_battery` float row feeds untyped
  params adversarial magnitudes so the soundness oracle WITNESSES the non-associativity; the value
  graph (and `algebra`) hold the source grouping for a truly-untyped param in a dynamically-typed
  language (`possibly_float`). The hold is **associativity-only** — commutativity is preserved
  (`a+b+1 ≡ b+a+1`, same grouping) by a grouping-preserving rebuild, and `: int`/`Number`-typed
  chains still fully reassociate. **Recall delta 0 on the full 105-repo pinned corpus** (4309 →
  4309); verify clean on type4/coevo and 15 dynamic-language repos. Remaining float work is
  breadth (a full Int↔Float coercion lattice), not a soundness gap. (oracle-value-model §3.3,
  value-float-kind-design.)
- **False merge closed: in-place array-element mutation is now modeled (#337).** `swap`
  (`t=a[i]; a[i]=a[j]; a[j]=t`) and `clobber` (`a[i]=a[j]; a[j]=a[i]`) compute different
  results (`swap([1,2],0,1)` → `[2,1]`, `clobber` → `[2,2]`) but shared one
  `exact-value-graph` fingerprint: an indexed store was an opaque effect that never updated
  readable state, so a later `a[i]` read re-derived the pre-write value. Now a `base[index]`
  READ that follows a write to that exact place FORWARDS to the written value
  (`value_graph/index_state.rs`), so the two element-write traces — and thus the fingerprints
  — differ. The element WRITE stays an ordered effect (order-sensitive, sound under index
  aliasing); forwarding is installed only for an unconditional, top-level, non-loop write and
  is invalidated by any effect/branch/loop, so it can only cost recall, never soundness. The
  interpreter mutates the array in place in lockstep (`interp.rs`), so the `nose verify`
  soundness oracle WITNESSES the difference (a new battery row feeds a list base with two
  distinct int indices) instead of being blind to it. Split-only: corpus family delta 0
  (type4 20→20), verify clean. A Lean obligation (cf. `normalize.value_graph.field_writes`)
  is a tracked follow-up. (oracle-value-model §7.3.)
- **False merge closed: float-TYPED-param `+`/`*` is no longer reassociated (#283 C-float).**
  A `+`/`*` chain over float-typed params — `: float` (Python), `f64` (Rust), `double` (Java),
  `float64` (Go), `number` (TS) — is now held unassociated even with no syntactic float leaf:
  the float-ness comes from the param's type evidence (`proven_float` via the param domain).
  Held in BOTH layers: the `algebra` IL pass (`chain_has_float` now also matches float-typed
  param cids, not just float literals / `/`) and the value graph (`proven_float` rebuilds the
  source grouping). The value-graph fix also covers the **string-coercion `+` path** that
  JS/TS/Java route through — previously a `double a,b,c` chain was proven non-concat and so
  flattened+sorted there, leaking `(a+b)+c ≡ a+(b+c)`. Now `def f(a: float,b,c): (a+b)+c`
  fingerprints distinctly from `a+(b+c)`. Split-only: int-typed and untyped chains still
  associate, so corpus family delta is **0** (type4 20→20); verify clean. Only the
  fully-untyped float chain (`float_assoc.py`) remains — undecidable without types, the
  genuine `Value::Float` kind (§3.3).
- **False merge closed: syntactic-float `+`/`*` is no longer reassociated (#283 C-float).**
  Float `+`/`*` is non-associative (`(1.0 + a) + b ≠ 1.0 + (a + b)`), so a chain with a
  syntactically-float leaf — a float literal or a `/` (true-division) result — now keeps its
  source grouping in BOTH the `algebra` IL pass (`chain_has_syntactic_float` → leave the tree
  intact) and the value graph (`proven_float` → don't flatten the AC chain), so the two
  groupings fingerprint distinctly. Closes the documented `(a+b)+c ≡ a+(b+c)` float-literal /
  division cases. Integer reassociation and same-grouping float clones still converge; corpus
  family delta ≈ 0 (sympy −1, all others 0), verify clean. (The earlier note that this needed
  the full Float value kind was a misdiagnosis — the fingerprint is structure-sensitive; the
  grouping was lost at `algebra` reassociation, which is gateable. The float-**typed-param**
  case is now closed too — see the entry above.)
- **False merge closed: float subtraction is no longer reassociated (#283 C-float, partial).**
  A `-` carrying a proven-float operand (a float literal, a `/` true-division result, or a
  float-typed param) is now kept as a literal `Sub` rather than routed through the
  associative `+` normalization (`a - b` ≡ `a + (-b)`) — so `(1e100 + x) - 1e100` (≈ 0.0, the
  large term swallows `x`) no longer shares an `exact-value-graph` fingerprint with the
  regrouped `(1e100 - 1e100) + x` (= x). Integer subtraction still normalizes and converges;
  corpus family delta is 0. The pure-`+`/`*` float case (`(a+b)+c ≡ a+(b+c)`) is NOT closed:
  the fingerprint flattens AC chains to a leaf sequence, so it is grouping-insensitive by
  design and needs the Float value kind, not a canon gate (the finding, recorded in
  [oracle-value-model §3.3](docs/oracle-value-model.md)).
- **False merge closed: dynamic module rebind via `globals()['f'] = …` / `setattr` (#307).**
  Reassigning a module function without a `global` declaration — `globals()['helper'] =
  other` or `setattr(<module>, 'helper', other)` — left `helper` looking like its `def`
  body, so callers of `helper()` across files that rebind it differently false-merged. Such
  rebinds are now recognized structurally and the string-literal key resolved (by content
  hash) to the module function it names, which then joins the `ModuleRebind` exclusion (no
  inlining / content-keying / exact channel) the lexical `global f; f = …` form already got.
  Conservative — it can only split fingerprints, never merge; corpus family delta = 0 (the
  pattern is absent from the pinned corpus).
- **Dataflow copy-propagation no longer makes two real-semantics-unsound moves (coevo
  series 9 oracle residue).** The single-use temp inliner (1) moved a temp's read past an
  indexed store that clobbers it — `t = a[i]; a[i] = a[j]; a[j] = t` became `a[i] = a[j];
  a[j] = a[i]`, turning a swap into "set both to `a[j]`" — because the hazard check's
  `collect_writes` ignored that `a[i] = …` mutates `a`; and (2) inlined a possibly-raising
  read into a comprehension filter lambda, eliding its `Err` when the iterable is empty.
  `collect_writes` now records the root var of an `Index`/`Field` store target, and the
  inliner skips uses in a conditional/repeated position (lambda body, `If` branch, `Loop`).
  This closes every remaining `nose verify` canon-preservation violation across the corpus
  (netty/sympy/guava → 0); the value-graph fingerprint is essentially unchanged (family
  delta ≈ 0). The deeper limit that array-element mutation is not modeled (so `swap` ≡
  `clobber` still share an exact fingerprint) is an oracle-blind value-model gap recorded as
  OPEN in `docs/oracle-value-model.md` §7.3 and `bench/coevo/false_merges/`.
- **`nose verify` interpreter propagates `Err` from either operand (coevo series 9 oracle
  follow-up).** A comparison whose erroring operand sat on the *right* (`0 == b[s]` after
  the sound `==`/`!=` operand-ordering canon) read as a concrete `Bool` instead of raising,
  because `eval_bin_op` short-circuited `Err` only on the left and `bin`'s fallthrough took
  `0 == Err` as `Bool(false)`. That made the canon look like a behavior change on
  type-incoherent battery rows — a spurious canon-preservation false positive. `bin` now
  propagates `Err` symmetrically (the twin of `un`'s `Not`-of-`Err`); the left short-circuit
  stays for laziness. Verify-only (`interp.rs`), so query output is byte-identical. Closes the
  equality-over-`Err` false-positive class: **sympy 20 → 2 canon-preservation violations,
  netty 3 → 2**, no false merges. The narrower effect-trace and comprehension-context residue
  is scoped in [oracle-value-model §7](docs/oracle-value-model.md).
- **Two cross-/intra-language false merges closed (adversarial co-evolution series 9).**
  - **JS bitwise *shifts* are now int32.** #283-D narrowed JS `& | ^` (and `~`) to int32 so
    they fingerprint distinctly from arbitrary-precision Python/Ruby bitwise, but `<<`/`>>`
    were left un-narrowed — so JS `a << b` (which shifts `ToInt32(a)`) false-merged with
    Python's arbitrary-precision `a << b`, though e.g. `1 << 31` is `-2147483648` in JS and
    `2147483648` in Python. JS shifts now narrow their shifted operand at the build site.
  - **Ruby `*` is held ordered.** `*` is string/array *repetition* in Ruby and asymmetric —
    `"ab" * 3` → `"ababab"` but `3 * "ab"` raises — yet the algebra pass folded a constant
    to the chain's end and the value graph sorted operands by hash, false-merging the two.
    `*` is now commuted only when sound: Ruby gates on no operand being a possible
    string/sequence; Python repetition (commutative, `3 * "ab"` == `"ab" * 3`) and
    JS/TS/Java/Go/C numeric `*` are unaffected. Corpus output is byte-identical (the merges
    were latent); the soundness oracle stays clean. See [experiments §CK](docs/experiments.md).
- **Graded witness now sees definition-site decorators** (#315 follow-up). A decorator's
  arguments are dropped at lowering, so `@click.argument("x")` and
  `@click.argument("x", metavar="m")` produce the same value graph — the witness used to
  grade such a pair `equal_modulo_holes` while their configuration differed (the gap the
  PR #319 qualitative review found). The witness now compares the two copies'
  decorator/attribute **source lines**: a difference becomes a `decorator` hole, fires the
  `decorator-differs` pattern, and demotes the claim. Language-aware — a leading `@` is a
  decorator in Python/Java/JS/TS and an *instance variable* in Ruby (ignored); Rust uses
  `#[…]`. The witness's soundness is now recorded as the `empirical-only` Lean obligation
  `detect.graded_witness`. Anti-unification re-ranking was also measured on the gold set
  and left unadopted (within-noise: dev +2pp / held-out −1pp P@10); the default ranking is
  unchanged. See [graded-witness](docs/graded-witness.md).

### Added
- **Graded equivalence witness for near families** (#315). Same-language `near`
  (`structural-similarity`) families now carry a `witness.graded` object that
  anti-unifies their two representative copies' value graphs into "equal except *k*
  holes" — each hole classified (`literal`/`input`/`field`/`call`/… are clean
  parameters; `shape`/`arity`/`unmodeled`/`extra-sink` are structural divergence) with
  its differing source text per side, recognized divergence `patterns`
  (`effects-reordered`, `sink-superset-*`, `fragment-containment`, `low-substance`),
  and a soundness-relevant referent check: a name both copies consume that resolves to
  *different* definitions fires `referent_mismatches` and demotes the claim
  (fail-closed), while an unresolved name becomes a scoped `caveat_names` entry. The
  `equal_modulo_holes` grade is the near-channel counterpart to the exact channel's
  proof — evidence, not a Lean-backed theorem, scoped to the modeled unit *body*
  (definition-site decorators/annotations and signatures are out of scope; tracked
  follow-up). Validated full-corpus (104 repos: 86% of near pairs at *k* ≤ 3, exact
  control 100% *k* = 0) and by independent qualitative review. See
  [graded-witness](docs/graded-witness.md) and [query JSON](docs/query-json.md).

### Changed
- **The reinvented-helper channel is promoted to the default surface.** A hand-labeled
  [field audit](docs/reinvented-helper-audit-2026-06-13.md) of all 17 corpus findings
  measured 94% genuine value-duplications and 71% directly actionable (non-test); the
  bare `nose query` report now LISTS the non-test findings instead of a one-line count.
  Test-container findings (`container_in_test` — where "calling the helper" would make a
  test circular) are a decidable judgment-deep class (§2b), excluded from the default but
  kept under `--show reinvented` and in the additive JSON.

### Fixed
- **Three value-model false merges from the packed `Const` key** (#313). The value-graph
  `Const(u32)` packed a literal's kind tag and its value/hash into one u32, with too few
  bits — so an int could wrap its kind nibble into the boolean range (`x + 536870914` ≡
  `x + True`), truncate to 32 bits (`0` ≡ `2^32`), or a string collide in #308's 28-bit
  mask (`"geU"` ≡ `"aaha"`). `ValOp::Const` now carries the kind explicitly
  (`ConstKind`) plus the FULL i64 value / 64-bit hash, so nothing wraps or truncates; the
  #308 string mask is removed. Found by adversarial co-evolution series 8
  ([experiments §CI](docs/experiments.md)); one of the merges was introduced by #308.

### Fixed
- **String-literal `+` no longer commutes** (#308). A string literal's value-graph `Const`
  key carried its content hash via `0x2000_0000.wrapping_add(h)`, which for a high-bit hash
  wrapped OUT of the `String` class range — so `const_value_domain` misread the kind and
  `proven_non_concat` wrongly admitted the operands to `+` commutativity, false-merging
  `"p" + "q"` with `"q" + "p"`. String keys now mask the hash into range
  (`string_const_key`), shared between the frontend's `LitStr` and the synthesized empty
  string so cross-language map-default lookups still converge. Surfaced as a residual by
  adversarial co-evolution series 7 ([experiments §CH](docs/experiments.md)); `nose verify`
  flagged it as a hard violation.

### Fixed
- **Three keyword/argument false merges, found by attacking the just-shipped #304/#305
  binding code** (adversarial co-evolution series 7, [experiments §CH](docs/experiments.md)):
  - **Spread arguments** (`f(*args)`, `f(**d)`) were stripped at lowering, so `stats(*xs)`
    false-merged with `stats(xs)`. A new `Splat` IL node keeps a spread distinct; the
    inline/oracle fail closed on its dynamic arity.
  - **`global`-rebind via tuple-unpack / aug-assign / walrus** (`global helper; helper,_=...`
    / `helper += 1` / `(helper := ...)`) escaped the #302 single-identifier check, so the
    rebound function's callers still false-merged. A post-lowering pass now records the
    rebind for every assignment form; recall stays precise (a local `helper = 5` is not
    gated).
  - **Reordered effectful keyword arguments** (`f(a=g(), b=h())` vs `f(b=h(), a=g())`) were
    merged by the #304 name-sort, though Python evaluates arguments in source order. The
    sort is now gated on `reorder_safe` — pure reorders still converge, effectful ones stay
    distinct.

### Fixed
- **A `global`-reassigned function no longer false-merges its callers** (#302). A
  module function rebound from inside another scope (`def setup(): global helper;
  helper = ...`) does not bind its `def` body at call time, but its callers were given
  `DirectFunction` evidence and inlined that body — so two files reassigning `helper`
  to different things false-merged their callers (`helper(a)*10` ≡ `helper(a)*10`
  though `helper` differs). The frontend now records a `ModuleRebind` source fact on a
  `global`-declared assignment (the `global`/`nonlocal` keyword is otherwise dropped at
  lowering), and call-target evidence + content-keyed seeding withhold the name. Precise
  where the [series-6](https://github.com/corca-ai/nose/pull/303) reassigned-anywhere
  predicate over-fired: a local `helper = 5` (no `global`) carries no fact and stays a
  valid target — measured recall-neutral across all 36 Python-bearing corpus repos.

### Fixed
- **Keyword arguments now bind by name, not position** (#301). A Python call
  `helper(b=p, a=q)` lowered to byte-identical IL as `helper(a=p, b=q)` — the keyword
  names were dropped — so two callers passing different `(name → value)` mappings
  false-merged as an "exact behavior match" (e.g. `(p-q)*3+p` vs `(q-p)*3+q`). Keyword
  arguments now lower to a `KwArg` node carrying the name; the value graph keys a call's
  keyword args by name (so `f(a=p, b=q)` ≡ `f(b=q, a=p)` but ≠ `f(a=q, b=p)`), and both
  interprocedural inlining and the behavioral oracle bind keywords by the same plan. A
  recall *gain* as well as a soundness fix: same-mapping reordered keyword calls now
  converge. Ruby was already sound (it keeps keyword keys as distinct literals).

### Added
- **Reinvented-helper containment findings** (experimental). A new exact-grade finding
  class: a function that reimplements an existing pure single-return helper inline
  instead of calling it, matched by the helper's whole-body value-graph hash appearing
  as an interior sub-DAG of the container. Callers of the helper (or of a
  behaviorally-equal twin) are excluded — calling is the fix, not the smell — and
  idiom-sized helpers are floored out (≥ 20 source tokens, ≥ 8 value nodes). Surfaces
  as a one-line count in the human report (`--show reinvented` lists findings) and an
  additive `reinvented_helpers` array in query JSON. Measured on the 105-repo corpus:
  16 findings, 16/16 value-exact on hand-labeling, including a real upstream bug
  (h2database's `getGarbageCollectionCount()` still calls `getCollectionTime()`).

### Changed
- **Interprocedural pure inlining generalized** beyond straight-line helper bodies.
  Loop accumulators, builder loops, guard clauses, exhaustive if/else tails, and
  nested proven calls now inline into caller fingerprints behind an evaluation-time
  sink fence (any effect/throw/break/field-write or in-loop return fails closed to the
  opaque content-keyed call), with a recursion cycle guard and a body-size ceiling.
  Callers of a loop helper now converge with the hand-inlined form, and callers of
  body-identical helpers converge regardless of helper name — in the `near` channel;
  exact-channel admission of such calls is deliberately deferred until its precision
  is measured. Soundness re-verified: `nose verify` clean on the corpus stress repos,
  byte-identical output across thread counts, sympy query cost +2.4%.

## [0.7.0] - 2026-06-12

### Fixed
- **Three-way `/` division no longer false-merges across languages** (#283-D). `/` is
  *true-float* in Python 3 / JS (`7/2 == 3.5`), *floored-int* in Ruby (`7/2 == 3`, like
  Python `//`), and *truncated-int* in C/Go/Java/Rust (`-7/2 == -3`). A single `Op::Div`
  for all merged Python `a/b` with C `a/b` (and Ruby `a/b`) though they differ. A distinct
  `Op::TrueDiv` (Python/JS) vs `Op::FloorDiv` (Ruby, like Python `//`) vs `Op::Div`
  (C-family) fingerprints them apart: Python `/` ↮ C `/` ↮ Ruby `/`, while Python `/` ≡
  JS `/` and Ruby `/` ≡ Python `//` still converge. The i64 interpreter models `TrueDiv`
  like truncated `Div` — blind to the float result but consistent within the op (which only
  compares with itself), so no false merge; an honest float result needs the `Float` value
  kind (deferred). Zero corpus recall change (4294 → 4294 families); `nose verify` SOUND.
- **JS int32 bitwise no longer false-merges with arbitrary-precision bitwise** (#283-D).
  JS-family languages coerce every bitwise operand to int32 (`a & b` is
  `ToInt32(a) & ToInt32(b)`, the result an int32); Python/Ruby bitwise is
  arbitrary-precision. They differ outside int32 range (`2^40 & 2^40` is `0` in JS,
  `2^40` in Python), so one `Bin(BitAnd)` for both was a confirmed active false merge
  the i64 oracle was blind to. The value graph now wraps the **leaf** operands of a JS
  `& | ^ ~` expression in a `ToInt32` narrowing node: the fingerprint differs from
  arbitrary-precision bitwise (merge closed), while wrapping only leaves keeps the op
  structure intact so the De Morgan (#284) and idempotence (#283-B) canons still fire
  over int32. Within JS, `a&b` still commutes with `b&a`. Zero corpus recall change
  (4294 → 4294 families); `nose verify` SOUND. Shifts (`<< >> >>>`) and the IL-interpreter
  int32 modeling (restoring the oracle's safety net) are deferred follow-ups; see
  `docs/oracle-value-model.md` §3.2.
- **Untyped `a + b` no longer false-merges with `b + a`** (#283-C). `+` *commutes* only
  for numbers — for strings/lists it is *ordered* concat (`"x"+"y" ≠ "y"+"x"`). The
  detector reordered `+` operands whenever neither was *proven* a string/list, which for
  an untyped param is optimistic. The fix, in three precise pieces:
  - The verify oracle already models strings as an order-sensitive free monoid, but its
    input battery never fed two distinct strings to two params at once, so it read SOUND
    while the merge was live — the battery now has order-sensitivity rows (#294) and the
    oracle witnesses it.
  - The `+`-COMMUTATIVITY gate (`add_values_not_concat`) now requires **at least one**
    operand to be `proven_non_concat` (genuine evidence it is never a string/list — never
    the optimistic inference, the #283-B channel). That is the exact sound condition: if
    one operand is numeric then any other either commutes or hits `num + str → Err` in
    every order. So `x + 4`, `x*x + y*y`, and any sum touching a number still commute;
    only `a + b` with two concat-possible operands stays ordered.
  - `+`-ASSOCIATIVITY (`(a+b)+c ≡ a+(b+c)`) is sound for ALL types (concat is associative),
    so the AC canon still *flattens* untyped `+` — only the operand *sort* (commutativity)
    is gated. And a `Reduce(Add)` (a `sum`) forces its elements numeric, so the per-element
    `+` of `sum(x+y for …)` is commuted in that context, keeping generator ≡ loop ≡ `reduce`
    cross-form convergence.

  Zero corpus recall change (4294 → 4294 families on `bench/repos`); `nose verify` SOUND.
  The audit surfaced ~15 latent false merges encoded in the test suite's own fixtures
  (untyped `+` commutation as a "clone" vehicle), now corrected. The `(a+b)+c ≡ a+(b+c)`
  *float* non-associativity half of C stays open — it needs the `Float` value kind (D-div);
  see `docs/oracle-value-model.md`.
- **`-(-a)` and `a & a` / `a | a` no longer false-merge with a bare `a` on untyped
  params** (#283-B). These identities hold only for numbers — on a list/string the
  inner op Errs, so `-(-a)` Errs while `a` does not. Two layers conspired to merge
  them anyway: the value-independent `algebra` pass cancelled `-(-x) → x`
  unconditionally (it has no operand type), and the value graph's `Num` gate trusted
  an OPTIMISTIC param domain that infers `a: Num` *from the very `-`/`&` being
  rewritten* — circular, since the canonical `a` then carries no numeric constraint.
  Fix: the algebra pass now preserves `-(-x)` (mirroring the `!!x → x` it already
  defers), and the cancellations gate on `proven_numeric` — genuine evidence only
  (numeric literals, annotated / pack-typed params), never the self-referential
  inference. An untyped `-(-a)` stays distinct from `a`; an annotated `a: int` still
  cancels. Zero corpus recall change (4294 → 4294 families on `bench/repos`); the
  pinned corpus held no untyped occurrences, so the merges it removed were all latent
  false merges (the §AS scenario). Remaining #283 sub-findings: C (untyped `+`
  commutativity, oracle-blind) and the `/`-division / int32 parts of D.
- **Floored vs truncated `%` no longer false-merges across languages** (#283-D).
  Python/Ruby `%` is floored (remainder takes the divisor's sign); JS/Go/Java/
  Rust/C `%` is truncated (dividend's sign) — they differ on sign-disagreeing
  operands (`-1 % 3 == 2` floored vs `== -1` truncated). A single `Op::Mod` for
  all languages merged them (a false merge the verify interpreter, also blind,
  could not catch). A distinct `Op::FloorMod` is now lowered for Python/Ruby and
  evaluated with floor semantics: Python `%` no longer merges with JS `%`, while
  Python ≡ Ruby and JS ≡ Go still converge (recall preserved). The remaining
  #283-D cases — three-way division semantics (`/` is true-float in Python/JS,
  floored-int in Ruby, truncated-int in C/Go/Java/Rust, with no float in the
  interpreter model) and JS bitwise int32 narrowing — are root-caused in the
  issue and remain open.

### Added
- **Three sound recall rules from coevo §CE / #284** — behaviorally-equal forms
  the exact channel now converges, each sound for ALL inputs (no type gate)
  because the error behavior is preserved on both sides (unlike the §BA identity
  rewrites): `abs(abs x) ≡ abs x` (idempotence), `~(a&b) ≡ ~a|~b` / `~(a|b) ≡
  ~a&~b` (bitwise De Morgan, the bitwise twin of the algebra pass's logical
  one), and `max(max(a,b),c) ≡ max(a,max(b,c))` (MIN/MAX flattening — they were
  per-level commutative, now associative-flatten-eligible too; associative on
  the ternary semantics, total even for NaN). Corpus verify unchanged (zero new
  false merges); hard negatives lock min≠max and `~(a&b)`≠`~(a|b)`.

### Fixed
- **Embedded `<script>` extraction (Vue/Svelte/HTML) is now context-aware** (#280,
  coevo §CE). The byte finder was naive `find_ci`, so five real shapes broke it:
  a `</script>` inside a JS string truncated the block (missed dup); a
  commented-out `<script>` was analyzed as live and the span swallowed the
  surrounding markup; a Vue 3.3 `generic="T extends Record<string, number>"`
  attribute `>` was taken as the tag end (span started mid-tag); an unclosed
  `<script>` (valid HTML) was dropped (missed dup); and trailing markup left as
  blank lines made the whole-block span bleed past `</script>`. The extractor now
  skips HTML comments, finds the tag-end `>` outside quoted attributes, finds
  `</script>` outside JS strings/comments, extracts an unclosed block to EOF, and
  truncates the analyzed buffer at the last script byte so spans stop at the
  content. Plain and multi-block extraction, `lang="ts"` detection, and
  same-as-plain-JS convergence are unchanged.
- **`--cache-dir` now reproduces cross-file imported-literal convergence** (#275).
  The cache keyed each file's units on its source bytes and lowered files
  independently, skipping the corpus-level `resolve_imported_immutable_bindings`
  pass — so a cached query under-merged an `imported LOOKUP.get(k)` with an inline
  `{…}.get(k)` that the non-cached query converges. The cached path now lowers and
  resolves the whole corpus every run (the smaller half of the work, §BQ) and
  caches only the dominant normalize+extract step, keyed on an interner-independent
  value-retaining hash of each file's **post-resolve** IL. Cached output is now
  byte-identical to non-cached (incl. imported-literal families); editing a
  provider's literal invalidates dependents' entries; warm-cache speedup is
  retained (~2.2× on sympy). Cache schema bumped v7 → v8.
- **Soundness: effectful operands of a commutative operator no longer false-merge**
  (#283 sub-finding A, experiments §CE). The value-graph canonicalizer sorted a
  commutative/AC operator's operands by structural hash, so `print(a) + print(b)`
  converged with `print(b) + print(a)` though their observable effect order
  differs (a false merge `nose verify` confirms). It now sorts only when every
  operand is effect-free (no call/HOF/lambda/loop/opaque node in the subtree);
  effect-free numeric operands still converge (`a+b+1 ≡ 1+b+a`). The remaining
  #283 sub-findings (optimistic-Number rewrites, untyped `+` commutativity, the
  language-blind verify interpreter) are root-caused in the issue and remain open.

### Security
- **Adversarial co-evolution series 5 found latent false merges in the soundness
  core (P0 #283, experiments §CE)** — the cardinal sin (design §1). The
  value-graph node-multiset fingerprint is blind to a commutative operator's
  operand order, so `print(a)+print(b)` and `print(b)+print(a)` get one exact
  fingerprint though their observable effect order differs (`nose verify`
  confirms); optimistic `Number` inference makes `-(-a)≡a` / `a&a≡a` merge
  untyped params; untyped `a+b≡b+a` is wrong for string/list concat; and the
  verify interpreter is language-blind (Python `%` ≡ JS `%`), so the oracle
  itself masks cross-language merges. All LATENT — `nose verify bench/repos`
  stays green (the corpus lacks these shapes, the §AS scenario). Reproducers
  checked in at `bench/coevo/false_merges/`. Fixes are moat work (value-graph
  effect sinks, genuine-Num proofs, interpreter language-awareness) tracked in
  #283; no behavior change shipped this entry.

### Fixed
- **Adversarial co-evolution, series 4** (experiments §CD, issue #279) — the AST
  declaration classifier's first attack plus the difference-evidence and
  encoding surfaces:
  - **Declaration classifier: call-shaped entries inspect their children**
    (S4-C1). `const { a = steal() } = require('lit')`, a computed key, and a
    Ruby `require('x') { … }` block smuggled live calls onto an import line
    because the node-kind match returned before recursing; the JS binding name
    and Ruby block must now execute nothing. Plain destructuring stays wiring.
  - **`N of M lines shared` is honest** (S4-C2): the displayed count is now the
    representative pair's physical invariant-line count, so the summary can no
    longer read `5 of 6 shared, 2 spots differ` (5+2>6) or undercount repeated
    identical lines; the majority-voted set still drives ranking weight.
  - **UTF-8 BOM no longer flips classification** (S4-C3): a BOM'd import-only
    file stays a declaration run (stripped in the classifier and prescreen),
    matching the IL-lowering path that already tolerated it.
  - Embedded `<script>` text-extraction defects deferred (#280, grammar-driven
    boundary detection is frontend core work); coverage rows adopted for Rust
    `extern crate`, Go `package`, Ruby `require_relative`.

### Changed
- **The AST declaration classifier is cost-neutral** (§CC addendum): the
  migration's serial per-file re-parse cost +29% wall on family-dense query runs
  (measured A/B vs the prior binary); a sound-direction prescreen plus
  parallel candidate-file parsing brings sympy to 4.67 s and a 1,364-file TS
  app to 0.55 s — at or under the pre-migration baseline, with byte-identical
  classification.
- **Declaration classification now rests on AST facts** (experiments §CC):
  `nose_frontend::declaration_facts` derives per-line declaration/comment/code
  facts from the tree-sitter AST (ERROR subtrees never count as declarations;
  stray code on a declaration line poisons it), replacing the four-times-
  hardened text line grammar (−351 lines net). The 47-row adversarial battery
  transferred unchanged. Corpus effect: +14 families correctly classify
  (recovered fail-open leaks: multi-line imports with trailing comments,
  star-imports, mid-file `use` blocks); zero worthy-label cost.
- Deferred-queue dispositions: #269 closed (synthetic-only, revisit condition
  recorded), #270 closed (Phase-3 entry gate added to the semantic-kernel
  roadmap: pack expansion requires a priced consumer case), #275 escalated to
  a reproduced `--cache-dir` equivalence violation (imported-literal
  convergence disappears under the cache; reproducer on the issue).

### Fixed
- **Adversarial co-evolution, series 3** (experiments §CB, issue #274; method
  upgrades: executable self-verified packets, the bench/coevo packet ledger,
  claim-direction slot rules):
  - **Structured-ignore selectors are now ALL-members** (S3-C4): a
    `paths: ["vendor/**"]` entry no longer suppresses a family whose other
    copy lives outside the glob — first-party duplication could previously
    pass `--fail-on any` silently. An entry describes families wholly inside
    its selectors; partial coverage keeps the family reported. **Migration:**
    widen entry globs to cover every member (or use `family_id`).
  - **Declaration wiring lines validate their payloads** (S3-C1): from-clause
    sources must be lone string literals, Python simple-form name lists and
    Java/package dotted paths must be name-shaped —
    `import { x } from Math.max("a", "b");` no longer classifies.
  - Honest fences documented: baseline keys are span/path/mode-sensitive (pin
    `--mode`, re-baseline after refactors — every drift direction is loud);
    `is_test_loc` markers are ecosystem conventions, not a "never" guarantee.
  - Cache/cold query code-path asymmetry deferred with reproduction notes
    (#275); coverage rows and caution-boundary tests adopted from the
    informed auditor.
- **Adversarial co-evolution, series 2** (experiments §CA, issue #272): first run
  with fresh-subagent attackers (blind/informed modes, persona rotation — now in
  the runbook). The blind grammar-lawyer found what two authored passes missed:
  open multi-line declarations consumed interior lines unvalidated and closers
  were suffix checks (`os.Exit(1))` could "close" a Go import block;
  `require 'fs' + 1` rode arithmetic on a require; `#include <stdio.h> int x = 1;`
  rode a definition on a directive) — interiors now validate as per-language
  specifiers, closers match strict shapes, and C/Ruby arguments must be lone
  string literals. The "call the existing helper" hint no longer bypasses the
  high-parameter caution. Seven untested-but-supported declaration shapes locked
  as fixtures (incl. ASI imports, `pub(crate) use`); the query-JSON contract
  checker now requires the `generated`/`declaration` surface-count keys and the
  checked-in v1 example was refreshed. The review `--fail` gate and the query-JSON
  contract survived their blind attackers with zero violations. Corpus price
  after all tightening: unchanged (2,265 declaration families, zero
  reclassification).
- **Adversarial co-evolution, series 1** (experiments §BZ, issue #268): five
  white-box campaigns against nose's own claims. Claim-violation fixes — the
  declaration filter now enforces a *single-statement discipline* (a line mixing
  a declaration with code, e.g. `import pdb;pdb.post_mortem()`, a multi-declarator
  `require`, or a Ruby modifier-conditional `require`, can no longer classify;
  shapes found verbatim in the corpus); the "call the existing helper" hint never
  points production copies at a test-code or generated-file helper; the
  declaration classifier reads each file once per query instead of once per family
  member. Corpus price after all tightening: identical (2,265 declaration
  families, zero worthy-label loss). Two priced findings deferred with
  measurements: few-huge-files inputs serialize `normalize+extract` (#269), and
  semantic-laws provenance is structurally gated to ~zero field probability
  (#270 — the clamp-law escalation was refuted five-for-five by sound gates,
  explaining the LawPack audit's zero-provenance result). The runbook gained the
  performance/determinism attack surface, the claim-violation pricing asymmetry,
  defense-deferral verdicts, and measured campaign costs.

### Added
- **Triage ergonomics from the 0.6.0 field feedback** (issues #263/#264):
  - **Opportunity grouping**: families whose members are overlapping slices of
    the same source regions fold under their best-ranked family in the human
    report (`↳ N overlapping slice families fold into this entry`); query JSON
    keeps every family and marks slices with `overlap_primary_id` (additive).
    Grouping is presentation policy — baselines, ignores, `--fail-on`, and the
    JSON family list are unchanged.
  - **`--scope prod|test|all`** on `nose query`: keep one side of the test
    boundary (`prod` drops all-test families but keeps test↔prod leaks).
    An explicit consumer choice; the default stays `all`.
  - **"Call the existing helper" hint**: when exactly one family member is a
    whole named function and the rest are inline blocks/fragments, the hint
    becomes `N sites reimplement `name` — call the existing helper (file)` —
    the family's own equivalence already proves the replacement is safe.
  - **High-parameter caution**: extraction hints at ≥6 varying spots add
    "review readability; a smaller helper for the invariant core may fit
    better" instead of overclaiming a clean extract.
  - **Evidence tags in the human report**: each family line now names its
    equivalence witness (`exact behavior match`, `shared core computation`,
    `copy-paste`, `near-duplicate`) — the JSON has carried this since #222.

### Changed
- **Declaration runs leave the default surface** (experiments §BY, design §2b):
  a family whose every member span is only import/include/`use`/re-export
  declarations is real duplication the language mandates per file — there is
  nothing to extract, so it no longer occupies the default report,
  `--fail-on`, markdown, or SARIF surfaces. It stays in `--format json
  --top 0` as `recommended_surface: "declaration"` (a classification, not a
  deletion), is counted in the human report's omitted line
  (`N declaration-run`), and `ranking.surface_counts` gains a `declaration`
  field. Priced on the 105-repo corpus: 2,265 families across 43 repos leave
  the default surface with zero worthy-labeled families reclassified. The
  filter is fail-open: any span not provably all-declarations stays on its
  ranked surface.
- **design.md gains §2b (the decidability boundary) and §2c (the bare default
  is the product)**: mechanically-decidable non-actionability is the
  detector's job (the dual of "judgment-deep worthiness belongs to the
  calling agent"), and the no-flags `nose query` report is the first-user
  surface that evidence-based filters defend.

## [0.6.0] - 2026-06-11

### Changed
- **CLI usability pass for first-time users.** `nose query`, `nose review`, and
  `nose stats` now **error on a named path that doesn't exist** (a typo'd path
  in a CI gate must fail loudly) instead of warning and exiting 0; a path that
  exists but contains no supported files still warns and reports an empty query.
  Top-level help and command descriptions were rewritten to match the current
  default channel mix (`syntax,semantic,near`, stale since the #241 flip) and
  mention `nose review`; the command list is ordered by user journey (`query`,
  `review` first) with one-line summaries (details live in each command's
  `--help`). The human query report prints a friendly line instead of
  `0 clone families … (showing 0)` when nothing is found, and ends with a
  one-line hint pointing at `--show diff`, `--show proposal`, and `--top 0`
  when extra views weren't already requested. README and getting-started were
  refreshed to match (quick-start sample output, `nose review` introduction).

- **`nose review --fail` now fires on the conservative gate tier by default**
  (#245, experiments §BV): only findings where the diff provably touches lines
  the changed copy shares with its un-updated sibling (by the family's own
  proof for exact-value-graph families; by varying-spot subtraction for
  token/fuzzy families), excluding all-test scaffolding. Measured on the §BR
  judge-labeled replay: every genuine missed propagation kept, 73% fewer fires,
  3.7× precision. **Migration:** `--fail-on any` restores the old
  fire-on-anything behavior. Review JSON findings gain `fire_eligible`,
  `witness_kind`, `scope`, and per-changed-site `touches_shared`; human output
  marks gate-firing findings with `[gate: touches shared lines]`.

- **`nose query`'s default channel mix is now `syntax,semantic,near`** (#241,
  experiments §BM): omitting `--mode` also runs the fuzzy Type-3 `near` channel
  at its standard `0.70` acceptance floor. Measured on the 105-repo corpus,
  the flip lifts held-out worthy-recall 88.5% → 96.7% with held-out P@10
  *improving* 55.5% → 58.6%; the cost is a larger default report
  (+22% default-surface families corpus-wide, mostly production scope).
  **Migration:** an explicit `--mode` (or config `mode`) is unaffected — it
  replaces the default exactly as before. CI gates and baseline users should
  pin `--mode` (e.g. `--mode syntax,semantic` for the old mix) or re-baseline
  with `--write-baseline`, since a default-mode query now reports more families
  and `--fail-on any` can newly fail. `nose review`'s default is **unchanged**
  (`syntax,semantic`): review feeds a gate, where false fires cost more than
  missed candidates, and the §BM pricing covered the query surface only.
  `nose capabilities` advertises the new `query.default_modes` truthfully.

### Added
- `NOSE_ANCHOR_MIN_WEIGHT` research knob: overrides the sub-DAG anchor weight
  floor (default 20). The #248 sweep (experiments §BW) measured floor 8 at
  +0.9pp held-out worthy-recall with flat P@10 and consolidated corpus
  families, but 3× more small families on near-only gate surfaces — so the
  default stays conservative and recall-first consumers can opt in.
- `nose verify`'s oracle now explores BOTH arms of a symbolic If/ternary
  condition under recorded assumptions instead of bailing the unit (#244,
  experiments §BU): conditioned, never guessed — each path's trace carries a
  symbolic assume marker, so explored-path disagreements can only reach the
  advisory lane, never the hard SOUND gate. Bounded fail-closed at 3 symbolic
  decision sites per execution (a new census-visible `path-bail` reason; 2,101
  units corpus-wide). Interpretable units 29.2% → 31.3% on the 105-repo corpus
  with verify SOUND everywhere; loop conditions and the strict `run_unit`
  contract (canon validation, fragment oracle) are unchanged.
- Ruby `for x in xs … out << e` builder loops now converge with comprehensions
  and builder loops across languages in the exact semantic channel (#247,
  experiments §BT). The shovel is admitted as an append only through the
  active-builder seed proof (`out = []`); an integer-seeded `<<` stays a shift,
  a parameter receiver never builds, and `each`-block builders remain pack-gated
  (no Enumerable inference from a method name).

### Performance
- Queries are 2–4× faster end-to-end on the benchmark corpus (sympy 20.0 → 4.7s,
  redis 3.9 → 1.0s, git 2.7 → 1.1s wall; experiments §BQ) with byte-identical
  output. The evidence passes and semantic-evidence queries that dominated
  `normalize+extract` were quadratic — per-node helpers re-walking the whole
  `il.evidence`/`il.nodes` tables — and now go through index-backed lookups:
  the anchor-span evidence index everywhere (emit-path dedup included, plus a
  new binding-hash bucket and a staleness sentinel that survives
  `clear()`/`retain()`), new lazy span→nodes and scope→assignments arena
  indexes, a one-pass `ScopeMutationFacts` walk in binding evidence, and a
  per-file (was per-unit) pure-inline candidate registry shared through
  `ValueFingerprintContext`.

### Fixed
- Ruby `for x in xs` loops are no longer excluded from the exact channel:
  tree-sitter-ruby wraps the iterable in an `in` node, which lowered to an
  exact-unsafe `Raw("in")` and split every Ruby `for` loop from its
  cross-language equivalents (#247).
- `nose review --format json|sarif` now emits its machine contract (an empty
  findings envelope) instead of a human sentence when the diff has nothing
  reviewable — e.g. an adds-only change. Found by the #243 fire-precision
  replay: a JSON consumer parsing review stdout broke on exactly those PRs.
- Rust units inside an inline `#[cfg(test)] mod tests` now classify as test
  scope (the path+name heuristic tagged them `prod`, distorting triage — the
  #216 audit's alacritty family). Locations carry `in_test_module` in query
  JSON; a copy-paste run crossing test functions counts as test scaffolding
  when every overlapping unit sits in the test module.
- **Soundness:** five fingerprint erasure classes no longer collapse working code
  onto stubs (#210, experiments §BP): Python `try/except/else` kept its `else`
  clause (black's try/import wrapper ≡ `return self`); Ruby `begin/rescue/else`
  moved `else` out of handler position; C/Go/Rust dereference STORES stay
  computed places (`(*nr)++` merged with bare `return 0` stubs — 38 pairs in git
  alone); Go type-switch arms survive lowering (a recursive traversal merged
  with a constant stub at exact-safe); try handlers are erased only for provably
  non-throwing bodies; element-free loop effects are keyed by the iteration
  source (for-in keys vs for-of values); and the oracle respects declared
  parameter type domains plus 2-arg scalar min/max arity. `nose verify` now
  reports zero hard violations on all 105 corpus repos.
- The verify oracle's hard SOUND gate is scoped to the product's exact claim
  (`exact_claim_eligible` in nose-detect: strict-exact-safe + the
  degenerate-fingerprint size floor); lossy-fingerprint collisions are a
  diagnostics lane and declaration-divergent or symbolic disagreements are
  advisory leads, so the gate measures exactly what the exact channel asserts.
- Combining `--mode syntax,semantic` no longer drops an exact semantic family when
  the syntax channel also creates a same-file window that collapses to one reported
  site. Such single-site windows are not clone families and no longer participate
  in rank-time overlap subsumption, so adding the syntax channel cannot erase an
  otherwise reported semantic region.
- Query JSON `family_id` values are now unique for distinct reported families that
  share the same files and symbol names but point at different spans, especially
  hidden exact-fragment families. The ID now includes each member's displayed
  path, language, span, unit kind, symbol name, and fragment proof metadata; old
  baselines can still classify re-keyed overlapping families as `changed`, but
  structured ignores by `family_id` may need a one-time refresh.
- Fresh benchmark-corpus reconstruction works again: `bench/setup_repos.sh`
  now has its missing file-level prune helper checked in, guards that the helper
  exists before cloning, and writes a deterministic
  `bench/labels/prune_manifest.json` audit artifact with a post-prune corpus
  digest.
- Semantic queries no longer stack-overflow when a recursive helper is referenced
  from inside one of its own callback bodies while extracting a block or exact
  fragment. The value graph now excludes the enclosing function/method from the
  per-unit inline registry, preserving bounded inlining for sub-unit
  fingerprints. This fixes the `rxjs` corpus crash and keeps the 105-repo bench
  corpus green in semantic JSON mode.
- **Soundness:** a seeded selection loop (`best = 0; … if v > best: best = v`) no
  longer merges with the true builtin selection (`max(…)`) — the seed clamps the
  result (empty or all-negative input returns the seed), so it is
  behavior-defining. Selection reductions now carry their seed in the value
  fingerprint; equally-seeded loops still converge with each other. Found by
  `nose verify` the moment 2-argument `min`/`max` became interpretable; the
  mislabeled adversarial benchmark case was flipped to a hard negative.
- **Soundness:** Python `//` no longer shares a fingerprint with `/`. Floor division
  is its own IL operator (`FloorDiv`, quotient toward −∞) with matching interpreter
  semantics, so `5 / 2` (2.5) can never merge with `5 // 2` (2).
- **Soundness:** JS/TS `>>>` (zero-fill shift) no longer collapses onto `>>`
  (sign-extending shift); Python `@` (matmul) no longer collapses onto `*`. Both
  keep a raw shape keyed by their own operator spelling.
- **Soundness:** a strict null check (`x === null` / `x !== null`) no longer merges
  with the nullish family (`x ?? d`, `x == null ? d : x`) — strict and loose checks
  differ on every `undefined` input. `=== undefined` against a proven typed
  `Map.get` result still converges with `??` (there the strict check is the
  faithful absence test). `x ?? d` still converges with `x == null ? d : x`.
- **Soundness:** compound assignments with an operator the IL does not model no
  longer silently degrade: JS `x ??= y` now desugars to `x = x ?? y` (it lowered
  as `x += y`); Java `x >>>= y` lowered as `x = y`; unmapped operators across
  Python/JS/Go/Rust/Java/C/Ruby now keep a raw shape keyed by the operator
  spelling instead of defaulting to `Add` or plain assignment.
- Two different unmapped binary operators over the same operands no longer share a
  raw fingerprint — the raw fallback now keys by the operator spelling.
- The interpreter oracle evaluates 2-argument `min`/`max` (the 2-way selection
  `[a, b].min()` canonicalizes to) instead of erring — closing an oracle blind
  spot on exactly the convergences the value graph claims.

### Added
- Generated-code markers now reach query JSON: the generated-header index the
  human report already used is computed for every output format, locations
  carry `looks_generated`, all-generated families report
  `recommended_surface: "generated"` (re2c output used to reach agents as
  `default` — the #216 audit's gap #3), and `surface_counts` gains a
  `generated` bucket. Partly-generated families stay on their ranked surface
  with generated members flagged.
- Block locations now carry `enclosing_unit` (the host function/method) in
  query JSON — structural blocks via the fragment recovery path, copy-paste-run
  blocks via a new span lookup over the unit set, and same-span method/body
  pairs resolve to the method. Every sampled #216 audit block had `name: null`
  with nothing to anchor a discussion to.
- Query JSON families now carry `varying_spots` difference evidence: per varying
  spot, both representative copies' absolute line ranges and trimmed text —
  consistent with `params` by construction. With the witness's shape-vs-value
  Jaccard split, a data-table family (the #216 audit's arrow case) is
  classifiable from JSON alone.
- Query JSON families now carry an agent-facing equivalence `witness` naming WHY
  the members merged: `exact-value-graph` (with the shared multiset size),
  `shared-sub-dag`, `copy-paste-run`, or `structural-similarity` (with mean
  value vs shape Jaccard). The #216 audit's top gap — `shared_lines: 0` with
  `mean_score: 1.0` was uninterpretable on a real cross-language Type-4 family.
- A query-JSON agent-usability audit artifact records whether an LLM agent can
  decide and act from the JSON alone: 14/18 sampled families were decidable, and
  the four failures fix the evidence roadmap — no equivalence witness on default
  families, no difference evidence, generated-content markers unsurfaced, and
  missing enclosing unit names (docs/query-json-agent-audit-2026-06-10.md).
- Ruby `**` now lowers to the shared exponentiation operator and converges with
  Python/JS `**`.
- Compact CLI regression fixtures now pin the real-corpus strict-nullish hard
  negatives: `x ?? d` / `x == null ? d : x` stay separate from `x === null ? d :
  x`, and loose `!= null` object guards stay out of the strict non-null object
  guard family.
- Query JSON `ranking` now includes `surface_counts`, a pre-`--top` breakdown of
  `default`, `review`, `hidden`, and `debug` families plus the same breakdown for
  exact-fragment families. This makes the human-action surface explicit for
  integrations that should filter `recommended_surface == "default"`.
- A three-reviewer fragment-quality audit artifact for Java/Python hidden/review
  exact-fragment families now records the criteria, votes, and policy decisions
  behind the diagnostic-surface follow-up.
- A LawPack provenance audit artifact now records the 105-repo and targeted
  real-corpus pass for `nose.value_graph.laws`: the pack is active in query JSON,
  but the current two proof-backed laws produced no real clone families with
  `semantic_laws` provenance.
- The design §5 recall-ceiling probe (`bench/labels/recall_ceiling_probe.py` plus
  its dated artifact) now measures the residual sub-DAG / pure-inlining recall
  headroom on the v5 gold set: a 2.0% optimistic ceiling (0.6% at the shipped
  anchor weight), answering the recall-mechanism gate no-go and routing the
  residual to unit-extraction coverage and the fragment statement-window axis
  (experiments §BJ).
- An independent miss-mining arm (`bench/type4/miss_mining.py` plus its dated
  artifact) now measures in-the-wild unreported same-computation pairs beyond
  the nose ∪ jscpd label pool: 593 detector-suggested candidates corpus-wide,
  audited as overwhelmingly generated/scaffolding with a handful of
  worthy-shaped misses — and the audit exposed the #202 channel-merge family
  drop (experiments §BK).
- An oracle exclusion census (`nose verify --exclusion-census`, merged by
  `bench/labels/merge_exclusion_census.py`) now baselines real-corpus oracle
  coverage: 4.5% of function units are interpretable and 90.8% of
  fingerprint-equal pair mass carries no behavioral check, with opaque calls and
  field reads as the dominant, structure-keyed coverage targets. The companion
  `--leads` merge records 179 behavior-equal fingerprint-split groups (5 with
  vj ≥ 0.7) as convergence leads (experiments §BL).
- The interpreter oracle now models opaque calls and unproven field reads as
  identified SYMBOLIC values (recorded in the ordered effect trace) instead of
  bailing the whole unit: real-corpus oracle coverage rose from 4.5% to 29.4%
  of function units, and oracle-verified fingerprint-merge pairs from 9.2% to
  31.3%. Symbolic-trace disagreements go to a separate advisory lane — the hard
  SOUND gate and canon-preservation stay concrete-only, and the completeness /
  under-merge direction keeps its concrete meaning (experiments §BL.1). The
  corpus pass also exposed a pre-existing degenerate-fingerprint false-merge
  class, filed as #210.

### Changed
- Tiny test-only exact-fragment scaffolding now stays on the hidden diagnostic surface
  instead of the review surface: all-test fragments with enclosing context and mean span
  ≤3 lines, plus all-test effect/body fragments up to 4 lines. Larger test setup
  fragments remain available for review.

### Performance
- Minified-bundle-sized files no longer hit a quadratic cliff: `nearest_scope`
  and evidence-record lookups were per-query linear walks over all IL
  nodes/records and are now lazy per-file indexes. A 246 KB minified JS file
  went from 227 s to ≈ 2 s in normalize+extract (~118×), and ordinary repos get
  ~3× faster normalize+extract. Profiler-driven (`sample` + `NOSE_TIME=1`).
- Large Java test files with many imported API occurrences no longer spend
  minutes revalidating the same import-shadow proof. Imported occurrence
  validation now reuses a per-file function/local-shadow cache; the
  `commons-lang` semantic query outlier went from ≈119 s to <1 s in
  normalize+extract, with identical family ids.

### Removed
- Pre-release compat shims: `seq_surface_contract_evidence_for_node`,
  `unshadowed_global_symbol` (spelling fallback), `builtin_demand` and the legacy
  `BuiltinDemand` enum (superseded by `builtin_demand_profile`), the superseded
  `lcs_ratio` scorer, the unused `minhash::estimate`, and the never-constructed
  `EvidenceEmitter::Legacy` variant.

## [0.5.0] - 2026-06-05

### Added
- Strict Type-4 proof facts for case-sensitive string prefix/suffix predicates across
  Go, Java, JavaScript/TypeScript, Python, Ruby, Rust, and embedded script surfaces.
  The benchmark now includes same-surface and cross-surface positives plus affix,
  direction, and wrong-receiver hard negatives.
- Strict Type-4 proof facts for static literal collection membership across Go,
  JavaScript/TypeScript, Python, Ruby, Rust, and embedded script surfaces. The detector
  now converges Python `in`, literal receiver `includes/include?/contains`, and Go
  `slices.Contains` while keeping substring contains and arbitrary receiver contains
  outside strict semantic reporting.
- Strict Type-4 proof facts for typed dynamic collection membership across Go, Java,
  Python, Rust, and TypeScript. Frontends now preserve coarse parameter semantic facts
  from explicit type annotations, and exact semantic mode uses them to converge
  collection membership APIs while keeping typed string receivers and wrong-element
  boundaries distinct.
- Strict Type-4 proof facts for proven Set membership. Exact semantic mode now
  converges typed TypeScript `Set<T>.has(value)`, inline `new Set([...]).has(value)`,
  and immutable local `Set` construction with the corresponding collection-membership
  predicates, while preserving wrong-element, wrong-collection, shadowed-constructor,
  untyped-receiver, and map-key-membership boundaries.
- Strict Type-4 proof facts for Java literal collection factories. Exact semantic mode
  now converges `List.of(...).contains(value)`, `Set.of(...).contains(value)`, and
  `Arrays.asList(...).contains(value)` with static literal collection membership, while
  preserving wrong-element, wrong-collection, local name shadowing, and same-file type
  shadowing boundaries.
- Strict Type-4 proof facts for literal Python/Ruby map lookup with fallback. The detector
  now converges dict `.get(key, default)` and hash `.fetch(key, default)` only when the
  receiver is a static literal map, preserving wrong-key, wrong-default, and wrong-map
  boundaries.
- Strict Type-4 proof facts for JavaScript/TypeScript `Map` construction default
  lookups. Exact semantic mode now converges inline `new Map([...]).get(key) ?? fallback`,
  immutable local `Map` construction, and proven `has/get` ternaries with literal
  Python/Ruby map defaults, while preserving wrong-key, wrong-default, wrong-map,
  untyped-receiver, and shadowed-`Map` boundaries.
- Strict Type-4 proof facts for JavaScript/TypeScript object-literal default
  lookups guarded by own-property checks. Exact semantic mode now converges
  `Object.hasOwn`, `Object.prototype.hasOwnProperty.call`, and negated own-property
  ternaries over static object literals with literal Python/Ruby map defaults,
  while preserving wrong-key, wrong-default, wrong-map, unguarded index default,
  prototype-aware `in`, direct `hasOwnProperty`, and shadowed-`Object` boundaries.
- Strict Type-4 proof facts for null/none/nil/option presence predicates. The detector
  now converges explicit null comparisons with Ruby `nil?` and Rust `is_none`/`is_some`
  method forms plus Rust `if let Some(_)`/`if let None` pattern predicates, while
  preserving non-null direction and wrong-value boundaries.
- Strict Type-4 proof facts for value-or-fallback defaulting across JavaScript/TypeScript
  nullish forms and Rust `Option` APIs. The detector now converges `??`, explicit
  nullish ternaries/guard returns, `unwrap_or`, capture-only `unwrap_or_else`, and
  identity `map_or`, while preserving truthy-or, wrong-fallback, and wrong-value
  boundaries.
- Strict Type-4 proof facts for scalar numeric idioms across C, Go, Java,
  JavaScript/TypeScript, Python, Ruby, and embedded script surfaces. The detector now converges
  explicit sign-normalizing conditionals with safe `abs`/`Math.abs`/`math.Abs` forms, and
  scalar two-way `min`/`max` conditionals with proven builtin and method forms including Ruby
  `value.abs`, Ruby two-element `[left, right].min/.max`, and Rust numeric
  `.abs()/.min()/.max()`, while preserving signed-identity, wrong-value, min/max
  direction, shadowed-`Math`, and Rust custom-method boundaries.
- Strict Type-4 proof facts for map key-membership predicates across Go, Java, Python,
  Ruby, Rust, and typed TypeScript `Map` receivers. The detector now converges
  `key in map`, map key APIs, Java `keySet().contains`, Rust `get(key).is_some`,
  TypeScript `Map.has`, and Go `_, ok := map[key]` while preserving wrong-key,
  wrong-map, and value-membership boundaries.
- Strict Type-4 proof facts for typed map lookup with fallback across Go, Java,
  Rust, and typed TypeScript `Map` receivers. The detector now converges Go
  lookup-ok fallback assignments, Java `containsKey/get` and `getOrDefault`,
  Rust `contains_key`/index and `get(key).unwrap_or(default)`, and TypeScript
  `Map.get(key) ?? fallback`, `has/get` ternaries, and temp-bound undefined guards
  while preserving wrong-key, wrong-default, wrong-map, and untyped-receiver
  boundaries.
- Strict semantic block extraction no longer treats expression ternaries as
  sub-function block units. This keeps exact semantic block candidates focused on
  real statement blocks and prevents proof-context-free expression fragments from
  bypassing function-level type facts.
- Type-4 focused generation filters (`--axis`, `--proposal-prefix`) and smoke gates
  (`GATE=focused|core|full`) so detector co-evolution loops can run on one frontier
  before periodic compact/full validation.
- Type-4 frontier preflight (`bench/type4/preflight_axis.py`) to reject benchmark-only
  loops when the baseline already covers all strict positives or when a candidate does
  not improve recall or remove baseline false merges without candidate false merges.

### Changed
- Type-4 frontier prioritization now separates true uncovered broad-probe gaps from
  filtered probe overreach, so pattern loops do not promote non-strict examples just
  to improve apparent coverage.
- Type-4 frontier prioritization can now reuse cached corpus analysis and reports top
  matching repos per candidate for targeted real-repo audits.
- Type-4 manifest evaluation and frontier summaries now index query locations by file,
  making full-manifest validation practical after corpus growth.

## [0.3.0] - 2026-06-04

### Added
- **Exact Type-4 (semantic-clone) convergence pass** — more behaviorally-equivalent
  code now converges to one value-fingerprint, with each new algebraic law
  machine-checked in Lean and the soundness contract held (full-corpus `nose verify`
  stays **0 false merges**, canon-preserved):
  - **Distribution / factoring** `a*c + b*c ≡ (a+b)*c` (numeric, Lean `distrib_sound`)
    and full associative-commutative flatten+sort in the value graph itself.
  - **Filter fusion** `filter q (filter p) ≡ filter (p∧q)` via an element-carrying
    filter representation (Lean `filter_fusion`) — unifies nested filters, a
    `.filter().filter()` chain, and the filtered builder loop.
  - **Reduce-lambda selection** (`reduce(λ. a if a>b else b) ≡ max`), **count-of-filter**
    (`len([… if p]) ≡ Σ(p?1:0)`, Lean `filter_length_eq_count`), and Rust method-form
    iterator reductions (`.sum()/.min()/.max()/.count()`).
  - **Dict-builder loop ≡ dict comprehension** (`d={}; for x: d[k]=v` ≡ `{k: v for x}`)
    via a `DictEntry`-distinct representation that cannot collide with a list of tuples.
  - **Stronger IL type inference** — a fixpoint over subexpression result types — gating
    the numeric rewrites soundly.

### Formal
- New machine-checked Lean proofs: `NoseAlgebra.distrib_sound`,
  `NoseFunctor.{filter_fusion, filter_length_eq_count}`, and the
  `normalize.value_graph.compare` obligation (comparison-direction and
  negated-comparison canons). A CI `formal` job checks the proof-obligation registry
  and all `formal/**/*.lean` files on every push.

## [0.2.0] - 2026-06-04

### Changed
- **The legacy analysis `--mode` flag is now channel-based**: `syntax` (Type-1/2 copy-paste),
  `semantic` (exact value-fingerprint Type-4), and `near` (Type-3 fuzzy
  near-duplicates). Omitting `--mode` runs `syntax,semantic`; specifying `--mode`
  runs exactly the comma-separated/repeated channels provided.
- Removed the old `cpd`, `refactor`, `behavior`, and `behavior-strict` modes
  and removed `--no-contiguous`. `--threshold` is now valid only when `near` is
  enabled.
- The `near` channel now uses shape-based candidate generation, so Type-3 edits
  that change value fingerprints still reach fuzzy scoring instead of being
  filtered out before scoring.
- Documentation and CLI help now spell out that omitting `--mode` means
  `syntax,semantic`, while specifying `--mode` replaces that default exactly.

## [0.1.1] - 2026-06-04

### Fixed
- **The legacy report surface's `--top 0` flag now shows all families**, as `docs/usage.md` and
  `docs/benchmark.md` document. The code used `.take(top)` with no special case,
  so `--top 0` silently returned an empty report; `0` is now treated as unlimited,
  the flag help says so, and a regression test covers it.

### Docs
- Documented Homebrew / prebuilt-binary install and the cargo-dist release process
  (`README.md`, `CONTRIBUTING.md`).
- Added `AGENTS.md` (with `CLAUDE.md` as a symlink) per the Corca convention; the
  release process now includes the CHANGELOG step that this release recovers.

### Tooling & quality gates
- **`awiki` docs-wiki connectivity gate** — `awiki lint --root docs` keeps `docs/`
  a single connected graph (no orphan pages). Wired into `scripts/check-docs.sh`,
  `scripts/check.sh`, the `.githooks/pre-commit` hook, and the CI `docs` job, using
  the same skipped-with-notice pattern as the other optional-tool gates.

## [0.1.0] - 2026-06-04

### Added
- **Explicit legacy analysis modes** — four choices: `cpd` (copy-paste channel only,
  jscpd-style CI gate), `refactor` (the default broad refactoring-candidate workflow),
  `behavior` (strict behavioral scorer with the calibrated 0.86 threshold), and
  `behavior-strict` (exact value-fingerprint Type-4 matches plus the copy-paste floor,
  with no fuzzy similarity threshold).
- **Independent soundness oracle** (`nose verify`) — the value-graph contract is
  *fingerprint-equal ⟹ behavior-equal*; a tree-walking interpreter runs every unit on an
  input battery and flags any fingerprint-equal pair whose behavior differs. It interprets
  the **pre-canonicalization core IL** (not the IL it fingerprints), so a behavior-changing
  canon cannot mask itself, plus a **canon-preservation** check (core-IL behavior must
  equal full-IL behavior — catches a bad canon with no colliding twin). Both report zero
  violations. See Experiments §AJ/§AX.
- **Machine-checked canons** (`formal/`, Lean 4) — the core algebraic/control/functor/
  min-max/boolean-reduction canonicalizations are proven behavior-preserving (no `sorry`):
  AC-operand canon, `sub`→`add+neg`, neg-distribution, guard-clause, dead-code-after-return,
  ternary-return decomposition, map fusion/identity, min/max monoid, and the `any`/`all`
  OR/AND monoids.
- **Purpose-fit type inference** (`types.rs`) — infers `Num | Bool | Str | List | Unknown`
  per parameter from strictly-typed uses, gating the type-dependent canons (commutativity,
  identity elimination, double-negation, idempotence).
- **Cross-language `any`/`all`** — Python `any(p(x) for x in xs)`, JS `xs.some(p)`, and
  Rust `xs.iter().any(p)` (and `all`/`every`/`.all`) converge to one canonical boolean
  short-circuit reduction. Free-monoid string model, map/filter fusion, and a
  ternary-return decomposition (`return a if c else b` ↔ `if c {return a} else {return b}`)
  also landed on the value graph.
- **Ranked architecture/design-level refactoring candidates.**
  Human / JSON / Markdown / SARIF output; `--diff` shows source diffs between
  representatives, `--proposal` shows extraction skeletons with the differing parts
  marked as parameters.
- **Report sorting** — `extractability` (default), `value`, or `sites`.
  The default ranks by how cleanly a family folds into one helper — *invariant*
  (shared) lines × copies × spread, weighted by **tightness** (shared/total: 22 shared
  of 384 lines is 6% invariant — barely a dedup) and penalized by parameter count —
  instead of raw duplicated volume, which over-rewards a big block whose copies share
  little. The all-type-definition / all-generated **discount and `.d.ts` exclusion**
  now apply to extractability too (they previously only touched `value`). Same-language
  families with **no** shared invariant lines (a language idiom like Go
  `if err != nil { return err }`, or two unrelated type literals of the same shape) have
  nothing to extract and sink to the bottom — they no longer top the list at a
  misleading `sim 1.00`. Field evaluation across six real projects drove these fixes.
- **Honest shared-line reporting** — the report's similarity cell now shows `N/M
  shared · Pp` (invariant lines of total, with P parameter spots) for same-language
  families, computed by the same anti-unification as `--proposal`. Replaces a bare
  `sim 1.00` that read as "identical" even when two copies shared only a handful of
  literal lines (a dispatch skeleton over divergent bodies). Cross-language families,
  which share no *source* lines, still show structural `sim`.
- **`scanned N files` scope line** — the human/Markdown output now opens with the
  file count and per-language breakdown (e.g. `scanned 1113 files · typescript 900 · tsx
  213`). A repo whose `.gitignore`/`--exclude` pruned vendored or generated code now shows the
  far fewer files than sit on disk; the count makes that scope explicit instead of a
  silent gap. JSON/SARIF output is unaffected; the language breakdown is omitted under
  `--cache-dir` (which tracks only the count).
- **Refactoring-candidate mode** (`--candidates` on `detect`, default for the legacy report surface):
  gates off + lower threshold, ~99% review-worthy on a refactoring-worthiness rubric.
- **Rust, Java, C, and Ruby frontends** — 8 base languages (Python, JS, TS, Go,
  Rust, Java, C, Ruby). Cross-language convergence (a Rust/Java/C/Ruby accumulator
  loop normalizes to the same IL as the Python one).
- **JSX/TSX, and embedded `<script>` in Vue / Svelte / HTML.** The embedded frontend
  extracts each `<script>` block and blanks the surrounding markup to whitespace
  (newlines kept), so the script parses as JS/TS in place with exact line numbers;
  `lang="ts"` selects TypeScript. The same logic in a `.ts`, `.vue`, `.svelte`, and
  `.html` file forms one cross-container clone family.
- `--min-value V` to hide low-value families (noise floor on large repos).
- Architecture hotspot view ranking directories by the lines that
  sit in a clone family (e.g. surfaces `zod/.../locales`, translation/locale dirs).
- Per-family **refactoring hint** (e.g. "consolidate `name` — N copies", "extract a shared
  base class / mixin", cross-language flag) and the languages a cross-language family spans.
- `--version`; richer CLI help; LICENSE.

### Changed
- **Contiguous copy-paste channel is same-language by construction** — its k-gram
  table is keyed by `(hash, language)`, so a literal-copy-paste family can no longer
  span languages (you don't copy-paste TS into a `.mjs`; cross-language equivalence is
  Type-4, recovered by the value-graph channel). Removes a class of false cross-language
  merges (unrelated functions grouped by a shared normalized-IL token run) that the new
  ranking couldn't catch — cross-language families bypass the shared-line check. Also
  stops a collision in one language from masking a real same-language match in another.
- **Overlapping families merge** — a family whose sites are a window-shifted overlap
  (≥60%) of a larger family's sites is now subsumed, not reported twice. Previously
  only strict containment collapsed; the contiguous channel finding the same run at a
  few different start lines surfaced as several near-identical families.
- **`.gitignore` is respected even outside a git checkout** (`require_git(false)` on
  the walker), so an extracted tarball / vendored sub-tree honors its own `.gitignore`
  instead of leaking generated and vendored files into the report.
- **Detector modes split**: strict behavioral-clone mode (precision gates on, the
  default for `detect`) vs candidate mode. Behavioral precision raised ~6%→~78%
  (unbiased, judge-validated) via string-literal value retention, RANSAC re-weighting,
  data-table & return-signature gates, class-attribute capture in the value graph.
- Default behavioral threshold 0.86 (balanced operating point from the precision curve).
- **Refactoring value is fanout-aware**: the copy count is dampened beyond a small
  knee (square-root tail), so a fragment repeated across hundreds of sites
  (generated boilerplate, test scaffolding) no longer dominates the ranking over
  genuine few-site refactors. Fixed garbage-at-top on large corpora (a 421-site
  Javadoc family and a 541-site spec-scaffolding family ranked #1–2). The reported
  `dup_lines` estimate is unchanged (honest `mean_lines × (members−1)`); only the
  ranking score is dampened.
- **Contiguous copy-paste channel is value-sensitive**: it now keys on literal
  *values* (string hash / int / bool), not the abstract literal class, so two
  *different* data tables (distinct HTML-entity / locale maps) no longer collapse
  into one giant cross-file/cross-language family. Aligns the channel with how a
  raw-token detector behaves; token-detector-superset coverage held at 90.9%.

### Fixed
- **`--cache-dir` no longer drops copy-paste clones.** The on-disk cache stored only
  each file's value-graph units, so a cached run executed *only* the value-graph
  channel and silently omitted every contiguous (Type-1/2 copy-paste) family —
  e.g. radash reported 148 families uncached but 92 with `--cache-dir`, despite the
  cache being documented as a transparent speed-up. The cache now also stores each
  file's contiguous token stream (content-derived, so cacheable by source hash like
  the units), and the copy-paste channel runs from it. Cached output is byte-identical
  to a normal query again (verified across the corpus). Cache schema bumped, so existing
  caches repopulate.
- **Byte-identical output restored across thread counts.** Three latent
  nondeterminism sources let `query`/`verify` output vary with `RAYON_NUM_THREADS`
  (and the per-process hash seed) on some repos, violating the determinism
  guarantee: (1) the honest shared-line ranking summed `idf` weights over lines in
  `HashMap` order, so float-add non-associativity perturbed `shared_weight` (and,
  via sort ties, family order); (2) the RANSAC aligner picked its consensus offset
  with `max_by_key(votes)`, and a vote-count tie resolved by the reused thread-local
  map's capacity-dependent iteration order — fixed by breaking ties on the offset
  value; (3) `nose verify`'s under-merged-clones diagnostic iterated `HashMap`s into
  its output. A determinism sweep over the 105-repo corpus now reports **0**
  nondeterministic repos for `query` and `detect` (was 4 for `query`). A stronger
  cross-thread-count regression test (8 families × 5 near-duplicate copies) guards
  the class.
- **`--proposal` no longer overstates family-wide overlap.** The skeleton is a
  pairwise anti-unification of the two largest copies; for families with more copies
  it now says so (`… of the 2 largest of N copies; the rest may share fewer`), so it
  no longer silently contradicts the family summary's majority-shared count.
- Refactoring families collapse overlapping/nested sites (a function and its inner
  block, or near-identical off-by-one spans) into one site — accurate site counts
  and dup-line estimates.
- **Value-graph soundness — the "treat a non-commutative op as commutative" bug class**
  (Experiments §AX). The independent oracle (above) exposed a class of latent false merges
  the old same-IL oracle had masked — 11 fingerprint collisions, plus 20 behavior-changing
  units the new canon-preservation check caught — all fixed at the root: short-circuit
  value-`and`/`or` are
  associative but NOT commutative (`1 or 2`≠`2 or 1`) — no longer sorted, and now correctly
  lazy in the interpreter; `!!x` is `bool(x)` not `x` (cancelled only on Bool);
  `not(Err)` propagates the error instead of yielding `true`; `x+0`/`x*1` identity
  elimination is dropped (unsound for non-Num, and untypeable — the optimistic inference
  would self-justify it); and string `+` (concatenation) operands are never reordered. A new
  negated-comparison canon (`!(a<=b)`→`a>b`) converges what double-negation pushes.
- **Value-graph soundness — eight false merges fixed** (behaviorally-different code
  that shared a fingerprint; the behavioral fingerprint is sound by intent, see
  Experiments §AS/§AT and the Normalization soundness note): loop iteration-extent was
  dropped (`range(len)` ≡ `range(1,len)`, `i+=1` ≡ `i+=2`, early `break` ≡ full loop);
  slice/range bounds collapsed (`a[1:]` ≡ `a[:1]` in Python/Go/Rust, `1..2` ≡ `1..=2`);
  alpha-renaming collapsed distinct globals/callees (`foo(x)` ≡ `bar(x)`, `max` ≡ `min`);
  boolean literal *values* were discarded (`True` ≡ `False`); and `in`/`is` → `Op::Eq`
  merged membership with equality and dropped negation (`x is not None` ≡ `x is None`).
  Fixes added `Op::In` (non-commutative, list-membership interpretable) and
  `Payload::LitBool`, and made the slice/`range`/`++` lowerings position- and
  value-preserving. Each has a `tests/equivalence.rs` reproducer.
- **Convergence bugs surfaced by cross-language tests** (each broke matching):
  - Rust `*x` deref was mislowered as `UnOp(Neg)`; now peels to its operand (`*x > 0`
    matches a plain `x > 0`).
  - Python f-strings (`f"hi {name}"`) and Ruby interpolation (`"hi #{name}"`) dropped
    the interpolated expression, lowering to an opaque literal; both now lower to a
    string-concat chain that converges with a JS template literal.
  - `cfg_norm` branch orientation inverted comparisons to non-canonical operators
    (`Lt`→`Ge`), so `if a<b {X} else {Y}` never converged with `if a>=b {Y} else {X}`;
    it now stays in the canonical `Lt`/`Le`/`Eq`/`Ne` set (operands swapped as needed).
  - Python `lambda x: e` lowered a bare-expression body while JS arrows wrap theirs
    in `Block(Return(e))`; the lambda now uses the same canonical shape, so
    `lambda x: e` ≡ `x => e`.
- A convergence test matrix (one algorithm × N languages → one IL hash) now guards
  these and the documented equivalences (loop forms, ternary/switch, comprehension/
  `.map`, conjoined/continue guards, De Morgan, optional chaining, try/except).

### Performance
- RANSAC alignment reuses per-thread scratch (scoring −37%).
- Threshold early-exit skips alignment for un-acceptable pairs (scoring 4–6× faster).
- Thread-local parser pool: one `tree_sitter::Parser` per grammar per worker instead
  of one per file (lowering ~1.8× faster — the dominant stage on large corpora).
- Every pipeline stage is parallel: parallel file discovery (`ignore`'s walker),
  sort-based parallel LSH candidate-gen (22→6 ms), fused normalize+extract (~halves
  peak IL memory). parse+lower scales 11.6× on 18 cores. **~14k → ~19.5k files/sec**
  on the 3620-file corpus; deterministic across runs, threads, *and* machines.
- `nose query --cache-dir <dir>` — opt-in on-disk cache of per-file units keyed
  by content hash; ~1.6× faster re-runs on unchanged files (output byte-identical).

### Tooling & quality gates
- Centralized `[workspace.lints]` (rust + clippy) inherited by every crate;
  `unsafe_code = "forbid"`. `unreachable_pub` narrowed 73 over-exposed `pub` items
  to `pub(crate)`.
- `cargo-machete` (unused-dependency gate) — removed 3 unused deps.
- `cargo-deny` (`deny.toml`): security advisories, license allow-list, no
  duplicate/wildcard deps, crates.io-only sources.
- Broken-intra-doc-link gate (`RUSTDOCFLAGS=-D warnings cargo doc`); fixed the links
  it caught.
- **Copy-paste gate** (`scripts/check-duplication.sh`) — nose run on its own source,
  ratcheted to a committed budget; the clone detector polices its own duplication.
- `rust-toolchain.toml` pins the dev/CI toolchain (1.96.0); **MSRV 1.85** declared
  (`rust-version`) and checked by a dedicated CI job (floor set by the dependency
  tree's `edition2024` requirement).
- One-command local runner `scripts/check.sh`; all gates wired into CI; documented
  in `CONTRIBUTING.md`.
- Automated dependency updates via Dependabot (`.github/dependabot.yml`).
- **IR verifier** (`Il::validate`) run under `debug_assert!` after normalization —
  the LLVM-`verify`/MIR-validator analogue. Normalization proven idempotent
  (fixpoint) by test.

### Internal
- Self-hosted benchmark corpus under `bench/repos` (pinned commits; see
  `bench/setup_repos.sh`) — no dependency on sibling projects.
- Dogfooded on its own code (`docs/dogfooding.md`); acted on real findings — extracted
  shared `lower::{binary, while_loop, collect_into, function_unit, switch_to_if_chain,
  lower_file}` and `normalize::collect_scope` across the frontends/passes.
