use super::*;

#[test]
fn c_switch_arms_keep_their_order_and_exits() {
    assert_lowering_cases(
        Lang::C,
        &[
            LoweringCase {
                construct: "switch whose arms return",
                source: "int f(int a, int b, int *xs) { switch (a) { case 1: return b + 1; case 2: return b * 2; default: return b - 3; } }",
                same: &[
                    "int g(int c, int d, int *ys) { if (c == 1) { return d + 1; } else if (c == 2) { return d * 2; } else { return d - 3; } }",
                ],
                different: &[
                    "int f(int a, int b, int *xs) { switch (a) { case 1: return b + 1; case 3: return b * 2; default: return b - 3; } }",
                ],
            },
            LoweringCase {
                construct: "grouped labels",
                source: "int f(int a, int b, int *xs) { switch (a) { case 1: case 2: return b + 1; default: return b * 7; } }",
                same: &[
                    "int g(int c, int d, int *ys) { if (c == 1 || c == 2) { return d + 1; } return d * 7; }",
                ],
                different: &[
                    "int f(int a, int b, int *xs) { switch (a) { case 1: return b + 1; default: return b * 7; } }",
                ],
            },
            LoweringCase {
                construct: "statements after a directive in an arm",
                source: "int f(int a, int b, int *xs) {\n int r = 0;\n switch (a) {\n case 1:\n  r = b + 1;\n#ifdef X\n  r = r - b;\n#endif\n  r = r * 3;\n  break;\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
                same: &[
                    "int g(int c, int d, int *ys) {\n int s = 0;\n switch (c) {\n case 1:\n  s = d + 1;\n#ifdef X\n  s = s - d;\n#endif\n  s = s * 3;\n  break;\n case 2:\n  s = d * 7;\n  break;\n }\n return s * 5;\n}\n",
                ],
                different: &[
                    "int f(int a, int b, int *xs) {\n int r = 0;\n switch (a) {\n case 1:\n  r = b + 1;\n#ifdef X\n  r = r - b;\n#endif\n  r = r * 4;\n  break;\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
                    "int f(int a, int b, int *xs) {\n int r = 0;\n switch (a) {\n case 1:\n  r = b + 1;\n  break;\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
                ],
            },
            LoweringCase {
                construct: "arm that ends in break",
                source: "int f(int a, int b, int *xs) { int r = 0; switch (a) { case 1: r = b + 1; break; default: r = b * 7; } return r * 5; }",
                same: &[
                    "int g(int c, int d, int *ys) { int s = 0; if (c == 1) { s = d + 1; } else { s = d * 7; } return s * 5; }",
                ],
                different: &[
                    "int f(int a, int b, int *xs) { int r = 0; switch (a) { case 1: r = b + 1; default: r = b * 7; } return r * 5; }",
                ],
            },
        ],
    );
}

#[test]
fn c_loops_and_branches_keep_their_shape() {
    assert_lowering_cases(
        Lang::C,
        &[
            LoweringCase {
                construct: "do-while",
                source: "int f(int a, int b, int *xs) { do { a = a * 2 + b; } while (a < 100); return a; }",
                same: &[
                    "int g(int c, int d, int *ys) { do { c = c * 2 + d; } while (c < 100); return c; }",
                ],
                different: &[
                    "int f(int a, int b, int *xs) { while (a < 100) { a = a * 2 + b; } return a; }",
                ],
            },
            LoweringCase {
                construct: "do-while(0)",
                source: "int f(int a, int b, int *xs) { do { a = a * 2 + b; b = a - 3; } while (0); return a * b; }",
                same: &["int g(int c, int d, int *ys) { c = c * 2 + d; d = c - 3; return c * d; }"],
                different: &["int f(int a, int b, int *xs) { return a * b; }"],
            },
            LoweringCase {
                construct: "goto",
                source: "int f(int a, int b, int *xs) { if (a < 0) goto out; a = a * 2; out: return a + b; }",
                same: &[],
                different: &[
                    "int f(int a, int b, int *xs) { if (a < 0) goto end; a = a * 2; out: a = a + 1; end: return a + b; }",
                    "int f(int a, int b, int *xs) { a = a * 2; return a + b; }",
                ],
            },
            LoweringCase {
                construct: "preprocessor branches",
                source: "int f(int a, int b) {\n#ifdef X\n a = a * 2 + b;\n#else\n a = a * 3 + b;\n#endif\n return a - b;\n}",
                same: &[
                    "int g(int c, int d) {\n#ifdef X\n c = c * 2 + d;\n#else\n c = c * 3 + d;\n#endif\n return c - d;\n}",
                ],
                different: &[
                    "int f(int a, int b) {\n#ifdef Y\n a = a * 2 + b;\n#else\n a = a * 3 + b;\n#endif\n return a - b;\n}",
                    "int f(int a, int b) {\n a = a * 2 + b;\n a = a * 3 + b;\n return a - b;\n}",
                ],
            },
            LoweringCase {
                construct: "comment after else",
                source: "int f(int a, int b, int *xs) { if (a > b) { return a * 3; } else /* why */ return b + 2; }",
                same: &[
                    "int g(int c, int d, int *ys) { if (c > d) { return c * 3; } else return d + 2; }",
                ],
                different: &[
                    "int f(int a, int b, int *xs) { if (a > b) { return a * 3; } else /* why */ return b + 4; }",
                ],
            },
        ],
    );
}

#[test]
fn c_expressions_keep_their_types_and_operands() {
    assert_lowering_cases(
        Lang::C,
        &[
            LoweringCase {
                construct: "cast",
                source: "int f(int a, int b, int *xs) { return (unsigned char)(a * b) + 3; }",
                same: &["int g(int c, int d, int *ys) { return (unsigned  char)(c * d) + 3; }"],
                different: &[
                    "int f(int a, int b, int *xs) { return (char)(a * b) + 3; }",
                    "int f(int a, int b, int *xs) { return a * b + 3; }",
                ],
            },
            LoweringCase {
                construct: "cast qualifiers",
                source: "int f(int a, int b, int *xs) { return *(const char *)xs + a * 3; }",
                same: &["int g(int c, int d, int *ys) { return *(char *)ys + c * 3; }"],
                different: &["int f(int a, int b, int *xs) { return *(const short *)xs + a * 3; }"],
            },
            LoweringCase {
                construct: "cast to void",
                source: "int f(int a, int b, int *xs) { (void)b; return a * 3 + 1; }",
                same: &[],
                different: &["int f(int a, int b, int *xs) { return a * 4 + 1; }"],
            },
            LoweringCase {
                construct: "value of a postfix update",
                source: "int f(int a, int b, int *xs) { return xs[a++] * 3 + b; }",
                same: &["int g(int c, int d, int *ys) { return ys[c++] * 3 + d; }"],
                different: &["int f(int a, int b, int *xs) { return xs[++a] * 3 + b; }"],
            },
            LoweringCase {
                construct: "octal literal",
                source: "int f(int a, int b, int *xs) { return a * 010 + b; }",
                same: &["int g(int c, int d, int *ys) { return c * 8 + d; }"],
                different: &["int f(int a, int b, int *xs) { return a * 10 + b; }"],
            },
        ],
    );
}

#[test]
fn c_number_suffixes() {
    assert_lowering_cases(
        Lang::C,
        &[
            LoweringCase {
                construct: "operand with a suffix",
                source: "long f(int a, int b) { return (1UL << a) - b; }",
                same: &["long g(int c, int d) { return (1lu << c) - d; }"],
                different: &[
                    "long f(int a, int b) { return (1 << a) - b; }",
                    "long f(int a, int b) { return (1L << a) - b; }",
                ],
            },
            LoweringCase {
                construct: "order of unsigned numbers",
                source: "int f(int a, int b) { return a < 10u && b; }",
                same: &["int g(int c, int d) { return c < 10U && d; }"],
                different: &["int f(int a, int b) { return a < 10 && b; }"],
            },
            LoweringCase {
                construct: "value converted anyway",
                source: "int f(int *a, long b) { b += 2u; if (b == 1u || b < 9L) { return a[0u]; } return 7L; }",
                same: &["int f(int *a, long b) { b += 2; if (b == 1 || b < 9) { return a[0]; } return 7; }"],
                different: &["int f(int *a, long b) { b += 2; if (b == 1 || b < 9) { return a[1]; } return 7; }"],
            },
            LoweringCase {
                construct: "unsigned division and negative unsigned",
                source: "long f(int a, long b) { a /= 2u; b = -1u; return a * b; }",
                same: &["long g(int c, long d) { c /= 2u; d = -1u; return c * d; }"],
                different: &[
                    "long f(int a, long b) { a /= 2; b = -1u; return a * b; }",
                    "long f(int a, long b) { a /= 2u; b = -1; return a * b; }",
                ],
            },
            LoweringCase {
                construct: "`float` operand",
                source: "float f(float a, float b) { float c = 0.0f; return a * 0.1f + b + c; }",
                same: &["float f(float a, float b) { float c = 0.0; return a * 0.1f + b + c; }"],
                different: &["float f(float a, float b) { float c = 0.0f; return a * 0.1 + b + c; }"],
            },
        ],
    );
}

#[test]
fn c_initializers_keep_their_places() {
    assert_lowering_cases(
        Lang::C,
        &[
            LoweringCase {
                construct: "field",
                source: "void f(int a, int b, struct r *r) { r->c = (struct c){ .a = a + 1, .b = b }; }",
                same: &["void g(int x, int y, struct r *q) { q->c = (struct c){ .a = x + 1, .b = y }; }"],
                different: &[
                    "void f(int a, int b, struct r *r) { r->c = (struct c){ .b = a + 1, .a = b }; }",
                    "void f(int a, int b, struct r *r) { r->c = (struct c){ a + 1, b }; }",
                ],
            },
            LoweringCase {
                construct: "index",
                source: "int f(int a) { int t[4] = { [1] = 5, [RED] = 7 }; return t[a]; }",
                same: &["int g(int b) { int u[4] = { [ 1 ] = 5, [RED] = 7 }; return u[b]; }"],
                different: &["int f(int a) { int t[4] = { [1] = 5, [BLUE] = 7 }; return t[a]; }"],
            },
        ],
    );
}

#[test]
fn c_stores_that_outlive_the_call_are_kept() {
    assert_lowering_cases(
        Lang::C,
        &[
            LoweringCase {
                construct: "store to a global variable",
                source: "int f(int a, int b) { if (a > b) { errno = 22; return -1; } return a * b; }",
                same: &["int g(int c, int d) { if (c > d) { errno = 22; return -1; } return c * d; }"],
                different: &[
                    "int f(int a, int b) { if (a > b) { errno = 12; return -1; } return a * b; }",
                    "int f(int a, int b) { if (a > b) { return -1; } return a * b; }",
                    "int f(int a, int b) { if (a > b) { status = 22; return -1; } return a * b; }",
                    "int f(int a, int b) { if (a > b) { int errno = 22; return -1; } return a * b; }",
                ],
            },
            LoweringCase {
                construct: "`static` local",
                source: "int f(int a) { static int n = 0; n += a; return n; }",
                same: &["int g(int b) { static int n = 0; n += b; return n; }"],
                different: &[
                    "int f(int a) { int n = 0; n += a; return n; }",
                    "int f(int a) { static int n = 5; n += a; return n; }",
                    "int f(int a) { n += a; return n; }",
                    "int f(int a) { n = 0; n += a; return n; }",
                ],
            },
            LoweringCase {
                construct: "`static` buffer",
                source: "char *f(int a) { static char s[8]; fill(s, a); return s; }",
                same: &["char *g(int b) { static char t[8]; fill(t, b); return t; }"],
                different: &["char *f(int a) { char s[8]; fill(s, a); return s; }"],
            },
            LoweringCase {
                construct: "`static const` local",
                source: "int f(int a) { static const int n = 7; return a * n + n; }",
                same: &["int g(int b) { return b * 7 + 7; }"],
                different: &["int f(int a) { static const int n = 8; return a * n + n; }"],
            },
            LoweringCase {
                construct: "`static` pointer to `const`",
                source: "char *f(int a) { static const char *s = 0; if (!s) { s = go(a); } return s; }",
                same: &["char *g(int b) { static const char *s = 0; if (!s) { s = go(b); } return s; }"],
                different: &["char *f(int a) { s = 0; if (!s) { s = go(a); } return s; }"],
            },
            LoweringCase {
                construct: "`extern` in a function",
                source: "int f(int a) { extern int n; return a * n + 1; }",
                same: &["int g(int b) { return b * n + 1; }"],
                different: &["int f(int a) { extern int m; return a * m + 1; }"],
            },
            LoweringCase {
                construct: "call of a function with a prototype",
                source: "int go(int *, int); int f(int *a, int b) { return go(a, b); }",
                same: &["int go(int *, int); int g(int *c, int d) { return go(c, d); }"],
                different: &["int stop(int *, int); int f(int *a, int b) { return stop(a, b); }"],
            },
            LoweringCase {
                construct: "address of a function with a prototype",
                source: "int go(int); void f(struct s *a) { a->run = go; }",
                same: &["int go(int); void g(struct s *b) { b->run = go; }"],
                different: &["int stop(int); void f(struct s *a) { a->run = stop; }"],
            },
            LoweringCase {
                construct: "a block declares the same name",
                source: "int f(int a) { for (int i = 0; i < a; i++) { a -= i; } i = 4; return a; }",
                same: &["int g(int b) { for (int j = 0; j < b; j++) { b -= j; } i = 4; return b; }"],
                different: &[
                    "int f(int a) { for (int i = 0; i < a; i++) { a -= i; } return a; }",
                    "int f(int a) { for (int j = 0; j < a; j++) { a -= j; } j = 4; return a; }",
                ],
            },
            LoweringCase {
                construct: "locals are still renamed",
                source: "int f(int *a, int n) { int t = 0, *p; for (p = a; n; n--) { t = t + *p++ * 2; } return t; }",
                same: &["int g(int *b, int m) { int s = 0, *q; for (q = b; m; m--) { s = s + *q++ * 2; } return s; }"],
                different: &["int f(int *a, int n) { int t = 0, *p; for (p = a; n; n--) { t = t + *p++ * 3; } return t; }"],
            },
        ],
    );
}
