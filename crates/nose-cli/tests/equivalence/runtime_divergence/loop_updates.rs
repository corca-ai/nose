//! Loop-carried updates that only the loop observes.

use super::*;

pub(super) const LOOP_UPDATES: &[Pair] = &[
    (
        "u_node",
        Lang::JavaScript,
        r#"function f(node, k) {
  while (node !== null) {
    if (node.key === k) return node.value;
    node = node.next;
  }
  return null;
}
function g(node, k) {
  while (node !== null) {
    if (node.key === k) return node.value;
    node = node.prev;
  }
  return null;
}"#,
    ),
    (
        "u_bsearch",
        Lang::Python,
        r#"def f(a, x):
    lo = 0
    hi = len(a)
    while lo < hi:
        mid = (lo + hi) // 2
        if a[mid] == x:
            return mid
        if a[mid] < x:
            lo = mid + 1
        else:
            hi = mid
    return -1
def g(a, x):
    lo = 0
    hi = len(a)
    while lo < hi:
        mid = (lo + hi) // 2
        if a[mid] == x:
            return mid
        if a[mid] < x:
            hi = mid
        else:
            lo = mid + 1
    return -1"#,
    ),
    (
        "u_bsearch_java",
        Lang::Java,
        r#"class T {
  static int f(int[] a, int x) {
    int lo = 0;
    int hi = a.length - 1;
    while (lo <= hi) {
      int mid = lo + (hi - lo) / 2;
      if (a[mid] == x) { return mid; }
      if (a[mid] < x) { lo = mid + 1; } else { hi = mid - 1; }
    }
    return -1;
  }
  static int g(int[] a, int x) {
    int lo = 0;
    int hi = a.length - 1;
    while (lo <= hi) {
      int mid = lo + (hi - lo) / 2;
      if (a[mid] == x) { return mid; }
      if (a[mid] < x) { lo = mid; } else { hi = mid; }
    }
    return -1;
  }
}"#,
    ),
    (
        "r_two_ptr",
        Lang::Python,
        r#"def merge(a, b):
    out = []
    i = 0
    j = 0
    while i < len(a) and j < len(b):
        if a[i] <= b[j]:
            out.append(a[i])
            i += 1
        else:
            out.append(b[j])
            j += 1
    return out
def merge_bad(a, b):
    out = []
    i = 0
    j = 0
    while i < len(a) and j < len(b):
        if a[i] <= b[j]:
            out.append(a[i])
            j += 1
        else:
            out.append(b[j])
            i += 1
    return out"#,
    ),
    (
        "u_twosum",
        Lang::JavaScript,
        r#"function f(a, t) {
  let i = 0;
  let j = a.length - 1;
  while (i < j) {
    const s = a[i] + a[j];
    if (s === t) return true;
    if (s < t) i++;
    else j--;
  }
  return false;
}
function g(a, t) {
  let i = 0;
  let j = a.length - 1;
  while (i < j) {
    const s = a[i] + a[j];
    if (s === t) return true;
    if (s < t) j--;
    else i++;
  }
  return false;
}"#,
    ),
    (
        "u_countdown",
        Lang::Python,
        r#"def f(n, emit):
    while n > 0:
        emit(n)
        n -= 1
def g(n, emit):
    while n > 0:
        emit(n)
        n -= 2"#,
    ),
    (
        "u_halve",
        Lang::Python,
        r#"def f(n, emit):
    while n > 0:
        emit(n)
        n = n // 10
def g(n, emit):
    while n > 0:
        emit(n)
        n = n // 2"#,
    ),
    (
        "u_digits",
        Lang::Python,
        r#"def f(n):
    c = 0
    while n > 0:
        c += 1
        n = n // 10
    return c
def g(n):
    c = 0
    while n > 0:
        c += 1
        n = n // 2
    return c"#,
    ),
];
