namespace NoseRunFloors

/-- The tokens of a file: the lines each one covers and whether it computes something. -/
structure Stream where
  length : Nat
  first : Nat → Nat
  last : Nat → Nat
  computes : Nat → Bool

/-- What a scan from the end of the file keeps of the tokens it has seen. -/
structure Suffix where
  first : Nat
  last : Nat
  computes : Bool

def Stream.extend (stream : Stream) (seen : Suffix) (i : Nat) : Suffix where
  first := min seen.first (stream.first i)
  last := max seen.last (stream.last i)
  computes := seen.computes || stream.computes i

/-- The tokens at `positions`, folded; `most` is a line after every other. -/
def Stream.fold (stream : Stream) (most : Nat) (positions : List Nat) : Suffix :=
  positions.foldl stream.extend ⟨most, 0, false⟩

/-- The tokens from the start of the block of `position` to the end of the file. -/
def Stream.fromBlock (stream : Stream) (most block position : Nat) : Suffix :=
  let start := position / block * block
  stream.fold most (List.range' start (stream.length - start))

/-- The tokens of the run `lo .. hi`. -/
def Stream.run (stream : Stream) (most lo hi : Nat) : Suffix :=
  stream.fold most (List.range' lo (hi - lo))

def Suffix.lines (seen : Suffix) : Nat := seen.last - seen.first + 1

def Stream.couldMatch (stream : Stream) (most block position minTokens minLines : Nat) : Prop :=
  let bound := stream.fromBlock most block position
  minTokens ≤ stream.length - position ∧ bound.computes = true ∧ minLines ≤ bound.lines

/-- `wide` allows for everything that `narrow` has seen. -/
def Covers (wide narrow : Suffix) : Prop :=
  wide.first ≤ narrow.first ∧ narrow.last ≤ wide.last ∧
    (narrow.computes = true → wide.computes = true)

theorem extend_keeps (stream : Stream) {wide narrow : Suffix} (h : Covers wide narrow) (i : Nat) :
    Covers (stream.extend wide i) narrow := by
  obtain ⟨first, last, computes⟩ := h
  refine ⟨?_, ?_, ?_⟩
  · simp only [Stream.extend]; omega
  · simp only [Stream.extend]; omega
  · intro h; simp [Stream.extend, computes h]

theorem fold_keeps (stream : Stream) (positions : List Nat) {wide narrow : Suffix}
    (h : Covers wide narrow) : Covers (positions.foldl stream.extend wide) narrow := by
  induction positions generalizing wide with
  | nil => exact h
  | cons i rest ih => exact ih (extend_keeps stream h i)

theorem extend_both (stream : Stream) {wide narrow : Suffix} (h : Covers wide narrow) (i : Nat) :
    Covers (stream.extend wide i) (stream.extend narrow i) := by
  obtain ⟨first, last, computes⟩ := h
  refine ⟨?_, ?_, ?_⟩
  · simp only [Stream.extend]; omega
  · simp only [Stream.extend]; omega
  · simp only [Stream.extend, Bool.or_eq_true]
    exact fun h => h.imp_left computes

theorem fold_both (stream : Stream) (positions : List Nat) {wide narrow : Suffix}
    (h : Covers wide narrow) :
    Covers (positions.foldl stream.extend wide) (positions.foldl stream.extend narrow) := by
  induction positions generalizing wide narrow with
  | nil => exact h
  | cons i rest ih => exact ih (extend_both stream h i)

theorem covers_nothing (stream : Stream) (most : Nat) (positions : List Nat) :
    Covers (stream.fold most positions) ⟨most, 0, false⟩ :=
  fold_keeps stream positions ⟨Nat.le_refl _, Nat.le_refl _, id⟩

/-- A scan that goes over more tokens before and after a run covers the run. -/
theorem fold_covers_part (stream : Stream) (most : Nat) (before middle after : List Nat) :
    Covers (stream.fold most (before ++ middle ++ after)) (stream.fold most middle) := by
  unfold Stream.fold
  rw [List.foldl_append, List.foldl_append]
  exact fold_keeps stream after (fold_both stream middle (covers_nothing stream most before))

/-- Every run is a part of what the scan saw at the start of its block. -/
theorem block_covers_run (stream : Stream) (most block lo hi : Nat)
    (nonempty : lo < hi) (inside : hi ≤ stream.length) :
    Covers (stream.fromBlock most block lo) (stream.run most lo hi) := by
  have before : lo / block * block ≤ lo := Nat.div_mul_le_self lo block
  have parts : List.range' (lo / block * block) (stream.length - lo / block * block) =
      List.range' (lo / block * block) (lo - lo / block * block) ++ List.range' lo (hi - lo) ++
        List.range' hi (stream.length - hi) := by
    generalize lo / block * block = start at *
    obtain ⟨a, rfl⟩ := Nat.exists_eq_add_of_le before
    obtain ⟨b, rfl⟩ := Nat.exists_eq_add_of_le (Nat.le_of_lt nonempty)
    obtain ⟨c, hc⟩ := Nat.exists_eq_add_of_le inside
    have e1 : stream.length - start = a + b + c := by omega
    have e2 : start + a - start = a := by omega
    have e3 : start + a + b - (start + a) = b := by omega
    have e4 : stream.length - (start + a + b) = c := by omega
    rw [e1, e2, e3, e4, List.range'_append_1, Nat.add_assoc start a b, List.range'_append_1]
  unfold Stream.fromBlock Stream.run
  simp only [parts]
  exact fold_covers_part stream most _ _ _

/-- The bound drops no run that is long enough, covers enough lines and computes something. -/
theorem never_drops_a_run (stream : Stream) (most block lo hi minTokens minLines : Nat)
    (nonempty : lo < hi) (inside : hi ≤ stream.length)
    (tokens : minTokens ≤ hi - lo)
    (lines : minLines ≤ (stream.run most lo hi).lines)
    (computes : (stream.run most lo hi).computes = true) :
    stream.couldMatch most block lo minTokens minLines := by
  obtain ⟨first, last, keeps⟩ := block_covers_run stream most block lo hi nonempty inside
  refine ⟨by omega, keeps computes, ?_⟩
  unfold Suffix.lines at *
  omega

end NoseRunFloors
