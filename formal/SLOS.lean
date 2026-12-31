import Mathlib.Data.Nat.Basic

/- Abstract contracts. Not a machine-code refinement proof or a weak-memory model. -/
namespace SLOS

def advance (due now period : ℕ) := now + (period - (now - due) % period)

theorem strictly_next (d n p : ℕ) (hp : 0 < p) :
    n < advance d n p ∧ advance d n p ≤ n + p := by
  have := Nat.mod_lt (n-d) hp
  unfold advance
  omega

theorem phase (d n p : ℕ) (hp : 0 < p) (ready : d ≤ n) :
    advance d n p = d + p * ((n - d) / p + 1) := by
  have := Nat.mod_lt (n-d) hp
  have h := Nat.mod_add_div (n-d) p
  unfold advance
  rw [Nat.mul_add, Nat.mul_one]
  omega

theorem checked_deadline (d n p : ℕ) (hp : 0 < p) (fits : n+p < 2^64) :
    advance d n p < 2^64 := by
  have := strictly_next d n p hp
  omega

inductive Command where
  | hello | health | read | frame | status | kernel | invalid

-- READ consumes only the diagnostic slot. FRAME consumes a separate FIFO.
def consumes (live : Bool) (cmd : Command) : Bool :=
  match cmd with
  | .read => live
  | _ => false

theorem only_live_read (live : Bool) (cmd : Command) :
    consumes live cmd = true ↔ live = true ∧ cmd = .read := by
  cases cmd <;> cases live <;> simp [consumes]

def publish (slot : Option ℕ) (v : ℕ) :=
  match slot with
  | some old => (some old, false)
  | none => (some v, true)

theorem no_overwrite (old v : ℕ) :
    publish (some old) v = (some old, false) := rfl

theorem publish_empty (v : ℕ) :
    publish none v = (some v, true) := rfl

def fresh (prev seq stamp now ttl : ℕ) :=
  prev < seq ∧ stamp ≤ now ∧ now - stamp ≤ ttl

theorem freshness (prev seq stamp now ttl : ℕ) :
    fresh prev seq stamp now ttl ↔ prev < seq ∧ stamp ≤ now ∧ now ≤ stamp + ttl := by
  unfold fresh
  omega

theorem replay_denied (prev seq stamp now ttl : ℕ) (h : seq ≤ prev) :
    ¬ fresh prev seq stamp now ttl := by
  unfold fresh
  omega

#print axioms strictly_next
#print axioms phase
#print axioms checked_deadline
#print axioms only_live_read
#print axioms no_overwrite
#print axioms publish_empty
#print axioms freshness
#print axioms replay_denied

-- Feed authority expires at 100 ms, even when fresh counts arrive late.
def feed (active alive : Bool) (observed last now oldA oldB a b : ℕ) :=
  active = true ∧ alive = true ∧ observed ≤ now ∧ last + 20000 ≤ now ∧
  now < last + 100000 ∧ oldA ≠ a ∧ oldB ≠ b

theorem stale_denies_feed (active alive : Bool) (obs last now oldA oldB a b : ℕ)
    (h : last + 100000 ≤ now) : ¬ feed active alive obs last now oldA oldB a b := by
  intro f
  exact Nat.not_lt.mpr h f.2.2.2.2.1

theorem both_jobs_required (active alive : Bool) (obs last now oldA oldB a b : ℕ)
    (h : feed active alive obs last now oldA oldB a b) : oldA ≠ a ∧ oldB ≠ b :=
  h.2.2.2.2.2

theorem trip_latched (alive : Bool) (obs last now oldA oldB a b : ℕ) :
    ¬ feed false alive obs last now oldA oldB a b := by
  simp [feed]

theorem bounded_retry (remaining : ℕ) (ok : 0 < remaining) :
    remaining - 1 < remaining := by omega

-- Late interrupt case. In the early case due + p is strictly after now.
def irqAdvance (due now p : ℕ) :=
  advance due now p + if (now-due)%p > p/2 then p else 0

theorem irq_future (d n p : ℕ) (hp : 0 < p) :
    n < irqAdvance d n p ∧ irqAdvance d n p ≤ n + 2*p := by
  have := strictly_next d n p hp
  unfold irqAdvance
  split <;> omega

theorem irq_phase (d n p : ℕ) (hp : 0 < p) (ready : d ≤ n) :
    ∃ k, irqAdvance d n p = d + p * (k + 1) := by
  unfold irqAdvance
  rw [phase d n p hp ready]
  split
  · exact ⟨(n-d)/p+1, by rw [Nat.mul_add p ((n-d)/p+1) 1, Nat.mul_one, Nat.add_assoc]⟩
  · exact ⟨(n-d)/p, by omega⟩

theorem fifo_cursor (index : ℕ) : (index+1)%8 < 8 :=
  Nat.mod_lt _ (by decide)

theorem frame_length : (9 + 32 + 1) * 4 = 168 := by decide

#print axioms stale_denies_feed
#print axioms both_jobs_required
#print axioms trip_latched
#print axioms bounded_retry
#print axioms irq_future
#print axioms irq_phase
#print axioms fifo_cursor
#print axioms frame_length

-- The fixed-priority scan takes the maximum of the ready priorities.
def best : List ℕ → ℕ
  | [] => 0
  | p :: rest => max p (best rest)

theorem best_dominates (ready : List ℕ) (p : ℕ) (hp : p ∈ ready) :
    p ≤ best ready := by
  induction ready with
  | nil => simp at hp
  | cons q qs ih =>
    simp only [best]
    rcases List.mem_cons.mp hp with rfl | h
    · exact le_max_left _ _
    · exact le_trans (ih h) (le_max_right _ _)

theorem best_is_ready (ready : List ℕ) (h : 0 < best ready) : best ready ∈ ready := by
  induction ready with
  | nil => simp [best] at h
  | cons q qs ih =>
    simp only [best] at h ⊢
    by_cases le : best qs ≤ q
    · rw [max_eq_left le]
      exact List.mem_cons_self
    · rw [max_eq_right (by omega : q ≤ best qs)] at h ⊢
      exact List.mem_cons_of_mem _ (ih h)

theorem quarantine_window (t elapsed : ℕ) (h : elapsed < 32) :
    t + elapsed < t + 32 := by omega

theorem restart_once (budget : ℕ) (allow : budget > 0) (limit : budget ≤ 1) :
    budget - 1 = 0 := by omega

theorem disjoint_stacks (a b x : ℕ) (ordered : a + 16384 ≤ b)
    (inside : a ≤ x ∧ x < a + 16384) : x < b := by omega

theorem restore_bound (base size : ℕ) (fits : size ≤ 256) :
    base + 8192 - 256 + size ≤ base + 8192 := by omega

-- Permission model for the two aliases of the same world-0 SRAM.
def writable (offset split : ℕ) := split ≤ offset
def executable (offset split : ℕ) := offset < split
theorem no_writable_code (offset split : ℕ) :
    ¬ (writable offset split ∧ executable offset split) := by
  unfold writable executable
  omega

#print axioms best_dominates
#print axioms best_is_ready
#print axioms quarantine_window
#print axioms restart_once
#print axioms disjoint_stacks
#print axioms restore_bound
#print axioms no_writable_code

end SLOS
