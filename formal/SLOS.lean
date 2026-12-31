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
  | hello | health | read | invalid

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

end SLOS
