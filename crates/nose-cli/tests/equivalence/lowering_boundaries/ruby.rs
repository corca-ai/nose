use super::*;

#[test]
fn ruby_negated_conditions_are_negated() {
    assert_lowering_cases(
        Lang::Ruby,
        &[
            LoweringCase {
                construct: "unless",
                source: "def f(a, b)\n  unless a > b\n    return a * 2\n  end\n  a + b * 3\nend",
                same: &[
                    "def g(c, d)\n  return c * 2 unless c > d\n  c + d * 3\nend",
                    "def g(c, d)\n  if !(c > d)\n    return c * 2\n  end\n  c + d * 3\nend",
                ],
                different: &["def f(a, b)\n  if a > b\n    return a * 2\n  end\n  a + b * 3\nend"],
            },
            LoweringCase {
                construct: "unless with else",
                source: "def f(a, b)\n  unless a > b\n    a * 2\n  else\n    b * 3\n  end\nend",
                same: &["def g(c, d)\n  if c > d\n    d * 3\n  else\n    c * 2\n  end\nend"],
                different: &["def f(a, b)\n  if a > b\n    a * 2\n  else\n    b * 3\n  end\nend"],
            },
            LoweringCase {
                construct: "until",
                source: "def f(a, b)\n  until a > b\n    a = a * 2 + 1\n  end\n  a + b\nend",
                same: &[
                    "def g(c, d)\n  while !(c > d)\n    c = c * 2 + 1\n  end\n  c + d\nend",
                    "def g(c, d)\n  c = c * 2 + 1 until c > d\n  c + d\nend",
                ],
                different: &["def f(a, b)\n  while a > b\n    a = a * 2 + 1\n  end\n  a + b\nend"],
            },
        ],
    );
}

#[test]
fn ruby_arguments_and_values_keep_their_operators() {
    assert_lowering_cases(
        Lang::Ruby,
        &[
            LoweringCase {
                construct: "safe navigation",
                source: "def f(a)\n  a&.go(1)\nend\n",
                same: &["def g(b)\n  b&.go(1)\nend\n"],
                different: &["def f(a)\n  a.go(1)\nend\n"],
            },
            LoweringCase {
                construct: "splat, double splat and block arguments",
                source: "def f(g, a)\n  g.go(*a)\nend\n",
                same: &["def h(k, b)\n  k.go(*b)\nend\n"],
                different: &[
                    "def f(g, a)\n  g.go(a)\nend\n",
                    "def f(g, a)\n  g.go(**a)\nend\n",
                    "def f(g, a)\n  g.go(&a)\nend\n",
                ],
            },
            LoweringCase {
                construct: "splat in a case",
                source: "def f(a, xs)\n  case a\n  when *xs then 1\n  else 2\n  end\nend\n",
                same: &["def g(b, ys)\n  case b\n  when *ys then 1\n  else 2\n  end\nend\n"],
                different: &["def f(a, xs)\n  case a\n  when xs then 1\n  else 2\n  end\nend\n"],
            },
            LoweringCase {
                construct: "break value",
                source: "def f(xs)\n  xs.go(1) { |x| break x * 2 }\nend\n",
                same: &["def g(ys)\n  ys.go(1) { |y| break(y * 2) }\nend\n"],
                different: &[
                    "def f(xs)\n  xs.go(1) { |x| break x * 3 }\nend\n",
                    "def f(xs)\n  xs.go(1) { |x| break }\nend\n",
                    "def f(xs)\n  xs.go(1) { |x| next x * 2 }\nend\n",
                ],
            },
            LoweringCase {
                construct: "several statements in parentheses",
                source: "def f(a, b)\n  (a.go(1); b + 1)\nend\n",
                same: &["def g(c, d)\n  (c.go(1)\n  # then\n  d + 1)\nend\n"],
                different: &[
                    "def f(a, b)\n  a.go(1)\nend\n",
                    "def f(a, b)\n  (a.go(1); b + 2)\nend\n",
                ],
            },
            LoweringCase {
                construct: "defined?",
                source: "def f(b)\n  defined?(b)\nend\n",
                same: &["def g(c)\n  defined?(c)\nend\n"],
                different: &["def f(b)\n  -b\nend\n"],
            },
            LoweringCase {
                construct: "escape beside an interpolation",
                source: "def f(a)\n  \"x\\n#{a}\"\nend\n",
                same: &["def g(b)\n  \"x\\n#{b}\"\nend\n"],
                different: &[
                    "def f(a)\n  \"x\\t#{a}\"\nend\n",
                    "def f(a)\n  \"x#{a}\"\nend\n",
                ],
            },
        ],
    );
}

#[test]
fn ruby_places_and_handlers_are_kept() {
    assert_lowering_cases(
        Lang::Ruby,
        &[
            LoweringCase {
                construct: "instance variable",
                source: "def f(a)\n  @x = a + 1\n  @x * 2\nend\n",
                same: &["def g(b)\n  @x = b + 1\n  @x * 2\nend\n"],
                different: &[
                    "def f(a)\n  x = a + 1\n  x * 2\nend\n",
                    "def f(a)\n  @y = a + 1\n  @y * 2\nend\n",
                    "def f(a)\n  @@x = a + 1\n  @@x * 2\nend\n",
                    "def f(a)\n  $x = a + 1\n  $x * 2\nend\n",
                ],
            },
            LoweringCase {
                construct: "begin … end while runs its body first",
                source: "def f(n)\n  i = 0\n  begin\n    i += 2\n  end while i < n\n  i\nend\n",
                same: &["def g(m)\n  j = 0\n  begin\n    j += 2\n  end until !(j < m)\n  j\nend\n"],
                different: &["def f(n)\n  i = 0\n  while i < n\n    i += 2\n  end\n  i\nend\n"],
            },
            LoweringCase {
                construct: "break in a post-test loop",
                source: "def f(n, a)\n  begin\n    a.go(1)\n    break if n > 1\n  end while a.more(2)\n  a.done(3)\nend\n",
                same: &["def g(m, b)\n  begin\n    b.go(1)\n    break if m > 1\n  end while b.more(2)\n  b.done(3)\nend\n"],
                different: &["def f(n, a)\n  while a.more(2)\n    a.go(1)\n    break if n > 1\n  end\n  a.done(3)\nend\n"],
            },
            LoweringCase {
                construct: "rescued type",
                source: "def f(a)\n  begin\n    a.run(1)\n  rescue KeyError => e\n    a.x(2)\n  end\nend\n",
                same: &["def g(b)\n  begin\n    b.run(1)\n  rescue KeyError => err\n    b.x(2)\n  end\nend\n"],
                different: &[
                    "def f(a)\n  begin\n    a.run(1)\n  rescue IOError => e\n    a.x(2)\n  end\nend\n",
                    "def f(a)\n  begin\n    a.run(1)\n  rescue\n    a.x(2)\n  end\nend\n",
                ],
            },
            LoweringCase {
                construct: "ensure is not rescue",
                source: "def f(a)\n  begin\n    a.run(1)\n  rescue\n    a.close(2)\n  end\nend\n",
                same: &["def g(b)\n  begin\n    b.run(1)\n  rescue StandardError\n    b.close(2)\n  end\nend\n"],
                different: &["def f(a)\n  begin\n    a.run(1)\n  ensure\n    a.close(2)\n  end\nend\n"],
            },
        ],
    );
}
