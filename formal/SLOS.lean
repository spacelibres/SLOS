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
  | hello | health | read | frame | status | kernel | bench | fault | objects | capture | timing | profile | invalid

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

-- World-0 low byte. Each area has a two-bit R/W field.
inductive Owner where
  | supervisor | capture | packet | audit | idle
  deriving DecidableEq
inductive Resource where
  | phyBootstrap | console | watchdog | dma | adc | stream | packetBank | auditBank
  deriving DecidableEq
def owner : Resource → Owner
  | .phyBootstrap | .console | .watchdog | .dma => .supervisor
  | .adc => .capture
  | .stream | .packetBank => .packet
  | .auditBank => .audit
def grant (o : Owner) (r : Resource) := o = owner r
theorem unique_owner (a b : Owner) (r : Resource)
    (ha : grant a r) (hb : grant b r) : a = b := ha.trans hb.symm

def mask : Owner → ℕ
  | .packet => 0xcd
  | .audit => 0xf1
  | _ => 0xc1
def field (o : Owner) (i : ℕ) := (mask o / (4^i)) % 4

theorem packet_bank_exact (o : Owner) :
    field o 1 = if o = owner .packetBank then 3 else 0 := by
  cases o <;> decide
theorem audit_bank_exact (o : Owner) :
    field o 2 = if o = owner .auditBank then 3 else 0 := by
  cases o <;> decide
theorem banks_exclusive (o : Owner) :
    field o 1 = 0 ∨ field o 2 = 0 := by cases o <;> decide
theorem shared_and_code (o : Owner) :
    field o 0 = 1 ∧ field o 3 = 3 := by cases o <;> decide
theorem private_stack_in_bank (base sp : ℕ)
    (low : base + 256 + 132 ≤ sp) (high : sp ≤ base + 256 + 16384) :
    base + 256 < sp ∧ sp - 1 < base + 0x4100 := by omega
theorem disjoint_banks (base x : ℕ)
    (inside : base ≤ x ∧ x < base + 0x4100) :
    ¬ (base + 0x4100 ≤ x ∧ x < base + 2 * 0x4100) := by omega

def latch (old next : ℕ) := if old = 0 then next else old
theorem first_fault (old next : ℕ) (h : old ≠ 0) : latch old next = old := by
  simp [latch, h]
theorem fatal_denies_feed (code : ℕ) (live : Bool) (obs last now x y a b : ℕ)
    (h : code ≠ 0) :
    ¬ feed true (live && decide (code = 0)) obs last now x y a b := by
  simp [feed,h]
theorem latency_budget (start finish : ℕ) (ordered : start ≤ finish)
    (budget : finish - start < 1000) : start ≤ finish ∧ finish < start + 1000 := by omega

#print axioms unique_owner
#print axioms packet_bank_exact
#print axioms audit_bank_exact
#print axioms banks_exclusive
#print axioms shared_and_code
#print axioms private_stack_in_bank
#print axioms disjoint_banks
#print axioms first_fault
#print axioms fatal_denies_feed
#print axioms latency_budget

-- 0.0.5. One nonrecursive mutex, unique, positive base priorities.
def inherited (base : ℕ) (waiters : List ℕ) := max base (best waiters)
theorem inheritance_prevents_inversion (low mid high : ℕ) (ws : List ℕ)
    (waiting : high ∈ ws) (higher : mid < high) : mid < inherited low ws := by
  exact lt_of_lt_of_le higher (le_trans (best_dominates ws high waiting) (le_max_right _ _))
theorem inheritance_restores (base : ℕ) : inherited base [] = base := by
  simp [inherited,best]
theorem handoff_is_highest (ws : List ℕ) (w : ℕ) (waiting : w ∈ ws)
    (pos : 0 < w) : best ws ∈ ws ∧ w ≤ best ws := by
  have bound := best_dominates ws w waiting
  exact ⟨best_is_ready ws (lt_of_lt_of_le pos bound),bound⟩

-- Permit accounting and the level-triggered queue event.
def readable (free capacity : ℕ) := free < capacity
theorem queue_push (used free cap : ℕ) (ok : used + free = cap)
    (room : 0 < free) : (used+1)+(free-1) = cap ∧ readable (free-1) cap := by
  unfold readable
  omega
theorem queue_pop (used free cap : ℕ) (ok : used + free = cap)
    (data : 0 < used) :
    (used-1)+(free+1) = cap ∧ (readable (free+1) cap ↔ 1 < used) := by
  unfold readable
  omega
theorem semaphore_give (permits limit : ℕ) (room : permits < limit) :
    permits+1 ≤ limit := by omega
theorem ring_index (i n : ℕ) (valid : i < n) : (i+1)%n < n :=
  Nat.mod_lt _ (by omega)
-- Model each event bit independently.
theorem event_conservation (pending posted selected : Bool) :
    let ready := pending || posted
    let taken := ready && selected
    let left := ready && !selected
    (taken || left) = ready ∧ (taken && left) = false := by
  cases pending <;> cases posted <;> cases selected <;> decide

-- First-fit search keeps a list of available indices. A successful removal
-- preserves uniqueness and no other outstanding slot is made available.
def reserve (free : List ℕ) (slot : ℕ) := free.filter (· != slot)
theorem pool_exclusive (free : List ℕ) (slot next : ℕ)
    (available : next ∈ reserve free slot) : next ∈ free ∧ next ≠ slot := by
  simpa [reserve] using available
theorem pool_reuse (free : List ℕ) (slot : ℕ) (unique : free.Nodup) :
    (slot :: reserve free slot).Nodup := by
  apply List.nodup_cons.mpr
  exact ⟨fun h => (pool_exclusive free slot slot h).2 rfl, unique.filter _⟩
theorem borrower_regions_disjoint (i j stride x : ℕ) (ordered : i < j)
    (inside : x < i * stride + stride) : x < j * stride := by
  have h := Nat.mul_le_mul_right stride (Nat.succ_le_of_lt ordered)
  rw [Nat.succ_mul] at h
  exact lt_of_lt_of_le inside h

-- DMA ranges use unbounded naturals after checked addition has succeeded.
def inWindow (lo hi addr len : ℕ) := lo ≤ addr ∧ 0 < len ∧ addr + len ≤ hi
theorem dma_bytes_in_window (lo hi addr len i : ℕ)
    (ok : inWindow lo hi addr len) (offset : i < len) :
    lo ≤ addr+i ∧ addr+i < hi := by
  unfold inWindow at ok
  omega
theorem dma_rejects_overflow (lo hi addr len : ℕ)
    (bound : hi < 2^32) (overflow : 2^32 ≤ addr+len) :
    ¬ inWindow lo hi addr len := by
  unfold inWindow
  omega

def publishable (done : Bool) (input tx rx : Fin 168 → ℕ) :=
  done = true ∧ tx = input ∧ rx = input
theorem dma_damage_denied (done : Bool) (input tx rx : Fin 168 → ℕ)
    (i : Fin 168) (bad : rx i ≠ input i) :
    ¬ publishable done input tx rx := by
  intro ok
  exact bad (congrFun ok.2.2 i)
theorem dma_failure_denied (input tx rx : Fin 168 → ℕ) :
    ¬ publishable false input tx rx := by simp [publishable]
theorem adc_budget (start finish : ℕ) (valid : start ≤ finish)
    (before : finish < start + 400) :
    start ≤ finish ∧ finish - start < 400 := by omega

#print axioms inheritance_prevents_inversion
#print axioms inheritance_restores
#print axioms handoff_is_highest
#print axioms queue_push
#print axioms queue_pop
#print axioms semaphore_give
#print axioms ring_index
#print axioms event_conservation
#print axioms pool_exclusive
#print axioms pool_reuse
#print axioms borrower_regions_disjoint
#print axioms dma_bytes_in_window
#print axioms dma_rejects_overflow
#print axioms dma_damage_denied
#print axioms dma_failure_denied
#print axioms adc_budget

-- 0.0.6. Priorities travel against the direction of a wait edge.
def propagate (p : ℕ) (owners : List ℕ) := owners.foldl max p
theorem donation_chain (p : ℕ) (owners : List ℕ) : p ≤ propagate p owners := by
  induction owners generalizing p with
  | nil => exact le_rfl
  | cons x xs ih => exact le_trans (le_max_left p x) (ih (max p x))

def addWait (caller : ℕ) (path : List ℕ) : Option (List ℕ) :=
  if caller ∈ path then none else some (caller :: path)
theorem wait_path_preserved (t : ℕ) (xs ys : List ℕ) (ok : xs.Nodup)
    (accepted : addWait t xs = some ys) : ys.Nodup := by
  unfold addWait at accepted
  split at accepted
  · contradiction
  · rename_i h
    cases accepted
    exact List.nodup_cons.mpr ⟨h,ok⟩
theorem reject_back_edge (t : ℕ) (xs : List ℕ) (cycle : t ∈ xs) :
    addWait t xs = none := by simp [addWait,cycle]

def timely (now : ℕ) (xs : List (ℕ × ℕ)) :=
  xs.filter (fun x => decide (now < x.2))
theorem no_expired_handoff (now deadline priority : ℕ) (xs : List (ℕ × ℕ))
    (expired : deadline ≤ now) : (priority,deadline) ∉ timely now xs := by
  simp [timely, Nat.not_lt.mpr expired]
theorem timeout_retracts (base p now d : ℕ) (expired : d ≤ now) :
    inherited base ((timely now [(p,d)]).map Prod.fst) = base := by
  simp [timely,Nat.not_lt.mpr expired,inheritance_restores]

def oneShot (now : ℕ) (slot : Option ℕ) :=
  slot.bind fun due => if due ≤ now then none else some due
theorem once_consumed (d t u : ℕ) (ready : d ≤ t) :
    oneShot u (oneShot t (some d)) = none := by simp [oneShot,ready]
theorem timer_skip_count (d n p : ℕ) (pos : 0 < p) (due : d ≤ n) :
    d + p * ((n-d)/p) ≤ n ∧ n < d + p * ((n-d)/p+1) := by
  have h := Nat.mod_add_div (n-d) p
  rw [← phase d n p pos due]
  exact ⟨by omega, (strictly_next d n p pos).1⟩

-- Each reserved hardware bit remains set until successful stop.
def afterStop (held success : Bool) := held && !success
theorem failed_stop_preserves : afterStop true false = true := rfl
theorem conflicting_start_denied (reserved wanted : List ℕ) (bit : ℕ)
    (r : bit ∈ reserved) (w : bit ∈ wanted) :
    ¬ (∀ b ∈ wanted, b ∉ reserved) := fun h => h bit w r
theorem generation_fresh (old last : ℕ) (past : old ≤ last) :
    old ≠ last+1 := by omega

theorem alternate_buffer (n : ℕ) : (n+1)%2 ≠ n%2 := by omega
theorem capture_balance (n : ℕ) :
    (n+1)/2 + n/2 = n ∧ (n+1)/2 - n/2 ≤ 1 := by omega
theorem descriptor_coverage : 2 * 80 = 40 * 4 ∧ 4 * 80 = 2 * (40 * 4) := by decide
theorem sampling_cadence :
    80000000 / 16 / 2 / 50 = 50000 ∧ 40 * 1000000 / 50000 = 800 := by decide
theorem observed_stack_bound (low sp top : ℕ) (valid : low < sp) (inside : sp ≤ top) :
    top - sp < top - low := by omega
theorem busy_permille (busy total : ℕ) (valid : busy ≤ total) (pos : 0 < total) :
    busy * 1000 / total ≤ 1000 := by
  apply Nat.le_of_lt_succ
  rw [Nat.div_lt_iff_lt_mul pos, Nat.mul_comm 1001]
  omega

#print axioms donation_chain
#print axioms wait_path_preserved
#print axioms reject_back_edge
#print axioms no_expired_handoff
#print axioms timeout_retracts
#print axioms once_consumed
#print axioms timer_skip_count
#print axioms failed_stop_preserves
#print axioms conflicting_start_denied
#print axioms generation_fresh
#print axioms alternate_buffer
#print axioms capture_balance
#print axioms descriptor_coverage
#print axioms sampling_cadence
#print axioms observed_stack_bound
#print axioms busy_permille

-- 0.0.7. External S3 instrument. FSB1 spans are rational, in 160 MHz ticks.
def from240 (t : ℕ) := (2*t+1)/3
theorem tick_rounding (t : ℕ) :
    3 * from240 t ≤ 2*t+1 ∧ 2*t ≤ 3*from240 t+1 := by
  unfold from240
  omega
theorem tick_fits (t : ℕ) (fits : t < 2^64) : from240 t < 2^64 := by
  unfold from240
  omega
theorem snapshot_spacing (a b : ℕ) (nonoverlap : a + 16380*15 ≤ b) :
    from240 a + 16380*10 ≤ from240 b := by
  unfold from240
  omega
theorem idle_accounting (a b c span : ℕ) (ab : a+span ≤ b) (bc : b+span ≤ c) :
    (b-a-span) + (c-b-span) + 3*span = c+span-a := by omega
theorem packed_bounds (count width : ℕ) (ok : count ≤ 128) (valid : width = 1 ∨ width = 2) :
    count * (13+52+16380*width+4) ≤ 4202112 := by
  rcases valid with h | h <;> subst width <;> omega
theorem complete_windows : 16380 / 1024 = 15 ∧ 16380 % 1024 = 1020 ∧
    16000000 / 1024 = 15625 := by decide
theorem iq_sign (i q : ℤ) (hi : -128 ≤ i ∧ i ≤ 127) (hq : -128 ≤ q ∧ q ≤ 127) :
    (-128 ≤ i ∧ i ≤ 127) ∧ (-127 ≤ -q ∧ -q ≤ 128) ∧ -(-q) = q := by omega

#print axioms tick_rounding
#print axioms tick_fits
#print axioms snapshot_spacing
#print axioms idle_accounting
#print axioms packed_bounds
#print axioms complete_windows
#print axioms iq_sign

-- 0.0.8. IQS1 frame accounting and explicit loss propagation.
def receivedEnd (pairs missing : ℕ) := pairs + missing
theorem grid_progress (pairs missing first count : ℕ)
    (order : receivedEnd pairs missing ≤ first) :
    receivedEnd (pairs + count) (first - pairs) = first + count := by
  unfold receivedEnd at *
  omega
theorem loss_monotone (pairs missing first : ℕ)
    (order : receivedEnd pairs missing ≤ first) : missing ≤ first - pairs := by
  unfold receivedEnd at *
  omega
theorem gap_persists (pairs missing first : ℕ)
    (gap : receivedEnd pairs missing < first) : missing < first - pairs := by
  unfold receivedEnd at *
  omega
theorem contiguous_no_jump (pairs missing first : ℕ)
    (order : receivedEnd pairs missing ≤ first) (clean : first - pairs = 0) :
    first = pairs ∧ missing = 0 := by
  unfold receivedEnd at *
  omega
theorem iqs_payload_bound (n width : ℕ) (w : width = 2 ∨ width = 4)
    (fits : n * width ≤ 1024) :
    n ≤ 512 ∧ 24 + n * width + 4 ≤ 1052 := by
  rcases w with h | h <;> subst width <;> omega
theorem iqs_counter_fits (n frames : ℕ) (capacity : frames < 2^32)
    (per_frame : n ≤ frames * 512) : 2*n < 2^64 := by omega
theorem decimated_tail (input pairs d : ℕ) (pos : 0 < d)
    (accepted : input / d = pairs) :
    pairs * d ≤ input ∧ input < pairs * d + d := by
  have h := Nat.mod_add_div input d
  have hm := Nat.mod_lt input pos
  rw [accepted, Nat.mul_comm d pairs] at h
  omega
theorem iqs_bandwidth :
    16000000/64 = 250000 ∧ 16000000/128 = 125000 ∧ 16000000/256 = 62500 ∧
    250000*2 = 125000*4 := by decide
theorem dropped_frames_example : 1126 * 256 = 288256 := by decide

#print axioms grid_progress
#print axioms loss_monotone
#print axioms gap_persists
#print axioms contiguous_no_jump
#print axioms iqs_payload_bound
#print axioms iqs_counter_fits
#print axioms decimated_tail
#print axioms iqs_bandwidth
#print axioms dropped_frames_example

-- Modem bootstrap policy. No RF authorization exists in this automaton.
theorem phy_owner (o : Owner) : grant o .phyBootstrap ↔ o = .supervisor := by rfl

inductive TrialResult where
  | untouched | rejected | measured | fatal
  deriving DecidableEq

def finishTrial (idle setup valid restored : Bool) : TrialResult :=
  if !idle then .untouched
  else if !restored then .fatal
  else if setup && valid then .measured
  else .rejected

theorem phy_fail_closed (i s v r : Bool) :
    finishTrial i s v r = .measured ↔ i ∧ s ∧ v ∧ r := by
  cases i <;> cases s <;> cases v <;> cases r <;> decide

theorem phy_restore_priority (s v : Bool) :
    finishTrial true s v false = .fatal := by rfl

theorem phy_untouched (s v r : Bool) :
    finishTrial false s v r = .untouched := by rfl

theorem rc_denominator (lo mid hi : ℕ) (a : lo ≤ mid)
    (b : mid ≤ hi) (lower : 80000 * hi ≤ 40000000 * 1024)
    (upper : 40000000 * 1024 ≤ 240000 * lo) :
    0 < mid ∧ 170667 ≤ mid ∧ mid ≤ 512000 := by omega

theorem rc_spread (lo mid hi : ℕ) (a : lo ≤ mid) (b : mid ≤ hi)
    (ok : 100 * (hi-lo) ≤ mid) :
    99 * mid ≤ 100 * lo ∧ 100 * hi ≤ 101 * mid := by omega

theorem rc_arithmetic_fits (f n : ℕ) (a : f < 2^32) (b : n < 2^32) :
    f*1024 + n/2 < 2^64 ∧ 240000*n < 2^64 ∧ 100*n < 2^64 := by omega

#print axioms phy_owner
#print axioms phy_fail_closed
#print axioms phy_restore_priority
#print axioms phy_untouched
#print axioms rc_denominator
#print axioms rc_spread
#print axioms rc_arithmetic_fits

-- Exact integer identity for the DC-subtracted conjugate correction.
-- The floating point fit, source and instrument remain empirical.
theorem iq_conjugate_inverse (x y a b s : Int) :
    let u := s*x + (a*x + b*y)
    let v := s*y + (b*x - a*y)
    s*u - (a*u + b*v) = (s*s - (a*a + b*b))*x ∧
    s*v - (b*u - a*v) = (s*s - (a*a + b*b))*y := by
  simp only [Int.mul_sub, Int.sub_mul, Int.mul_add, Int.add_mul,
    Int.mul_assoc, Int.mul_left_comm, Int.mul_comm]
  constructor <;> omega

#print axioms iq_conjugate_inverse

-- S3 fixed-length, digital-only snapshot. Physical behavior is measured separately.
theorem dump_separation (sp pc : ℕ) (stack : sp < 0x3fcb0000)
    (code : pc < 0x403a0000) :
    sp < 0x3fcd0000 ∧ pc < 0x3fcd0000 + 0x6f0000 := by omega

theorem dump_payload (i : ℕ) (h : i < 1024) :
    0x3fcd0000 + 4*i + 4 ≤ 0x3fcd1000 := by omega

theorem dump_guard (i : ℕ) (h : i < 16) :
    0x3fcd1000 ≤ 0x3fcd0000 + 4*(1024+i) ∧
    0x3fcd0000 + 4*(1024+i) + 4 ≤ 0x3fcd1040 ∧
    0x3fcd1040 ≤ 0x3fcdb700 := by omega

theorem signed_ten_range (word : ℕ) :
    let n : Int := ↑(word % 1024)
    let q := if n ≥ 512 then n - 1024 else n
    (-512 : Int) ≤ q ∧ q ≤ 511 := by
  have := Nat.mod_lt word (by decide : 0 < 1024)
  dsimp
  split <;> omega

def dumpComplete (armed done guard : Bool) (written : ℕ) :=
  armed = true ∧ done = true ∧ guard = true ∧ written = 1024

theorem dump_no_partial (a d g : Bool) (n : ℕ) (h : n < 1024) :
    ¬ dumpComplete a d g n := by
  unfold dumpComplete
  omega

theorem dump_no_timeout (a g : Bool) (n : ℕ) :
    ¬ dumpComplete a false g n := by simp [dumpComplete]

theorem dump_silent (nonzero ci cq rails : ℕ) (i : ci ≤ 2*nonzero)
    (q : cq ≤ 2*nonzero) (r : rails ≤ 2*nonzero) (z : nonzero = 0) :
    ci = 0 ∧ cq = 0 ∧ rails = 0 := by omega

theorem dump_timing_order (slow mid fast : ℕ)
    (s : 62 ≤ slow) (m : 24 ≤ mid ∧ mid ≤ 36) (f : fast ≤ 23) :
    fast < mid ∧ mid < slow := by omega

#print axioms dump_separation
#print axioms dump_payload
#print axioms dump_guard
#print axioms signed_ten_range
#print axioms dump_no_partial
#print axioms dump_no_timeout
#print axioms dump_silent
#print axioms dump_timing_order

-- Bounds for the fixed S3 PBUS command and the integer RX statistics.
theorem rx_pbus_word (r dev data : ℕ) (hr : 1 ≤ r ∧ r ≤ 2)
    (hd : dev ≤ 3) (hx : data ≤ 511) :
    32768 ≤ r*32768 + data*64 + dev*4 + 3 ∧
    r*32768 + data*64 + dev*4 + 3 < 131072 := by omega

theorem rx_pbus_distinct (r d x s e y : ℕ) (hd : d ≤ 3) (he : e ≤ 3)
    (hx : x ≤ 511) (hy : y ≤ 511)
    (eq : r*32768+x*64+d*4+3 = s*32768+y*64+e*4+3) :
    r = s ∧ x = y ∧ d = e := by omega

theorem rx_offset (raw : ℕ) (h : raw < 1024) :
    (if raw < 512 then raw + 512 else raw - 512) < 1024 ∧
    ((if raw < 512 then raw + 512 else raw - 512 : ℕ) : Int) =
      (if raw < 512 then (raw : Int) else (raw : Int) - 1024) + 512 := by
  split <;> omega

theorem rx_moment_step (n sum sq x : ℕ) (count : n < 4096)
    (hs : sum ≤ n*1023) (hq : sq ≤ n*1046529) (hx : x ≤ 1023) :
    sum+x ≤ (n+1)*1023 ∧ sq+x*x ≤ (n+1)*1046529 ∧
    sum+x < 2^32 ∧ sq+x*x < 2^32 := by
  have := Nat.mul_le_mul hx hx
  omega

theorem rx_host_width (s q : ℕ) (hs : s ≤ 4096*1023) (hq : q < 2^32) :
    s*s < 2^64 ∧ 2*(4096*q) < 2^64 := by
  have := Nat.mul_le_mul hs hs
  omega

theorem rx_window_edges (a b c d : ℕ) (ha : a < 1024) (hb : b < 1024)
    (hc : c < 1024) (hd : d < 1024) : a+b+c+d ≤ 4092 := by omega

#print axioms rx_pbus_word
#print axioms rx_pbus_distinct
#print axioms rx_offset
#print axioms rx_moment_step
#print axioms rx_host_width
#print axioms rx_window_edges

-- DC control uses sums of 4096 offset-binary codes. These are arithmetic
-- and admission contracts only, not a claim of analog linearity.
theorem dc_span (lo hi : ℕ) (l : lo < 512*4096) (h : 512*4096 < hi)
    (small : 12*4096 ≤ hi-lo) (large : hi-lo ≤ 48*4096) :
    0 < hi-lo ∧ lo < hi ∧ hi-lo ≤ 196608 := by omega

theorem dc_signed_width (s : ℤ) (hs : 0 ≤ s ∧ s ≤ 1023*4096)
    (d : ℤ) (hd : 12*4096 ≤ d ∧ d ≤ 48*4096) :
    let e := 512*4096-s
    (-(2^31) < e) ∧ e < 2^31 ∧
    32*e+d/2 < 2^31 ∧ 32*(-e)+d/2 < 2^31 := by
  dsimp
  omega

-- For a positive denominator, nearest rounding is within half of a step.
theorem dc_round (err d : ℕ) (hd : 0 < d) :
    let q := (32*err + d/2)/d
    2*(d*q) ≤ 64*err + d ∧ 64*err ≤ 2*(d*q) + d := by
  have h := Nat.div_add_mod (32*err + d/2) d
  have r := Nat.mod_lt (32*err + d/2) hd
  dsimp
  omega

theorem dc_exact_half (n k d : ℕ) (hd : 0 < d)
    (tie : 2*n = 2*(d*k)+d) :
    (n + d/2)/d = k+1 := by
  have eq : n+d/2=d*(k+1) := by rw [Nat.mul_add, Nat.mul_one]; omega
  rw [eq, Nat.mul_div_cancel_left _ hd]

theorem dc_within_sweep (code move : ℤ)
    (accepted : 240 ≤ code+move ∧ code+move ≤ 272) :
    -16 ≤ code+move-256 ∧ code+move-256 ≤ 16 ∧
    0 ≤ code+move ∧ code+move < 512 := by omega

theorem dc_axis_separation (primary cross : ℤ)
    (a : 12*4096 ≤ primary) (b : -3*4096 ≤ cross ∧ cross ≤ 3*4096) :
    4*cross ≤ primary ∧ -4*cross ≤ primary := by omega

theorem dc_held_bound (s : ℤ) (h : -2*4096 ≤ s-512*4096 ∧ s-512*4096 ≤ 2*4096) :
    510*4096 ≤ s ∧ s ≤ 514*4096 := by omega

#print axioms dc_span
#print axioms dc_signed_width
#print axioms dc_round
#print axioms dc_exact_half
#print axioms dc_within_sweep
#print axioms dc_axis_separation
#print axioms dc_held_bound

-- 0.0.13. A single slow trigger owns the larger SRAM window.
theorem long_payload (i : ℕ) (h : i < 4096) :
    0x3fcd0000 + 4*i + 4 ≤ 0x3fcd4000 := by omega

theorem long_guard (i : ℕ) (h : i < 16) :
    0x3fcd4000 ≤ 0x3fcd0000 + 4*(4096+i) ∧
    0x3fcd0000 + 4*(4096+i) + 4 ≤ 0x3fcd4040 ∧
    0x3fcd4040 ≤ 0x3fcdb700 := by omega

theorem long_edges : 4096 - 1 = 4095 ∧ 4*(1024-1) = 4092 ∧
    4096 < 2^15 := by decide

-- If the two old histories differ by at least 24 codes and both new
-- means differ by at most two, the history separation fell by ≥22.
theorem rx_history_contrast (a b c d : ℤ)
    (old : b - a ≥ 24*4096) (small : -2*4096 ≤ d-c ∧ d-c ≤ 2*4096) :
    b-a-(d-c) ≥ 22*4096 ∧ b-a-(c-d) ≥ 22*4096 := by omega

-- ABBA cancels an additive linear drift in equally spaced trial indices.
theorem abba_linear (a b drift : ℤ) :
    (b+drift) + (b+2*drift) - (a + (a+3*drift)) = 2*(b-a) := by omega

theorem abba_threshold (a b : ℕ) (positive : a > 0) (ok : 11*a ≤ 10*b) :
    b > a := by omega

-- Exact affine model on scaled integer coordinates, prior to numerical fit.
theorem lo_separation (center scale lo hi : ℤ) :
    (center+scale*hi) - (center+scale*lo) = scale*(hi-lo) := by
  rw [Int.mul_sub]
  omega

theorem lo_residual_extrema (scale center ref lo hi x tol : ℤ)
    (pos : 0 ≤ scale) (within : lo ≤ x ∧ x ≤ hi)
    (left : ref - center - scale*lo ≤ tol)
    (right : -tol ≤ ref - center - scale*hi) :
    -tol ≤ ref - center - scale*x ∧ ref - center - scale*x ≤ tol := by
  have h := Int.mul_le_mul_of_nonneg_left within.1 pos
  have k := Int.mul_le_mul_of_nonneg_left within.2 pos
  omega

#print axioms long_payload
#print axioms long_guard
#print axioms long_edges
#print axioms rx_history_contrast
#print axioms abba_linear
#print axioms abba_threshold
#print axioms lo_separation
#print axioms lo_residual_extrema

-- Ring lab: half-open banks, one wrap per accepted two-bank burst.
theorem ring_banks (i j : ℕ) (hi : i < 16384) (hj : j < 16384) :
    0x3fcb0000 + 4*i + 4 ≤ 0x3fcc0000 ∧
    0x3fcc0000 + 4*j + 4 ≤ 0x3fcd0000 := by omega

theorem ring_rotation (i : ℕ) (h : i < 16384) :
    ((i + 8192) % 16384 + 8192) % 16384 = i := by omega

theorem ring_cut (a b : ℕ) (ha : 9600 ≤ a ∧ a ≤ 11000)
    (hb : 9600 ≤ b ∧ b ≤ 11000) :
    19200 ≤ a+b ∧ a+b ≤ 22000 ∧ (a+b) % 16384 = a+b-16384 ∧
    (a+b) % 16384 < 8192 ∧ 8192 < a := by omega

-- Equal exclusive end / next start partitions the unwrapped logical stream.
theorem ring_partition (a b i : ℕ) (h : i < a+b) :
    (i < a ∧ ¬(a ≤ i ∧ i-a < b)) ∨ (¬ i < a ∧ a ≤ i ∧ i-a < b) := by omega

theorem ring_poll (us : ℕ) (h : us ≤ 800) : 16*us < 16384 := by omega

-- Model one atomic reservation attempt (FREE=0, WRITER=1, READER=3).
def ringReserve (s : ℕ) : ℕ × Bool :=
  if s = 0 then (1, true) else (s, false)

theorem ring_exclusive (s : ℕ) :
    (ringReserve s).2 = true ↔ s = 0 := by
  by_cases h : s = 0 <;> simp [ringReserve, h]

theorem ring_busy_preserved (s : ℕ) (busy : s ≠ 0) :
    ringReserve s = (s, false) := by simp [ringReserve, busy]

theorem ring_consumer_overlap (beginUs stopUs workUs : ℕ)
    (started : beginUs < stopUs) (busy : stopUs < beginUs + workUs) :
    0 < stopUs - beginUs ∧ stopUs - beginUs < workUs := by omega

#print axioms ring_banks
#print axioms ring_rotation
#print axioms ring_cut
#print axioms ring_partition
#print axioms ring_poll
#print axioms ring_exclusive
#print axioms ring_busy_preserved
#print axioms ring_consumer_overlap

-- 0.0.15. The two sub-slices cover the requested payload exactly,
-- with the wrapped prefix disjoint from the suffix at first.
theorem reuse_split (first n : ℕ) (f : first < 16384) (h : n ≤ 11000) :
    let front := min n (16384-first)
    let back := n-front
    front+back = n ∧ first+front ≤ 16384 ∧ back ≤ first ∧
    (first-back) + (16384-first-front) = 16384-n := by
  dsimp
  omega

theorem reuse_group_tail (n : ℕ) :
    4 * (n/4) + n%4 = n ∧ n%4 < 4 := by omega

theorem reuse_alternate (i : ℕ) :
    i%2 ≠ (i+1)%2 ∧ (i+2)%2 = i%2 := by omega

-- A cut at the previous physical endpoint preserves cumulative progress.
theorem reuse_endpoint (total count first : ℕ) (start : first = total%16384) :
    (first+count)%16384 = (total+count)%16384 := by
  rw [start, Nat.mod_add_mod]

theorem reuse_slack (beginUs workUs freeUs pollUs cutUs : ℕ)
    (released : beginUs + workUs ≤ freeUs)
    (early : freeUs < pollUs) (observed : pollUs ≤ cutUs) :
    0 < pollUs-freeUs ∧ beginUs+workUs+(pollUs-freeUs) ≤ cutUs := by omega

theorem reuse_late (start poll cut work : ℕ) (busy : start < poll)
    (stopped : poll ≤ cut) (still : cut < start+work) :
    start < cut ∧ work > poll-start := by omega

theorem reuse_count (segments : ℕ) (both : 2 ≤ segments) :
    (segments-2) + 2 = segments ∧ segments-2 < segments := by omega

theorem reuse_benchmark (a b c d e : ℕ)
    (ab : a ≤ b) (bc : b ≤ c) (cd : c ≤ d) (de : d ≤ e) :
    (b-a)+(c-b)+(d-c)+(e-d) = e-a := by omega

#print axioms reuse_split
#print axioms reuse_group_tail
#print axioms reuse_alternate
#print axioms reuse_endpoint
#print axioms reuse_slack
#print axioms reuse_late
#print axioms reuse_count
#print axioms reuse_benchmark

-- 0.0.16. Abstract bounds for one epoch and the first-fault latch.
theorem duration_budget (segments pairs us : ℕ) (bound : segments ≤ 4096)
    (count : pairs ≤ segments*11000) (time : us ≤ segments*812) :
    pairs ≤ 45056000 ∧ us ≤ 3325952 ∧ pairs < 4294967296 ∧
    16*us < 4294967296 := by omega

theorem accounting_step (total words wraps cursor : ℕ)
    (inv : total = 16384*wraps + cursor) (pos : cursor < 16384)
    (size : words ≤ 11000) :
    total + words = 16384*(wraps + (if cursor+words < 16384 then 0 else 1)) +
      (cursor+words)%16384 := by
  split <;> omega

theorem checkpoint_index (n : ℕ) (positive : 0 < n) (bound : n < 4096)
    (aligned : n%512 = 0) :
    n/512 - 1 < 7 ∧ (n/512 - 1 + 1)*512 = n := by omega

theorem checkpoint_distance (a b : ℕ) (first : a%512 = 0)
    (second : b%512 = 0) (later : a < b) : a+512 ≤ b := by omega

def latchFirst (old : Option (ℕ × ℕ)) (next : ℕ × ℕ) :=
  old.or (some next)

theorem first_fault_stable (a b : ℕ × ℕ) :
    latchFirst (latchFirst none a) b = some a := by rfl

theorem late_no_slack (free poll : ℕ) :
    poll - free = 0 ↔ poll ≤ free := by omega

theorem peak_step (peak work k : ℕ) (prior : k ≤ peak) :
    k ≤ max peak work ∧ work ≤ max peak work := by omega

theorem interval_difference (n p t u : ℕ)
    (left : n ≤ 16*t + 128 ∧ 16*t ≤ n + 128)
    (right : p ≤ 16*u + 128 ∧ 16*u ≤ p + 128)
    (order : n ≤ p ∧ t ≤ u) :
    p-n ≤ 16*(u-t)+256 ∧ 16*(u-t) ≤ p-n+256 := by omega

#print axioms duration_budget
#print axioms accounting_step
#print axioms checkpoint_index
#print axioms checkpoint_distance
#print axioms first_fault_stable
#print axioms late_no_slack
#print axioms peak_step
#print axioms interval_difference

-- 0.0.17. Selection of the first eight samples in odd segments
-- 1025..4095 and conservation for a bounded drop-new FIFO.
theorem delivery_selection (segment : ℕ) (lo : 1025 ≤ segment)
    (hi : segment < 4096) (odd : segment % 2 = 1) :
    let seq := (segment-1023)/2
    1 ≤ seq ∧ seq ≤ 1536 ∧ 1023 + 2*seq = segment := by
  dsimp
  omega

theorem delivery_inverse (seq : ℕ) (bounds : 1 ≤ seq ∧ seq ≤ 1536) :
    let seg := 1023 + 2*seq
    1025 ≤ seg ∧ seg < 4096 ∧ seg%2 = 1 ∧ (seg-1023)/2 = seq := by
  dsimp
  omega

theorem delivery_slice (start offset count : ℕ) (h : start < 16384)
    (present : 9600 ≤ count) (k : offset < 8) :
    offset < count ∧ (start+offset)%16384 < 16384 ∧ start+offset < 32768 := by omega

theorem delivery_push (selected sent dropped len : ℕ)
    (inv : selected = sent + dropped + len) (bound : len < 8) :
    selected + 1 = sent + dropped + (len+1) ∧ len+1 ≤ 8 := by omega

theorem delivery_full (selected sent dropped : ℕ)
    (inv : selected = sent + dropped + 8) :
    selected+1 = sent + (dropped+1) + 8 := by omega

theorem delivery_pop (selected sent dropped len : ℕ)
    (inv : selected = sent + dropped + len) (nonempty : 0 < len) :
    selected = sent+1 + dropped + (len-1) := by omega

theorem delivery_gap (prev seq received dropped : ℕ)
    (order : prev < seq) (inv : prev = received + dropped) :
    seq - (received+1) = dropped + (seq-prev-1) := by omega

theorem delivery_credit (credit : ℕ) (grant : credit ≤ 16) :
    credit+16 ≤ 32 ∧ 16 ≤ credit+16 := by omega

theorem delivery_drain (sent dropped : ℕ) (inv : 1536 = sent + dropped) :
    12288 = sent*8 + dropped*8 := by omega

#print axioms delivery_selection
#print axioms delivery_inverse
#print axioms delivery_slice
#print axioms delivery_push
#print axioms delivery_full
#print axioms delivery_pop
#print axioms delivery_gap
#print axioms delivery_credit
#print axioms delivery_drain

-- 0.0.18. Chronological ownership split and exact fixed-point bounds.
theorem rate_partition (a n : ℕ) (size : 9600 ≤ n ∧ n ≤ 11000) :
    let p := 5120 - a%1024
    4097 ≤ p ∧ p ≤ 5120 ∧ (a+p)%1024 = 0 ∧
    p+4096 < n ∧ p+4096+(n-p-4096)+(16384-n) = 16384 := by
  dsimp
  omega

theorem rate_split_exclusive (p k : ℕ) :
    (p ≤ k ∧ k < p+4096) ↔ ¬(k < p ∨ p+4096 ≤ k) := by omega

theorem rate_wrap (a n : ℕ) (start : a < 16384) (len : n ≤ 16384) :
    let head := min n (16384-a)
    a+head ≤ 16384 ∧ n-head ≤ a ∧ head+(n-head) = n := by
  dsimp
  omega

theorem rate_wrap_unique (a i j : ℕ) (h : i < j) (bound : j < 16384) :
    (a+i)%16384 ≠ (a+j)%16384 := by omega

theorem rate_lane (k s x : ℕ) (count : k < 1024) (sum : s ≤ 1023*k) (lane : x ≤ 1023) :
    s+x ≤ 1023*(k+1) ∧ s+x < 1048576 := by omega

theorem rate_bias (s : ℤ) (h : 0 ≤ s ∧ s ≤ 1047552) :
    -524288 ≤ s-524288 ∧ s-524288 ≤ 523264 := by omega

theorem rate_stage (a b c d lo hi : ℤ)
    (ha : lo ≤ a ∧ a ≤ hi) (hb : lo ≤ b ∧ b ≤ hi)
    (hc : lo ≤ c ∧ c ≤ hi) (hd : lo ≤ d ∧ d ≤ hi) :
    4*lo ≤ a+b+c+d ∧ a+b+c+d ≤ 4*hi := by omega

theorem rate_q5 (v : ℤ) (bound : -524288*256 ≤ v ∧ v ≤ 523264*256) :
    let q := (v+4096)/8192;
    -2147483648 ≤ v+4096 ∧ v+4096 < 2147483648 ∧
    -16384 ≤ q ∧ q ≤ 16352 ∧ -4096 ≤ v-q*8192 ∧ v-q*8192 < 4096 := by
  dsimp
  omega

theorem rate_interval (n : ℕ) (bound : 1 ≤ n ∧ n ≤ 864) :
    let first := 10993664 + (n-1)*32768
    first%4096 = 0 ∧ first+7*4096 < 4095*9600 ∧
    first+7*4096+4096 = 10993664 + n*32768 := by
  dsimp
  omega

theorem rate_join_gap (prev next : ℕ) (order : prev < next) :
    (10993664+next*32768) - (10993664+prev*32768+7*4096)
      = 4096+(next-prev-1)*32768 := by omega

theorem rate_emissions (n : ℕ) (warm : 16384 ≤ n) :
    let k := n/4096-3
    1 ≤ k ∧ (k+3)*4096 ≤ n ∧ n < (k+4)*4096 := by
  dsimp
  omega

#print axioms rate_partition
#print axioms rate_split_exclusive
#print axioms rate_wrap
#print axioms rate_wrap_unique
#print axioms rate_lane
#print axioms rate_bias
#print axioms rate_stage
#print axioms rate_q5
#print axioms rate_interval
#print axioms rate_join_gap
#print axioms rate_emissions

-- 0.0.19. Fixed-size extended epochs, revised arithmetic and distinct loss intervals.
theorem extended_budget (n pairs elapsed : ℕ) (limit : n ≤ 16384)
    (samples : pairs ≤ n*11000) (time : elapsed ≤ n*812) :
    pairs < 2^32 ∧ elapsed+50000 < 14000000 ∧ 16*elapsed < 2^32 := by omega

theorem extended_feed (n : ℕ) (live : 0 < n ∧ n < 16384) (aligned : n%512 = 0) :
    1 ≤ n/512 ∧ n/512 ≤ 31 ∧ n/512*512 = n := by omega

theorem extended_checkpoint (n : ℕ) (live : 0 < n ∧ n < 16384) (aligned : n%2048 = 0) :
    n%512 = 0 ∧ n/2048 - 1 < 7 ∧ (n/2048 - 1 + 1)*2048 = n := by omega

theorem extended_end (seq : ℕ) (ok : 1 ≤ seq ∧ seq ≤ 4416) :
    let first := 10993664 + (seq-1)*32768
    first%4096 = 0 ∧ first+7*4096 ≤ 155693056 ∧ first+7*4096 < 16383*9600 := by
  dsimp
  omega

theorem split_ten (a n : ℕ) (h : 9600 ≤ n ∧ n ≤ 11000) :
    let p := 4096 - a%512
    3585 ≤ p ∧ p ≤ 4096 ∧ (a+p)%512 = 0 ∧ p+5120 < n ∧
    p+5120+(n-p-5120)+(16384-n) = 16384 := by
  dsimp
  omega

theorem split_ten_disjoint (p k : ℕ) :
    (p ≤ k ∧ k < p+5120) ↔ ¬(k < p ∨ p+5120 ≤ k) := by omega

theorem short_lane (k s x : ℕ) (count : k < 512) (sum : s ≤ 1023*k) (lane : x ≤ 1023) :
    s+x ≤ 1023*(k+1) ∧ s+x ≤ 523776 := by omega

theorem short_bias (s : ℤ) (h : 0 ≤ s ∧ s ≤ 523776) :
    -262144 ≤ s-262144 ∧ s-262144 ≤ 261632 := by omega

theorem rolling_eight (old leaving entering lo hi : ℤ)
    (rest : 7*lo ≤ old-leaving ∧ old-leaving ≤ 7*hi)
    (sample : lo ≤ entering ∧ entering ≤ hi) :
    8*lo ≤ old-leaving+entering ∧ old-leaving+entering ≤ 8*hi := by omega

theorem rolling_peak (lo hi : ℤ) (l : -262144*512 ≤ lo) (h : hi ≤ 261632*512)
    (seven sample : ℤ) (rest : 7*lo ≤ seven ∧ seven ≤ 7*hi) (x : lo ≤ sample ∧ sample ≤ hi) :
    -2147483648 ≤ seven ∧ seven < 2147483648 ∧
    -1073741824 ≤ seven+sample ∧ seven+sample ≤ 1071644672 := by omega

theorem extended_q5 (v : ℤ) (bound : -1073741824 ≤ v ∧ v ≤ 1071644672) :
    let q := (v+32768)/65536;
    -2147483648 ≤ v+32768 ∧ v+32768 < 2147483648 ∧
    -16384 ≤ q ∧ q ≤ 16352 ∧ -32768 ≤ v-q*65536 ∧ v-q*65536 < 32768 := by
  dsimp
  omega

theorem repeated_gap (seen lost first recovered : ℕ) (start : first = seen + lost + 9)
    (resumption : first < recovered) :
    recovered = seen + 8 + (lost + (recovered-first)) + 1 := by omega

theorem three_losses (n a b c : ℕ) (balance : 4416 = n+a+b+c) :
    35328 = n*8+a*8+b*8+c*8 := by omega

#print axioms extended_budget
#print axioms extended_feed
#print axioms extended_checkpoint
#print axioms extended_end
#print axioms split_ten
#print axioms split_ten_disjoint
#print axioms short_lane
#print axioms short_bias
#print axioms rolling_eight
#print axioms rolling_peak
#print axioms extended_q5
#print axioms repeated_gap
#print axioms three_losses

-- C6 HP/LP parallel execution. Arithmetic contracts only.
theorem c6_reserved_banks (bank i : ℕ) (b : bank < 4) (word : i < 16384) :
    let addr := 0x40820000 + bank * 65536 + 4 * i
    0x40820000 ≤ addr ∧ addr + 4 ≤ 0x40860000 ∧
    (0x40840000 ≤ addr ∧ addr < 0x40850000 ↔ bank = 2) := by
  dsimp
  omega

theorem c6_tail (n i : ℕ) (size : n = 1024 ∨ n = 4096) (inside : i < n) :
    0x40840000 + 4*i + 4 ≤ 0x40844000 ∧
    4*16384-n ≥ 61440 := by omega

theorem c6_lp_bounds (len sp : ℕ) (code : len < 0xf80)
    (stack : 0x50001000 ≤ sp ∧ sp ≤ 0x50003000) :
    0x50000080 + len < sp ∧ sp + 20 ≤ 0x50004000 := by omega

theorem c6_adc_replication (a : ℕ) (bound : a < 4096) :
    a*65537 < 2^32 ∧ a*65537%65536 = a ∧ a*65537/65536 = a := by omega

theorem c6_ack_fresh (n : ℕ) (valid : n < 2^32) :
    (n+1)%(2^32) ≠ n ∧ ((n+1)%(2^32) = 0 ↔ n = 2^32-1) := by omega

theorem c6_block_ack (previous last : ℕ)
    (p : previous < 2^32) (l : last < 2^32)
    (next : (last + 2^32 - previous) % (2^32) = 32) :
    last = (previous+32)%(2^32) ∧ (last < previous → last < 32) := by omega

theorem c6_audit_budget (adc reply : ℕ) (a : adc < 400) (r : reply < 700) (order : adc ≤ reply) :
    300 < 1000-reply ∧ reply-adc < 700-adc := by omega

theorem c6_host_chain (n : ℕ) (pos : 1 ≤ n) :
    (n-1)*32 + 32 = n*32 ∧ (n-1)*32000 + 32000 = n*32000 := by omega

#print axioms c6_reserved_banks
#print axioms c6_tail
#print axioms c6_lp_bounds
#print axioms c6_adc_replication
#print axioms c6_ack_fresh
#print axioms c6_block_ack
#print axioms c6_audit_budget
#print axioms c6_host_chain

-- v21 bounds for both the asynchronous cut and the aligned worker.
theorem split_eleven (a n : ℕ) (h : 9600 ≤ n ∧ n ≤ 11000) :
    let p := 3584 - a%512
    3073 ≤ p ∧ p ≤ 3584 ∧ (a+p)%512 = 0 ∧ p+5632 < n ∧
    p+5632+(n-p-5632)+(16384-n) = 16384 := by
  dsimp
  omega

theorem split_eleven_disjoint (p k : ℕ) :
    (p ≤ k ∧ k < p+5632) ↔ ¬(k < p ∨ p+5632 ≤ k) := by omega

theorem half_lane (k s x : ℕ) (count : k < 256) (sum : s ≤ 1023*k) (lane : x ≤ 1023) :
    s+x ≤ 1023*(k+1) ∧ s+x ≤ 261888 := by omega

theorem shifted_pair (a b c : ℤ)
    (ha : 0 ≤ a ∧ a ≤ 261888) (hb : 0 ≤ b ∧ b ≤ 261888)
    (hc : 0 ≤ c ∧ c ≤ 261888) :
    a + 2*b + c = (a+b)+(b+c) ∧
    -524288 ≤ a+2*b+c-524288 ∧ a+2*b+c-524288 ≤ 523264 := by omega

theorem shifted_peak (seven sample : ℤ)
    (rest : 7*(-524288*512) ≤ seven ∧ seven ≤ 7*(523264*512))
    (x : -524288*512 ≤ sample ∧ sample ≤ 523264*512) :
    -2147483648 ≤ seven ∧ seven < 2147483648 ∧
    -2147483648 ≤ seven+sample ∧ seven+sample ≤ 2143289344 := by omega

theorem shifted_q5 (v : ℤ) (bound : -2147483648 ≤ v ∧ v ≤ 2143289344) :
    let q := (v+65536)/131072;
    -2147483648 ≤ v+65536 ∧ v+65536 < 2147483648 ∧
    -16384 ≤ q ∧ q ≤ 16352 ∧ -65536 ≤ v-q*131072 ∧ v-q*131072 < 65536 := by
  dsimp
  omega

theorem shifted_support : (1+4*7)*512+256 = 15104 ∧ 15104 ≤ 16384 := by decide

theorem c6_path_bounds (i : ℕ) (lo : 6 ≤ i) (hi : i < 22) :
    i-6 < 16 ∧ (i-6)*32768 ≤ 491520 ∧ (i-6 = 15 ↔ i = 21) := by omega

theorem stale_fragment (a b : ℕ) (expired : a + 64 ≤ b) :
    ¬ b - a < 64 := by omega

#print axioms split_eleven
#print axioms split_eleven_disjoint
#print axioms half_lane
#print axioms shifted_pair
#print axioms shifted_peak
#print axioms shifted_q5
#print axioms shifted_support
#print axioms c6_path_bounds
#print axioms stale_fragment

-- v22 quarter-block decomposition. No assumptions on phase or signal.
theorem quarter_lane (k s x : ℕ) (count : k < 128) (sum : s ≤ 1023*k) (lane : x ≤ 1023) :
    s+x ≤ 1023*(k+1) ∧ s+x ≤ 130944 := by omega

theorem quarter_parts (a b c d : ℕ)
    (ha : a ≤ 130944) (hb : b ≤ 130944) (hc : c ≤ 130944) (hd : d ≤ 130944) :
    let tail := b+2*c+3*d
    let whole := 4*(a+b+c+d)
    tail ≤ whole ∧ whole ≤ 2095104 ∧ tail ≤ 785664 ∧
    whole-tail = 4*a+3*b+2*c+d ∧ whole-tail ≤ 1309440 := by
  dsimp
  omega

theorem quarter_windows (a b c d e f g : ℤ) :
    (a+2*b+3*c)+(4*d+3*e+2*f+g) =
    (a+b+c+d)+(b+c+d+e)+(c+d+e+f)+(d+e+f+g) := by omega

theorem quarter_bias (x y : ℤ) (a : 0 ≤ x ∧ x ≤ 785664) (b : 0 ≤ y ∧ y ≤ 1309440) :
    -1048576 ≤ x+y-1048576 ∧ x+y-1048576 ≤ 1046528 := by omega

theorem quarter_rolling (r s : ℤ)
    (h : 7*(-1048576*64) ≤ r ∧ r ≤ 7*(1046528*64))
    (k : -1048576*64 ≤ s ∧ s ≤ 1046528*64) :
    -2147483648 ≤ r ∧ r < 2147483648 ∧
    -536870912 ≤ r+s ∧ r+s ≤ 535822336 := by omega

theorem quarter_last (n : ℕ) (v : ℤ) (count : n ≤ 8)
    (bounds : -536870912*n ≤ v ∧ v ≤ 535822336*n) :
    -4294967296 ≤ v ∧ v ≤ 4286578688 ∧
    -9223372036854775808 ≤ v+131072 ∧ v+131072 < 9223372036854775808 := by omega

theorem quarter_round (v : ℤ) (bounds : -4294967296 ≤ v ∧ v ≤ 4286578688) :
    let q := (v+131072)/262144;
    -16384 ≤ q ∧ q ≤ 16352 ∧ -131072 ≤ v-q*262144 ∧ v-q*262144 < 131072 := by
  dsimp
  omega

theorem quarter_support : 29*512+3*128 = 15232 ∧ 15232 ≤ 16384 := by decide

theorem irregular_triple :
    11000+9600+10120 = 3*10240 ∧ 5*(11000+9600+10120)+10240 = 16*10240 := by decide

theorem c6_window_totals : 9*(1024+4096+1024+1024) = 64512 := by decide

theorem c6_mux_separation (fast slow : ℕ)
    (a : 189 ≤ fast ∧ fast ≤ 195) (b : 477 ≤ slow ∧ slow ≤ 483) :
    2*fast < slow ∧ slow < 3*fast := by omega

theorem c6_expiry (t start : ℕ) (h : 50000 ≤ t-start) :
    start+50000 ≤ t := by omega

#print axioms quarter_lane
#print axioms quarter_parts
#print axioms quarter_windows
#print axioms quarter_bias
#print axioms quarter_rolling
#print axioms quarter_last
#print axioms quarter_round
#print axioms quarter_support
#print axioms irregular_triple
#print axioms c6_window_totals
#print axioms c6_mux_separation
#print axioms c6_expiry

-- v23 eight shifted boxcars and fixed C6 controls.
theorem eighth_lane (k s x : ℕ) (count : k < 64) (sum : s ≤ 1023*k) (lane : x ≤ 1023) :
    s+x ≤ 1023*(k+1) ∧ s+x ≤ 65472 ∧ (s+x)*1024 ≤ 67043328 := by omega

theorem eighth_parts (a b c d e f g h : ℕ)
    (ha : a ≤ 65472) (hb : b ≤ 65472) (hc : c ≤ 65472) (hd : d ≤ 65472)
    (he : e ≤ 65472) (hf : f ≤ 65472) (hg : g ≤ 65472) (hh : h ≤ 65472) :
    let tail := b+d+f+h+2*(c+d+g+h)+4*(e+f+g+h)
    let whole := 8*(a+b+c+d+e+f+g+h)
    tail ≤ whole ∧ whole ≤ 4190208 ∧ tail ≤ 1833216 ∧
    tail = b+2*c+3*d+4*e+5*f+6*g+7*h ∧
    whole-tail = 8*a+7*b+6*c+5*d+4*e+3*f+2*g+h ∧ whole-tail ≤ 2356992 := by
  dsimp
  omega

theorem eighth_windows (a b c d e f g h i j k l m n p : ℤ) :
    (a+2*b+3*c+4*d+5*e+6*f+7*g)+(8*h+7*i+6*j+5*k+4*l+3*m+2*n+p) =
    (a+b+c+d+e+f+g+h)+(b+c+d+e+f+g+h+i)+(c+d+e+f+g+h+i+j)+(d+e+f+g+h+i+j+k)+
    (e+f+g+h+i+j+k+l)+(f+g+h+i+j+k+l+m)+(g+h+i+j+k+l+m+n)+(h+i+j+k+l+m+n+p) := by omega

theorem eighth_bias (x y : ℤ) (a : 0 ≤ x ∧ x ≤ 1833216) (b : 0 ≤ y ∧ y ≤ 2356992) :
    -2097152 ≤ x+y-2097152 ∧ x+y-2097152 ≤ 2093056 := by omega

theorem eighth_rolling (r s : ℤ)
    (h : 7*(-2097152*64) ≤ r ∧ r ≤ 7*(2093056*64))
    (k : -2097152*64 ≤ s ∧ s ≤ 2093056*64) :
    -2147483648 ≤ r ∧ r < 2147483648 ∧
    -1073741824 ≤ r+s ∧ r+s ≤ 1071644672 := by omega

theorem eighth_last (n : ℕ) (v : ℤ) (count : n ≤ 8)
    (bounds : -1073741824*n ≤ v ∧ v ≤ 1071644672*n) :
    -8589934592 ≤ v ∧ v ≤ 8573157376 ∧
    -9223372036854775808 ≤ v+262144 ∧ v+262144 < 9223372036854775808 := by omega

theorem eighth_round (v : ℤ) (bounds : -8589934592 ≤ v ∧ v ≤ 8573157376) :
    let q := (v+262144)/524288;
    -16384 ≤ q ∧ q ≤ 16352 ∧ -262144 ≤ v-q*524288 ∧ v-q*524288 < 262144 := by
  dsimp
  omega

theorem eighth_support : 29*512+7*64 = 15296 ∧ 15296 ≤ 16384 := by decide

theorem usb_record_budget : 4096*192 = 786432 ∧ 192 ≤ 208 := by decide

theorem usb_progress (t a w : ℕ) (dt : 1000000 ≤ t)
    (ha : t/1000 ≤ a+2) (hw : a ≤ w*32+33) : 998 ≤ a ∧ 31 ≤ w := by omega

theorem estimator_lengths : 4096*4 < 131072 ∧ 1024*4 < 131072 ∧
    8*1024 = 8192 := by decide

#print axioms eighth_lane
#print axioms eighth_parts
#print axioms eighth_windows
#print axioms eighth_bias
#print axioms eighth_rolling
#print axioms eighth_last
#print axioms eighth_round
#print axioms eighth_support
#print axioms usb_record_budget
#print axioms usb_progress
#print axioms estimator_lengths

-- v24. One slice is 32 biased unsigned ten-bit values.
theorem sixteenth_lane (n s x : ℕ) (count : n < 32) (sum : s ≤ 1023*n) (lane : x ≤ 1023) :
    s+x ≤ 1023*(n+1) ∧ s+x ≤ 32736 ∧ (s+x)*1024 ≤ 33521664 := by omega

theorem sixteenth_parts (x0 x1 x2 x3 x4 x5 x6 x7 x8 x9 x10 x11 x12 x13 x14 x15 : ℕ)
    (b0 : x0 ≤ 32736)
    (b1 : x1 ≤ 32736)
    (b2 : x2 ≤ 32736)
    (b3 : x3 ≤ 32736)
    (b4 : x4 ≤ 32736)
    (b5 : x5 ≤ 32736)
    (b6 : x6 ≤ 32736)
    (b7 : x7 ≤ 32736)
    (b8 : x8 ≤ 32736)
    (b9 : x9 ≤ 32736)
    (b10 : x10 ≤ 32736)
    (b11 : x11 ≤ 32736)
    (b12 : x12 ≤ 32736)
    (b13 : x13 ≤ 32736)
    (b14 : x14 ≤ 32736)
    (b15 : x15 ≤ 32736) :
    let tail := 0*x0+1*x1+2*x2+3*x3+4*x4+5*x5+6*x6+7*x7+8*x8+9*x9+10*x10+11*x11+12*x12+13*x13+14*x14+15*x15
    let whole := 16*(x0+x1+x2+x3+x4+x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15)
    tail ≤ whole ∧ whole ≤ 8380416 ∧ tail ≤ 3928320 ∧
    whole-tail = 16*x0+15*x1+14*x2+13*x3+12*x4+11*x5+10*x6+9*x7+8*x8+7*x9+6*x10+5*x11+4*x12+3*x13+2*x14+1*x15 ∧ whole-tail ≤ 4452096 := by
  dsimp
  omega

theorem sixteenth_windows (x0 x1 x2 x3 x4 x5 x6 x7 x8 x9 x10 x11 x12 x13 x14 x15 x16 x17 x18 x19 x20 x21 x22 x23 x24 x25 x26 x27 x28 x29 x30 : ℤ) :
    1*x0+2*x1+3*x2+4*x3+5*x4+6*x5+7*x6+8*x7+9*x8+10*x9+11*x10+12*x11+13*x12+14*x13+15*x14+16*x15+15*x16+14*x17+13*x18+12*x19+11*x20+10*x21+9*x22+8*x23+7*x24+6*x25+5*x26+4*x27+3*x28+2*x29+1*x30 =
    (x0+x1+x2+x3+x4+x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15) +
    (x1+x2+x3+x4+x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15+x16) +
    (x2+x3+x4+x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15+x16+x17) +
    (x3+x4+x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15+x16+x17+x18) +
    (x4+x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15+x16+x17+x18+x19) +
    (x5+x6+x7+x8+x9+x10+x11+x12+x13+x14+x15+x16+x17+x18+x19+x20) +
    (x6+x7+x8+x9+x10+x11+x12+x13+x14+x15+x16+x17+x18+x19+x20+x21) +
    (x7+x8+x9+x10+x11+x12+x13+x14+x15+x16+x17+x18+x19+x20+x21+x22) +
    (x8+x9+x10+x11+x12+x13+x14+x15+x16+x17+x18+x19+x20+x21+x22+x23) +
    (x9+x10+x11+x12+x13+x14+x15+x16+x17+x18+x19+x20+x21+x22+x23+x24) +
    (x10+x11+x12+x13+x14+x15+x16+x17+x18+x19+x20+x21+x22+x23+x24+x25) +
    (x11+x12+x13+x14+x15+x16+x17+x18+x19+x20+x21+x22+x23+x24+x25+x26) +
    (x12+x13+x14+x15+x16+x17+x18+x19+x20+x21+x22+x23+x24+x25+x26+x27) +
    (x13+x14+x15+x16+x17+x18+x19+x20+x21+x22+x23+x24+x25+x26+x27+x28) +
    (x14+x15+x16+x17+x18+x19+x20+x21+x22+x23+x24+x25+x26+x27+x28+x29) +
    (x15+x16+x17+x18+x19+x20+x21+x22+x23+x24+x25+x26+x27+x28+x29+x30) := by omega

theorem sixteenth_bias (x y : ℤ) (a : 0 ≤ x ∧ x ≤ 3928320) (b : 0 ≤ y ∧ y ≤ 4452096) :
    -4194304 ≤ x+y-4194304 ∧ x+y-4194304 ≤ 4186112 := by omega

theorem sixteenth_rolling (r s : ℤ)
    (h : 7*(-4194304*64) ≤ r ∧ r ≤ 7*(4186112*64))
    (k : -4194304*64 ≤ s ∧ s ≤ 4186112*64) :
    -2147483648 ≤ r ∧ r < 2147483648 ∧
    -2147483648 ≤ r+s ∧ r+s ≤ 2143289344 := by omega

theorem sixteenth_last (n : ℕ) (v : ℤ) (count : n ≤ 8)
    (bounds : -2147483648*n ≤ v ∧ v ≤ 2143289344*n) :
    -17179869184 ≤ v ∧ v ≤ 17146314752 ∧
    -9223372036854775808 ≤ v+524288 ∧ v+524288 < 9223372036854775808 := by omega

theorem sixteenth_round (v : ℤ) (bounds : -17179869184 ≤ v ∧ v ≤ 17146314752) :
    let q := (v+524288)/1048576;
    -16384 ≤ q ∧ q ≤ 16352 ∧ -524288 ≤ v-q*1048576 ∧ v-q*1048576 < 524288 := by
  dsimp
  omega

theorem sixteenth_support : 29*512+15*32 = 15328 ∧ 15328 ≤ 16384 := by decide

theorem console_remaining (n k m : ℕ) (a : k ≤ n) (b : n ≤ 192)
    (c : 0 < m ∧ m ≤ n-k) : k+m ≤ n ∧ n-(k+m) < n-k ∧ k+m ≤ 192 := by omega

theorem console_whole : 10+168 ≤ 192 := by decide

theorem gate_partition (i : ℕ) (hi : i < 26) :
    (i < 8 ∨ (8 ≤ i ∧ i < 24 ∧ i-8 < 16) ∨ 24 ≤ i) ∧ i+44 ≤ 69 := by omega

theorem gate_accounting : 26 = 15+11 ∧ 11*1024 = 11264 ∧ 5*1024 = 5120 := by decide

#print axioms sixteenth_lane
#print axioms sixteenth_parts
#print axioms sixteenth_windows
#print axioms sixteenth_bias
#print axioms sixteenth_rolling
#print axioms sixteenth_last
#print axioms sixteenth_round
#print axioms sixteenth_support
#print axioms console_remaining
#print axioms console_whole
#print axioms gate_partition
#print axioms gate_accounting

-- A full group costs 16 HELLO credits and one HEALTH credit.
theorem flow_grant (sent ack total : ℕ) (a : ack ≤ sent)
    (b : sent ≤ total) (c : sent - ack ≤ 136) :
    let g := min (136 - (sent - ack)) (total - sent) / 17
    sent + 17*g ≤ total ∧ sent + 17*g - ack ≤ 136 ∧ g ≤ 8 := by
  dsimp
  omega

theorem flow_ack (sent ack : ℕ) (a : ack < sent)
    (b : sent - ack ≤ 136) :
    ack+1 ≤ sent ∧ sent-(ack+1) < sent-ack ∧ sent-(ack+1) ≤ 135 := by omega

theorem flow_count : 2048*17 = 34816 ∧ 2048*16 = 32768 ∧ 2048/32 = 64 := by decide

theorem interpolated_bounds (a b f : ℤ) (ha : -480 ≤ a ∧ a ≤ 480)
    (hb : -480 ≤ b ∧ b ≤ 480) (hf : 0 ≤ f ∧ f < 64) :
    -30720 ≤ (64-f)*a+f*b ∧ (64-f)*a+f*b ≤ 30720 := by
  have h : 0 ≤ 64-f := by omega
  have l := Int.mul_le_mul_of_nonneg_left ha.1 h
  have r := Int.mul_le_mul_of_nonneg_left hb.1 hf.1
  have u := Int.mul_le_mul_of_nonneg_left ha.2 h
  have w := Int.mul_le_mul_of_nonneg_left hb.2 hf.1
  omega

theorem interpolation_round (v : ℤ) (h : -30720 ≤ v ∧ v ≤ 30720) :
    let q := if v < 0 then -((-v+32)/64) else (v+32)/64;
    -480 ≤ q ∧ q ≤ 480 ∧ -32 ≤ v-64*q ∧ v-64*q ≤ 32 := by
  dsimp
  split <;> omega

theorem rx_bus_fields (slot : ℕ) (h : slot < 12) :
    slot / 3 < 4 ∧ slot % 3 * 9 + 9 ≤ 27 ∧ slot+16 < 32 := by omega

#print axioms flow_grant
#print axioms flow_ack
#print axioms flow_count
#print axioms interpolated_bounds
#print axioms interpolation_round
#print axioms rx_bus_fields

-- C6 selector 1 uses two nine-bit fields, independent of the FE control bit.
theorem rx_selector_roundtrip (a b : ℕ) (ha : a < 512) (hb : b < 512) :
    let w := 512*a+b;
    w / 512 = a ∧ w % 512 = b ∧ w < 2^18 := by
  dsimp
  omega

theorem rx_cursor_delta (p q k : ℕ) (hp : p < 16384)
    (hk : k < 16384) (h : (p+k) % 16384 = q) :
    (q+16384-p) % 16384 = k ∧ (q < p ↔ 16384 ≤ p+k) := by omega

theorem rx_poll_window (us words : ℕ) (h : us ≤ 10) (w : words ≤ (us+1)*80) :
    words ≤ 880 ∧ words < 16384 := by omega

theorem rx_cycle_accounting (first last advance : ℕ)
    (a : first < 16384) (b : last < 16384) (c : advance+first = 8*16384+last) :
    advance = 8*16384+last-first ∧ 7*16384 < advance ∧ advance < 9*16384 := by omega

theorem rx_stats_center (s xy : ℤ) (hs : -4294967296 ≤ s ∧ s ≤ 4294967296)
    (hp : -70368744177664 ≤ xy ∧ xy ≤ 70368744177664) :
    -9223372036854775808 < s*16384-xy ∧ s*16384-xy < 9223372036854775807 := by omega

theorem rx_lag_limit (x y : ℤ) (hx : -512 ≤ x ∧ x ≤ 511)
    (hy : -512 ≤ y ∧ y ≤ 511) :
    -1023 ≤ x-y ∧ x-y ≤ 1023 := by omega

theorem rx_lag_storage : 16384*2*1023*1023 < 9223372036854775807 ∧
    16384*2*1023*1023/4 > 4294967295 := by decide

theorem ticket_radix (n : ℕ) (hn : n < 456976) :
    n/17576 < 26 ∧ (n/676)%26 < 26 ∧ (n/26)%26 < 26 ∧ n%26 < 26 ∧
    17576*(n/17576) + 676*((n/676)%26) + 26*((n/26)%26) + n%26 = n := by omega

theorem ticket_long_trial : 2048*17 = 34816 ∧ 34816 < 456976 ∧ 8*17*8 = 1088 := by decide

#print axioms rx_selector_roundtrip
#print axioms rx_cursor_delta
#print axioms rx_poll_window
#print axioms rx_cycle_accounting
#print axioms rx_stats_center
#print axioms rx_lag_limit
#print axioms rx_lag_storage
#print axioms ticket_radix
#print axioms ticket_long_trial

/- C6 two-region handoff. Word offsets from the reserved area base.
   The rate assumption is a measured digital cursor slope, not an RF clock. -/
theorem c6_bank_separation (i j : ℕ) (hi : i < 16384) (hj : j < 16384) :
    i < 32768+j ∧ 32768+j < 65536 ∧
    0x40820000 + 4*i < 0x40830000 ∧
    0x40840000 + 4*j < 0x40850000 := by omega

theorem c6_retire_split (first count : ℕ) (hf : first < 16384)
    (hc : 13312 ≤ count ∧ count ≤ 13440) :
    let head := min (16384-first) count
    head ≤ 16384-first ∧ count-head ≤ first ∧
    head+(count-head) = count ∧ 16384-count ≥ 2944 := by
  dsimp
  omega

theorem c6_single_wrap (first count : ℕ) (hf : first < 16384)
    (hc : 13312 ≤ count ∧ count ≤ 13440) :
    let last := (first+count)%16384
    (first+count = last ∧ first < last) ∨
    (first+count = 16384+last ∧ last < first) := by
  dsimp
  omega

theorem c6_stream_step (total wraps first count : ℕ)
    (ht : total = 16384*wraps+first) (hf : first < 16384)
    (hc : 13312 ≤ count ∧ count ≤ 13440) :
    total+count = 16384*(wraps + (if (first+count)%16384 < first then 1 else 0)) +
      (first+count)%16384 := by
  split <;> omega

theorem c6_search_injective (p i j : ℕ) (a : i < 96) (b : j < 96)
    (same : (p+16368+i)%16384 = (p+16368+j)%16384) : i = j := by omega

theorem c6_no_hidden_lap (elapsed advance : ℕ) (budget : elapsed < 900)
    (slope : advance ≤ 16*elapsed+128) : advance < 16384 := by omega

theorem c6_retire_budget (advance : ℕ) (ok : advance < 13312) :
    0 < 13312-advance ∧ advance + (13312-advance) = 13312 := by omega

theorem c6_report_bound :
    4*64+2*1024 = 2304 ∧ 2304*13440 < 4294967295 ∧
    1024*900*16 < 4294967295 := by decide

#print axioms c6_bank_separation
#print axioms c6_retire_split
#print axioms c6_single_wrap
#print axioms c6_stream_step
#print axioms c6_search_injective
#print axioms c6_no_hidden_lap
#print axioms c6_retire_budget
#print axioms c6_report_bound

theorem c6_packed_sum (lo hi : ℕ) (a : lo ≤ 1024*1023) (b : hi ≤ 1024*1023) :
    lo + hi*1024 < 4294967296 ∧ (lo + hi*1024 - lo) / 1024 = hi := by omega

theorem c6_block_step (n count pending blocks : ℕ)
    (a : n = 1024*blocks+pending) :
    n+count = 1024*(blocks+(pending+count)/1024) + (pending+count)%1024 := by omega

theorem c6_block_capacity (pending count : ℕ) (a : pending < 1024) (b : count ≤ 13440) :
    (pending+count)/1024 ≤ 14 ∧ (pending+count)%1024 < 1024 := by omega

#print axioms c6_packed_sum
#print axioms c6_block_step
#print axioms c6_block_capacity

/- LP relay invariants are conditional on single producer/consumer ownership
   and the publication order. The hardware memory model is outside this proof. -/
theorem relay_slot_bounds (slot k : ℕ) (hs : slot < 4) (hk : k < 14) :
    2*k+1 < 28 ∧ 52 + 120*slot + 8 + 8*k + 8 ≤ 532 ∧
    0x50003100 + 52 + 120*slot + 8 + 8*k + 8 ≤ 0x50004000 := by omega

theorem relay_no_alias (read write old : ℕ)
    (hr : read ≤ old) (ho : old < write) (hw : write < read+4) :
    old%4 ≠ write%4 := by omega

theorem relay_capacity (read write : ℕ)
    (hr : read ≤ write) (hw : write < read+4) :
    0 < write+1-read ∧ write+1-read ≤ 4 := by omega

theorem relay_pairs (count phase : ℕ)
    (hc : 13312 ≤ count ∧ count ≤ 13440) (hp : phase < 1024) :
    13 ≤ (phase+count)/1024 ∧ (phase+count)/1024 ≤ 14 := by omega

theorem relay_pause (offered slots queued lost : ℕ)
    (ho : offered = 268-257+1) (hs : slots = 4) (hq : queued = min slots offered)
    (hl : queued+lost = offered) : queued = 4 ∧ lost = 8 := by
  subst offered slots queued
  omega

theorem relay_lost_pairs (lost words phase : ℕ)
    (hw : 8*13312 ≤ words ∧ words ≤ 8*13440)
    (hp : phase < 1024) (hl : lost = (phase+words)/1024) :
    104 ≤ lost ∧ lost ≤ 105 := by omega

theorem relay_recovery (last first lost resumed : ℕ)
    (hl : first = last+1) (hm : resumed = first+lost) :
    resumed-last-1 = lost ∧ last < resumed := by omega

theorem relay_totals (n read lost : ℕ) (a : n = read+lost)
    (b : n = 1024) (c : lost = 8) : read = 1016 := by omega

theorem relay_synthetic : 13329*8 = 104*1024+136 ∧ 104*6 = 624 ∧
    (4*64+4*1024)*14 + 624 < 100000 := by decide

theorem relay_sum_range (word : ℤ) (bound : -512 ≤ word ∧ word ≤ 511) :
    -524288 ≤ word*1024 ∧ word*1024 ≤ 523264 := by omega

#print axioms relay_slot_bounds
#print axioms relay_no_alias
#print axioms relay_capacity
#print axioms relay_pairs
#print axioms relay_pause
#print axioms relay_lost_pairs
#print axioms relay_recovery
#print axioms relay_totals
#print axioms relay_synthetic
#print axioms relay_sum_range

/- C6 integer FIR and last-slot receipt. Amplitude specifications are
   evaluated separately on the exact integer coefficients. -/
theorem fir29_dc :
    1996 + 2 * (1780+1227+569+45-219-242-138-26+34+40+22+6 : ℤ) = 8192 ∧
    1996 + 2 * (1780+1227+569+45+219+242+138+26+34+40+22+6 : ℤ) = 10692 := by decide

theorem fir29_group (count : ℕ) (h : count ≤ 256) :
    count*1023*1025 < 4294967296 ∧ count*512 ≤ 131072 := by omega

theorem fir29_mac (x : ℤ) (h : -131072*10692 ≤ x ∧ x ≤ 131072*10692) :
    -2147483648 < x - 1024 ∧ x + 1024 < 2147483647 ∧
    -684288 ≤ (x+1024)/2048 ∧ (x+1024)/2048 ≤ 684288 := by omega

theorem fir29_round (x : ℤ) :
    let y := if x < 0 then (x+1023)/2048 else (x+1024)/2048;
    -1024 ≤ x-2048*y ∧ x-2048*y ≤ 1024 := by
  dsimp
  split <;> omega

theorem fir29_phase (n : ℕ) :
    256*((n/256)%4)+n%256 = n%1024 ∧ (n/256)/4 = n/1024 := by omega

theorem fir29_symmetric (j : ℕ) (h : j < 6400) :
    (6399-j)/256 + j/256 = 24 ∧ (6399-j)+j = 6399 := by omega

theorem fir29_warmup (n : ℕ) : 6400 ≤ (n+1)*1024 ↔ 6 ≤ n := by omega

theorem fir29_mirror (head k : ℕ) (a : head < 25) (b : k < 25) :
    head+k < 50 ∧ head+25 < 50 ∧ (head+25)%25 = head := by omega

theorem fir29_bias (x : ℤ) (hx : -684288 ≤ x ∧ x ≤ 684288) :
    0 ≤ x+684288 ∧ x+684288 ≤ 1368576 ∧ x+684288-684288 = x := by omega

theorem fir29_prefix (n i : ℕ) (a : 13 ≤ n ∧ n ≤ 14) (b : i < 8) :
    n-8+i < n ∧ 2*n-16+2*i+1 < 28 ∧ n-8+8 = n := by omega

theorem fir29_tail (base total i : ℕ) (a : 8 ≤ total) (b : i < 8) :
    base+total-8+i+1 ≤ base+total ∧ base < base+total-8+i+1 := by omega

theorem fir29_slots : 13*4 + 4*120 + 4 = 536 ∧
    0x50003100 + 536 ≤ 0x50004000 ∧ 14*8 = 112 := by decide

#print axioms fir29_dc
#print axioms fir29_group
#print axioms fir29_mac
#print axioms fir29_round
#print axioms fir29_phase
#print axioms fir29_symmetric
#print axioms fir29_warmup
#print axioms fir29_mirror
#print axioms fir29_bias
#print axioms fir29_prefix
#print axioms fir29_tail
#print axioms fir29_slots

/- C6 128-word FIR, four-slot retirement and two-sided recovery windows.
   Assumes bounded input words and an unwrapped sequence counter. -/
theorem fir30_dc :
    1994 + 2 * (1937+1777+1529+1223+892+567+277+45-120-217-252-238-194-135-74-23+14+35+42+40+31+21+12+6 : ℤ) = 16384 ∧
    1994 + 2 * (1937+1777+1529+1223+892+567+277+45+120+217+252+238+194+135+74+23+14+35+42+40+31+21+12+6 : ℤ) = 21396 ∧
    (128 * 16384 : ℤ) = 1024 * 2048 := by decide

theorem fir30_group (count : ℕ) (h : count ≤ 128) :
    count*1023*1025 < 4294967296 ∧ count*512 ≤ 65536 := by omega

theorem fir30_mac (x : ℤ) (h : -65536*21396 ≤ x ∧ x ≤ 65536*21396) :
    let y := if x < 0 then (x+1023)/2048 else (x+1024)/2048;
    -2147483648 < x-1024 ∧ x+1024 < 2147483647 ∧ -684672 ≤ y ∧ y ≤ 684672 := by
  dsimp
  split <;> omega

theorem fir30_phase (n : ℕ) :
    128*((n/128)%8)+n%128 = n%1024 ∧ (n/128)/8 = n/1024 := by omega

theorem fir30_symmetric (j : ℕ) (h : j < 6272) :
    (6271-j)/128 + j/128 = 48 ∧ (6271-j)+j = 6271 := by omega

theorem fir30_warmup (n : ℕ) : 6272 ≤ (n+1)*1024 ↔ 6 ≤ n := by omega

theorem fir30_mirror (head k : ℕ) (a : head < 49) (b : k < 49) :
    head+k < 98 ∧ head+49 < 98 ∧ (head+49)%49 = head := by omega

theorem fir30_bias (x : ℤ) (hx : -684672 ≤ x ∧ x ≤ 684672) :
    0 ≤ x+684672 ∧ x+684672 ≤ 1369344 ∧ x+684672-684672 = x := by omega

theorem window30_slot (tail i : ℕ) (a : 4 ≤ tail) (b : i < 4) :
    (tail+i)%4 = (tail-4+i)%4 ∧ tail-4+i < tail := by omega

theorem window30_wire (len i : ℕ) (a : 13 ≤ len ∧ len ≤ 14) (b : i < 2*len) :
    (6+i)/17 < 2 ∧ (6+i)%17 < 17 ∧ ((6+i)/17)*17 + (6+i)%17 = 6+i := by omega

theorem window30_rows (win batch side : ℕ) (a : win < 16) (b : batch < 4)
    (c : side < 2) :
    48 ≤ 48+win*8+batch*2+side ∧ 48+win*8+batch*2+side < 176 := by omega

theorem window30_two (phase words : ℕ) (a : phase < 1024)
    (b : 2*13312 ≤ words ∧ words ≤ 2*13440) :
    26 ≤ (phase+words)/1024 ∧ (phase+words)/1024 ≤ 27 := by omega

theorem window30_four (phase words : ℕ) (a : phase < 1024)
    (b : 4*13312 ≤ words ∧ words ≤ 4*13440) :
    52 ≤ (phase+words)/1024 ∧ (phase+words)/1024 ≤ 53 := by omega

theorem window30_recovery (base first resume pre post lost : ℕ)
    (a : resume = first + lost) (b : 26 ≤ pre ∧ pre ≤ 27)
    (c : 26 ≤ post ∧ post ≤ 27) (d : first > pre) :
    base+resume+post - (base+first-pre) = pre+post+lost ∧
    52 ≤ pre+post ∧ pre+post ≤ 54 := by omega

theorem window30_layout : 4*(13+8*(5+28)) = 1108 ∧
    0x50003100 + 1108 = 0x50003554 ∧ 0x50003554 ≤ 0x50004000 := by decide

#print axioms fir30_dc
#print axioms fir30_group
#print axioms fir30_mac
#print axioms fir30_phase
#print axioms fir30_symmetric
#print axioms fir30_warmup
#print axioms fir30_mirror
#print axioms fir30_bias
#print axioms window30_slot
#print axioms window30_wire
#print axioms window30_rows
#print axioms window30_two
#print axioms window30_four
#print axioms window30_recovery
#print axioms window30_layout

/- v31. Bounds on the aggregate model, independent of device physics. -/
theorem domain31_slide (first middle next : ℤ) :
    (first + middle + next) - first = middle + next := by omega

theorem domain31_energy (x y u v body : ℤ) :
    (x*x + y*y + body + (u*u + v*v)) - (x*x + y*y) =
    body + (u*u + v*v) := by omega

theorem domain31_lengths (f : ℕ) (hf : f = 1024 ∨ f = 4096) :
    f + 1 = 1025 ∨ f + 1 = 4097 := by omega

theorem domain31_bank (f k : ℕ) (hf : f ≤ 4096) (hk : k ≤ 1024) :
    k + (f + 1) ≤ 8192 ∧ 320 + (f + 1) ≤ 8192 := by omega

theorem domain31_scaled (x : ℤ) (h : -512 * 4097 ≤ x ∧ x ≤ 511 * 4097) :
    -2147483648 ≤ x * 64 ∧ x * 64 ≤ 2147483647 ∧ x * 64 / 64 = x := by omega

theorem domain31_power (n total : ℕ) (h : n ≤ 4097) (he : total ≤ 524288 * n) :
    total + 4 ≤ 4294967295 := by omega

theorem domain31_trunc (e : ℕ) :
    8 * (e / 8) ≤ e ∧ e ≤ 8 * (e / 8) + 7 := by omega

theorem domain31_variance (e n : ℕ) :
    e * n ≤ 8 * (e / 8) * n + 7 * n := by
  rw [← Nat.add_mul]
  exact Nat.mul_le_mul_right n (domain31_trunc e).2

theorem domain31_nonzero_length (field : ℕ) :
    63 * (field + 1) * 64 ≠ 63 * field * 64 := by omega

theorem domain31_dc :
    7938 * 1025 / 8 = 1017056 ∧ 7938 * 4097 / 8 = 4065248 := by decide

theorem domain31_separation (n a b u v : ℤ) (hn : 0 < n)
    (hs : 16*n ≤ a-b) (hu : 2*(a-u) ≤ n) (hv : 2*(v-b) ≤ n) :
    0 < u-v ∧ 15*n ≤ u-v := by omega

theorem domain31_gate (g : ℕ) :
    (g % 2 = 0 ∧ g / 2 = 0) ↔ g = 0 := by omega

theorem domain31_reverse (g : ℕ) (h : g < 4) :
    3 - (3 - g) = g ∧ g + (3 - g) = 3 := by omega

theorem domain31_layout (p q i j : ℕ) (hi : i < 48) (hj : j < 48)
    (h : 3*(48*p+i) = 3*(48*q+j)) : p = q ∧ i = j := by omega

theorem domain31_overlap (delay short long writer : ℕ)
    (hd : delay ≤ 10) (hs : short ≤ 16) (hl : 49 ≤ long ∧ long ≤ 55)
    (hw : 102 ≤ writer) :
    delay + short < delay + long ∧ delay + long < writer := by omega

#print axioms domain31_slide
#print axioms domain31_energy
#print axioms domain31_lengths
#print axioms domain31_bank
#print axioms domain31_scaled
#print axioms domain31_power
#print axioms domain31_trunc
#print axioms domain31_variance
#print axioms domain31_nonzero_length
#print axioms domain31_dc
#print axioms domain31_separation
#print axioms domain31_gate
#print axioms domain31_reverse
#print axioms domain31_layout
#print axioms domain31_overlap

theorem domain31_code_energy (t : ℤ) (lo : -512 ≤ t) (hi : t ≤ 511) :
    t*t ≤ 511*512 - t := by
  have h := Int.mul_nonneg (show 0 ≤ t + 512 by omega) (show 0 ≤ 511 - t by omega)
  rw [Int.add_mul, Int.mul_sub, Int.mul_sub] at h
  omega

theorem domain31_extend (x y a b e n : ℤ)
    (hx : -512 ≤ x ∧ x ≤ 511) (hy : -512 ≤ y ∧ y ≤ 511)
    (he : e ≤ 2*511*512*n - a - b) :
    e + x*x + y*y ≤ 2*511*512*(n+1) - (a+x) - (b+y) := by
  have := domain31_code_energy x hx.1 hx.2
  have := domain31_code_energy y hy.1 hy.2
  omega

#print axioms domain31_code_energy
#print axioms domain31_extend

/- v32. 802.11 non-QoS MPDU buffers and sequence space.
   These propositions do not model the radio, CRC or a wireless association. -/
theorem wifi32_raw (n : ℕ) : 24 + n ≤ 1500 ↔ n ≤ 1476 := by omega

theorem wifi32_rx (n : ℕ) (lo : 28 ≤ n) (hi : n ≤ 1504) :
    24 ≤ n - 4 ∧ n - 4 ≤ 1500 ∧ 24 + (n - 4 - 24) + 4 = n := by omega

theorem wifi32_capacity (n : ℕ) (h : n ≤ 1476) :
    2 + (24 + n) + 4 ≤ 1506 := by omega

theorem wifi32_sequence (s : ℕ) (h : s < 4096) :
    (s * 16) / 16 = s ∧ (s * 16) % 16 = 0 ∧ s * 16 < 65536 := by omega

theorem wifi32_advance (s : ℕ) (h : s < 4096) :
    (s + 1) % 4096 < 4096 ∧ ((s + 1) % 4096 = 0 ↔ s = 4095) := by omega

theorem wifi32_rejected (s : ℕ) (ok : Bool) (h : ok = false) :
    (if ok then (s + 1) % 4096 else s) = s := by simp [h]

theorem wifi32_receive_limit (used n need : ℕ)
    (a : used ≤ need) (b : n ≤ need - used) (c : need ≤ 1506) :
    used + n ≤ need ∧ used + n ≤ 1506 := by omega

theorem wifi32_fixture :
    8 * (24 + 32 + 59 + 60 + 61 + 124 + 512 + 1500) = 18976 := by decide

#print axioms wifi32_raw
#print axioms wifi32_rx
#print axioms wifi32_capacity
#print axioms wifi32_sequence
#print axioms wifi32_advance
#print axioms wifi32_rejected
#print axioms wifi32_receive_limit
#print axioms wifi32_fixture

/- v33. Two fixed C6 receive queues. These statements concern offsets,
   capacities and observations, not silicon behaviour or RF reception. -/
theorem mac33_reserve (bank : ℕ) (h : bank < 2) :
    131072 * bank + 131072 ≤ 262144 := by omega

theorem mac33_descriptor (i : ℕ) (h : i < 2) :
    (256 + 32*i) % 4 = 0 ∧ 256 + 32*i + 12 ≤ 4096 := by omega

theorem mac33_buffer (i : ℕ) (h : i < 2) :
    (4096 + 20480*i) % 4 = 0 ∧ 4096 + 20480*i + 1700 ≤ 131072 := by omega

theorem mac33_disjoint (i j : ℕ) (h : i < j) :
    4096 + 20480*i + 1700 ≤ 4096 + 20480*j := by omega

theorem mac33_pointer (bank : ℕ) (h : bank < 2) :
    (0x40820000 + 131072*bank + 256) % 1048576 = 0x20100 + 131072*bank := by omega

theorem mac33_control :
    0x81a906a4 % 16384 = 1700 ∧ (0x81a906a4 / 16384) % 16384 = 1700 ∧
    0x81a906a4 / 1073741824 = 2 := by decide

theorem mac33_payload (n extra : ℕ) (lo : 28 ≤ n) (hi : extra + 92 + n ≤ 1700) :
    24 ≤ n - 4 ∧ 84 + extra + 8 + (n - 4) + 4 ≤ 1700 := by omega

theorem mac33_time (a b : ℕ) (ha : 250000 ≤ a ∧ a ≤ 250100)
    (hb : 250000 ≤ b ∧ b ≤ 250100) :
    500000 ≤ a + b ∧ a + b ≤ 500200 := by omega

#print axioms mac33_reserve
#print axioms mac33_descriptor
#print axioms mac33_buffer
#print axioms mac33_disjoint
#print axioms mac33_pointer
#print axioms mac33_control
#print axioms mac33_payload
#print axioms mac33_time

/- v34. Receiver controls and beacon parser model only. -/
theorem front34_gate :
    103153853 % 512 = 189 ∧ 103153853 / 2 % 2 = 0 ∧
    103153853 / 512 % 512 = 256 ∧ 103153853 / 262144 = 393 := by decide

theorem front34_packing (a b : ℕ) (ha : a < 512) (hb : b < 512) :
    189 + 512*a + 262144*b < 2^27 ∧
    (189 + 512*a + 262144*b) / 512 % 512 = a ∧
    (189 + 512*a + 262144*b) / 262144 = b := by omega

theorem front34_banks (i : ℕ) (h : i < 4) :
    (i = 0 ∧ i % 2 = 0) ∨ (i = 1 ∧ i % 2 = 1) ∨
    (i = 2 ∧ i % 2 = 0) ∨ (i = 3 ∧ i % 2 = 1) := by omega

theorem front34_sample (i : ℕ) :
    500 + 1000*i < 250000 ↔ i < 250 := by omega

theorem front34_dwell (off onTime : ℕ) (a : 500000 ≤ off ∧ off ≤ 500200)
    (b : 500000 ≤ onTime ∧ onTime ≤ 500200) :
    1000000 ≤ off + onTime ∧ off + onTime ≤ 1000400 ∧
    off ≤ onTime + 200 ∧ onTime ≤ off + 200 := by omega

theorem front34_tags (remaining len : ℕ) (ok : 2 + len ≤ remaining) :
    remaining - (2 + len) < remaining ∧ remaining - (2 + len) + 2 + len = remaining := by omega

theorem front34_beacon (n ssid rates : ℕ) (a : ssid ≤ 32) (b : 1 ≤ rates ∧ rates ≤ 8)
    (c : 36 + (2 + ssid) + (2 + rates) + 4 ≤ n) :
    45 ≤ n ∧ 41 ≤ n - 4 ∧ 36 + (2 + ssid) + (2 + rates) ≤ 80 := by omega

#print axioms front34_gate
#print axioms front34_packing
#print axioms front34_banks
#print axioms front34_sample
#print axioms front34_dwell
#print axioms front34_tags
#print axioms front34_beacon

/- v35. Nominal synthesizer model, no assertion about physical frequency or lock. -/
theorem synth35_target :
    (37 * 65536 + 30) / 60 = (0x9dde : ℕ) ∧
    2400000000 + (40414 * 60000000 + 32768) / 65536 = (2437000122 : ℕ) := by decide

theorem synth35_nearest (word : ℕ) (other : word ≠ 40414) :
    60000000 * word + 8000000 < 37000000 * 65536 ∨
    37000000 * 65536 + 8000000 < 60000000 * word := by omega

theorem synth35_error :
    40414 * 60000000 = (37000000 * 65536 + 8000000 : ℕ) ∧
    122 * 65536 < (8000000 : ℕ) ∧ 8000000 < (123 * 65536 : ℕ) := by decide

theorem synth35_bounds (word : ℕ) (h : word < 65536) :
    word * 60000000 + 32768 < 2^64 ∧
    2400000000 + (word * 60000000 + 32768) / 65536 < 2^32 := by omega

theorem synth35_roundtrip (word : ℕ) (h : word < 65536) :
    (0x08000007 + 256 * word) / 256 % 65536 = word ∧
    (0x08000007 + 256 * word) / 16777216 = 8 ∧
    (0x08000007 + 256 * word) % 256 = 7 := by omega

theorem synth35_monotone (a b : ℕ) (h : a < b) :
    (a * 60000000 + 32768) / 65536 < (b * 60000000 + 32768) / 65536 := by omega

theorem synth35_pmu (s : ℕ) (h : s = 32 ∨ s = 42) :
    s % 2 = 0 ∧ s / 32 = 1 ∧ s / 16 % 2 = 0 := by omega

theorem synth35_index (i j : ℕ) (hi : i = 1 ∨ i = 2) (hj : j = 1 ∨ j = 2) :
    2 * (i - 1) + j - 1 < 4 := by omega

#print axioms synth35_target
#print axioms synth35_nearest
#print axioms synth35_error
#print axioms synth35_bounds
#print axioms synth35_roundtrip
#print axioms synth35_monotone
#print axioms synth35_pmu
#print axioms synth35_index

theorem synth35_nrx :
    (80 * 2^23 : ℕ) / 2437 = 275374 ∧
    275374 * 2437 ≤ (80 * 2^23 : ℕ) ∧ (80 * 2^23 : ℕ) < 275375 * 2437 := by decide

theorem synth35_nrx_upper (upper : ℕ) (h : upper < 8) :
    (upper * 2^29 + 23 * 2^24 + 275374) / 2^29 = upper ∧
    (upper * 2^29 + 23 * 2^24 + 275374) % 2^24 = 275374 ∧
    upper * 2^29 + 23 * 2^24 + 275374 < 2^32 := by omega

#print axioms synth35_nrx
#print axioms synth35_nrx_upper

-- C6 gain response. Finite index and report bounds, not analog gain or PLL lock.
theorem gain36_steps (s : ℕ) (h : s < 158) :
    (if s < 79 then s else 157 - s) < 79 := by split <;> omega

theorem gain36_pair (s : ℕ) (h : s < 79) :
    79 ≤ 157 - s ∧ 157 - s < 158 ∧ 157 - (157 - s) = s := by omega

theorem gain36_reverse (i : ℕ) (h : i < 79) :
    78 - i < 79 ∧ 78 - (78 - i) = i := by omega

theorem gain36_chunks (i : ℕ) (h : i < 79) :
    i / 20 < 4 ∧ i % 20 < 20 ∧ 20 * (i / 20) + i % 20 = i ∧
    (i / 20 = 3 → i % 20 < 19) ∧ 73 + i < 152 := by omega

theorem gain36_fields (a b : ℕ) (ha : a < 512) (hb : b < 512) :
    512 * a + b < 262144 ∧ (512 * a + b) / 512 = a ∧ (512 * a + b) % 512 = b := by omega

theorem gain36_control (i low : ℕ) (hi : i < 79) (hl : low < 8388608) :
    (16777216 * i + 8388608 + low) / 16777216 = i ∧
    (16777216 * i + 8388608 + low) % 8388608 = low ∧
    16777216 * i + 8388608 + low < 4294967296 := by omega

theorem gain36_times (s : ℕ) (h : s < 250) :
    s % 25 = 12 ↔ ∃ k : ℕ, k < 10 ∧ s = 25 * k + 12 := by
  constructor
  · intro ht
    exact ⟨s / 25, by omega, by omega⟩
  · rintro ⟨k, _, hk⟩
    omega

theorem gain36_bucket (raw : ℕ) : 156 + raw / 4 % 4 < 160 := by omega

#print axioms gain36_steps
#print axioms gain36_pair
#print axioms gain36_reverse
#print axioms gain36_chunks
#print axioms gain36_fields
#print axioms gain36_control
#print axioms gain36_times
#print axioms gain36_bucket

-- The 0.0.37 experiment only addresses slots with both candidate write strobes low.
theorem bank37_address (i : ℕ) (h : i < 64) :
    2047 + 2048 * i < 131072 ∧ (2047 + 2048 * i) / 2048 = i ∧
    (2047 + 2048 * i) % 2048 = 2047 := by omega

theorem bank37_no_command (i : ℕ) (h : i < 64) :
    (2047 + 2048 * i) / 131072 % 2 = 0 ∧
    (2047 + 2048 * i) / 524288 % 2 = 0 := by omega

theorem bank37_boundary : (2047 + 2048 * 64 : ℕ) / 131072 % 2 = 1 := by decide

theorem bank37_reverse (i : ℕ) (h : i < 64) :
    63 - i < 64 ∧ 63 - (63 - i) = i := by omega

theorem bank37_latch (hi lo : ℕ) (hh : hi < 131072) (hl : lo < 256) :
    (32768 * hi + 256 * 79 + lo) / 32768 = hi ∧
    (32768 * hi + 256 * 79 + lo) / 256 % 128 = 79 ∧
    32768 * hi + 256 * 79 + lo < 4294967296 := by omega

theorem bank37_upper (hi lo : ℕ) (hh : hi < 128) (hl : lo < 262144) :
    (33554432 * hi + 262144 * 78 + lo) / 33554432 = hi ∧
    (33554432 * hi + 262144 * 78 + lo) / 262144 % 128 = 78 ∧
    33554432 * hi + 262144 * 78 + lo < 4294967296 := by omega

theorem bank37_lower (hi lo : ℕ) (hh : hi < 8388608) (hl : lo < 4) :
    (512 * hi + 4 * 78 + lo) / 512 = hi ∧
    (512 * hi + 4 * 78 + lo) / 4 % 128 = 78 ∧
    512 * hi + 4 * 78 + lo < 4294967296 := by omega

theorem bank37_fe (hi lo : ℕ) (hh : hi < 1048576) (hl : lo < 16) :
    (4096 * hi + 16 * 79 + lo) / 4096 = hi ∧
    (4096 * hi + 16 * 79 + lo) / 16 % 256 = 79 ∧
    4096 * hi + 16 * 79 + lo < 4294967296 := by omega

#print axioms bank37_address
#print axioms bank37_no_command
#print axioms bank37_boundary
#print axioms bank37_reverse
#print axioms bank37_latch
#print axioms bank37_upper
#print axioms bank37_lower
#print axioms bank37_fe

-- 0.0.38. The t=50,125,200 ms intervals are disjoint and inside 250 ms.
theorem ref38_inside (j t : ℕ) (hj : j < 3) (lo : 50000 + 75000 * j ≤ t)
    (hi : t < 65000 + 75000 * j) : 50000 ≤ t ∧ t < 250000 := by omega

theorem ref38_order (i j a b : ℕ) (h : i < j)
    (ha : a < 65000 + 75000 * i) (hb : 50000 + 75000 * j ≤ b) :
    a + 60000 < b := by omega

theorem ref38_slot (j k : ℕ) (hj : j < 3) (hk : k < 11) :
    54 ≤ 54 + 11 * j + k ∧ 54 + 11 * j + k < 87 := by omega

theorem ref38_unique (i j a b : ℕ) (ha : a < 11) (hb : b < 11)
    (h : 54 + 11 * i + a = 54 + 11 * j + b) :
    i = j ∧ a = b := by omega

theorem ref38_commands (k : ℕ) (h : k < 8) :
    k / 4 + 1 ≤ 2 ∧ k % 4 < 4 ∧ 4 * (k / 4) + k % 4 = k := by omega

theorem ref38_queue (ready en next last : ℕ) (hr : ready < 4)
    (he : en < 2) (hn : next < 2) (hl : last < 2) :
    let word := ready + 4 * en + 8 * next + 16 * last
    word < 32 ∧ word % 4 = ready ∧ word / 4 % 2 = en ∧
    word / 8 % 2 = next ∧ word / 16 = last := by
  dsimp
  omega

theorem ref38_sector (n : ℕ) (h : n ≤ 4194304) :
    n ≤ ((n + 4095) / 4096) * 4096 ∧ ((n + 4095) / 4096) * 4096 ≤ 4194304 ∧
    ((n + 4095) / 4096) * 4096 < n + 4096 := by omega

theorem ref38_restore {α : Type} (a b : Fin 4194304 → α) (h : ∀ i, a i = b i) :
    a = b := funext h

#print axioms ref38_inside
#print axioms ref38_order
#print axioms ref38_slot
#print axioms ref38_unique
#print axioms ref38_commands
#print axioms ref38_queue
#print axioms ref38_sector
#print axioms ref38_restore

-- Six fixed profiles, two powered windows per boot, 12 words per report.
theorem cold39_profiles (b i : ℕ) (hb : b < 3) (hi : i < 2) :
    2*b+i < 6 ∧ (2*b+i)/2 = b ∧ (2*b+i)%2 = i := by omega

theorem cold39_unique (b c i j : ℕ) (hi : i < 2) (hj : j < 2)
    (h : 2*b+i = 2*c+j) : b=c ∧ i=j := by omega

theorem cold39_commands (k : ℕ) (lo : 119 ≤ k) (hi : k ≤ 122) :
    k - 119 < 4 ∧ 119 + (k - 119) = k ∧ 118 < k := by omega

theorem cold39_row (i : ℕ) (h : i < 12) :
    87 < 88+i ∧ 88+i < 100 := by omega

-- Projection of the force word. The two named bits are the only differences.
theorem cold39_force :
    (131071 : ℕ) - 2^15 = 98303 ∧ 98303 - 2^9 = 97791 ∧
    97791 + 2^9 + 2^15 = 131071 := by decide

theorem cold39_bias (v : ℤ) (lo : -128 ≤ v) (hi : v ≤ 127) :
    0 ≤ v+128 ∧ v+128 < 256 ∧ v+128-128=v := by omega

theorem cold39_polls (ok bad : ℕ) (h : ok+bad = 250) (a : ok = 250) :
    bad = 0 := by omega

theorem cold39_no_fcs (returned data beacon channel : ℕ)
    (h : data+beacon ≤ returned) (c : channel ≤ beacon) (z : returned = 0) :
    data=0 ∧ beacon=0 ∧ channel=0 := by omega

#print axioms cold39_profiles
#print axioms cold39_unique
#print axioms cold39_commands
#print axioms cold39_row
#print axioms cold39_force
#print axioms cold39_bias
#print axioms cold39_polls
#print axioms cold39_no_fcs

-- 0.0.40. Bounds on the two timer schedules and the fixed gain scan.
theorem meter40_deadline (j t : ℕ) (hj : j < 3)
    (h : t < 20100 + 80000*j) :
    t + 65000 < 250000 ∧ t + 65000 < 20000 + 80000*(j+1) := by omega

theorem meter40_period (u f : ℕ) (hu : u = 1000 ∨ u = 15000)
    (hf : f = 1 ∨ f = 4) : 0 < 80*(u*f) ∧ 80*(u*f) < 134217728 := by
  rcases hf with rfl | rfl <;> omega

theorem meter40_order (u short long : ℕ) (hu : 1000 ≤ u)
    (hs : short ≤ u+20) (hl : 4*u ≤ long+20) : short+2900 < long := by omega

theorem meter40_no_stale (rise : ℕ) (h : 1000 ≤ rise+20) : 0 < rise := by omega

theorem meter40_slot (i j : ℕ) (hi : i < 3) (hj : j < 12) :
    116 ≤ 116+12*i+j ∧ 116+12*i+j < 152 := by omega

theorem meter40_index (k : ℕ) (h : k < 79) :
    k/16 < 5 ∧ k%16 < 16 ∧ 16*(k/16)+k%16=k ∧ 152+k < 231 := by omega

theorem meter40_reverse (k : ℕ) (lo : 79 ≤ k) (hi : k < 158) :
    157-k < 79 ∧ 157-(157-k)=k := by omega

theorem meter40_record (i j : ℕ) (hi : i < 2) (hj : j < 5) :
    16+5*i+j < 26 ∧ (5*i+j)/5=i ∧ (5*i+j)%5=j := by omega

theorem meter40_projection (a b : ℕ) (ha : a < 262144)
    (h : a/512=b/512) (l : a%512=b%512) :
    a=b ∧ a/512<512 ∧ b/512<512 := by omega

#print axioms meter40_deadline
#print axioms meter40_period
#print axioms meter40_order
#print axioms meter40_no_stale
#print axioms meter40_slot
#print axioms meter40_index
#print axioms meter40_reverse
#print axioms meter40_record
#print axioms meter40_projection

theorem rx41_schedule (i : ℕ) (h : i < 7500) :
    32 ≤ (i+1)*32 ∧ (i+1)*32 ≤ 240000 ∧ (i+1)*32 + 10000 ≤ 250000 := by omega

theorem rx41_order (i j : ℕ) (hi : i < 4) (hj : j < 5) :
    5*i+j < 20 ∧ 231+j < 236 ∧ (5*i+j)/5=i ∧ (5*i+j)%5=j := by omega

theorem rx41_chip (i j p : ℕ) (hi : i < 576) (hj : j < 11) (hp : p < 11) :
    p+11*i+j < 6346 ∧ (11*i+j)/88=i/8 ∧ (11*i+j)/11=i := by omega

theorem rx41_phase (p i j n : ℕ) (hp : p < 11) (hi : i < 32) (hj : j < 11)
    (hn : 192*11 ≤ n) : p+11*i+j < n := by omega

theorem rx41_dot (a b : ℤ) (ha : -1982464 ≤ a ∧ a ≤ 1982464)
    (hb : -1982464 ≤ b ∧ b ≤ 1982464) :
    -3964928 ≤ a+b ∧ a+b ≤ 3964928 := by omega

theorem rx41_accumulate (k s x : ℕ) (hk : k < 32)
    (hs : s ≤ k*3964928) (hx : x ≤ 3964928) :
    s+x ≤ (k+1)*3964928 ∧ s+x < 2147483648 := by omega

theorem rx41_duration (d : ℕ) (h : d%8=0) (lo : 28 ≤ d/8) (hi : d/8 ≤ 1504) :
    8*(d/8)=d ∧ 24 ≤ d/8-4 ∧ d/8-4 ≤ 1500 ∧ d ≤ 12032 := by omega

theorem rx41_history (i : ℕ) (h : 8 ≤ i) :
    1 ≤ i-7 ∧ i-7 < i-4 ∧ i-4 < i := by omega

theorem rx41_fcs (n j : ℕ) (lo : 28 ≤ n) (hi : n ≤ 1504) (hj : j < 4) :
    24 ≤ n-4+j ∧ n-4+j < n ∧ n-4+j < 1504 := by omega

#print axioms rx41_schedule
#print axioms rx41_order
#print axioms rx41_chip
#print axioms rx41_phase
#print axioms rx41_dot
#print axioms rx41_accumulate
#print axioms rx41_duration
#print axioms rx41_history
#print axioms rx41_fcs

theorem tap42_bank (j : ℕ) (hj : j < 16384) :
    32768 ≤ 32768+j ∧ 32768+j < 49152 ∧ 4*(32768+j)+3 < 262144 := by omega

theorem tap42_fields (i j : ℕ) (hi : i < 72) (hj : j < 22) :
    i/18 < 4 ∧ 236+22*(i%18)+j < 632 ∧ 18*(i/18)+i%18=i := by omega

theorem tap42_delta (p q : ℕ) (hp : p < 16384) (hq : q < 16384) :
    114689 ≤ 8*16384+q-p ∧ 8*16384+q-p ≤ 147455 := by omega

theorem tap42_gap (dt rate : ℕ) (ht : dt ≤ 10) (hr : rate ≤ 80) :
    rate*(dt+1) < 16384 := by
  have h : rate*(dt+1) ≤ 80*11 := Nat.mul_le_mul hr (Nat.succ_le_succ ht)
  exact Nat.lt_of_le_of_lt h (by decide)

theorem tap42_period (k j : ℕ) (hk : 0 < k ∧ k ≤ 256) (hj : j < 16384-k) :
    j < j+k ∧ j+k < 16384 ∧ 2*k ≤ 512 := by omega

theorem burst42_envelope (i : ℕ) (h : i ≤ 512) :
    i+3 < 576 ∧ i+576*16+8 ≤ 9736 := by omega

theorem burst42_phase (step phase : ℕ) (hs : 1520000 ≤ step ∧ step ≤ 7700000)
    (hp : 262144 ≤ phase ∧ phase ≤ 786432) :
    phase ≤ step/2 + 524288 ∧ step/2+524288-phase < 4194304 := by omega

theorem burst42_position (p n s : ℕ) (hp : p < 4194304) (hn : n ≤ 134464)
    (hs : s ≤ 7700000) :
    p+n*s < 2^64 ∧ (p+n*s)/1048576 < 1000000 := by
  have h := Nat.mul_le_mul hn hs
  omega

theorem burst42_frame (octets : ℕ) (h : octets ≤ 1504) :
    (192+8*octets)*11 ≤ 134464 := by omega

theorem burst42_clock (m : ℕ) (h : 16 ≤ m ∧ m ≤ 80) (d : ℕ)
    (hd : 999800 ≤ d ∧ d ≤ 1000200) :
    let t := (1048576*m*d+5500000)/11000000
    1520000 ≤ t ∧ t ≤ 7700000 := by
  have lo := Nat.mul_le_mul (Nat.mul_le_mul_left 1048576 h.1) hd.1
  have hi := Nat.mul_le_mul (Nat.mul_le_mul_left 1048576 h.2) hd.2
  dsimp
  omega

#print axioms tap42_bank
#print axioms tap42_fields
#print axioms tap42_delta
#print axioms tap42_gap
#print axioms tap42_period
#print axioms burst42_envelope
#print axioms burst42_phase
#print axioms burst42_position
#print axioms burst42_frame
#print axioms burst42_clock

theorem split43_fields (i j : ℕ) (hi : i < 72) (hj : j < 24) :
    i/18 < 4 ∧ 236+24*(i%18)+j < 668 ∧ 18*(i/18)+i%18=i := by omega

theorem split43_distinct (stage : ℕ) (h : 1 ≤ stage ∧ stage ≤ 3) :
    stage < 5 ∧ stage < 8 ∧ stage < 15 := by omega

theorem split43_ready (stage : ℕ) (h : 15 ≤ stage ∧ stage < 18) :
    stage = 15 ∨ stage = 16 ∨ stage = 17 := by omega

theorem search43_fraction (p step : ℕ) (hp : p < 1048576)
    (hs : 1520000 ≤ step ∧ step ≤ 7700000) :
    p+step < 2^32 ∧ 1 ≤ (p+step)/1048576 ∧ (p+step)/1048576 ≤ 8 ∧
    (p+step)%1048576 < 1048576 := by omega

theorem search43_carry (i p s : ℕ) :
    (i+(p+s)/1048576)*1048576+(p+s)%1048576 = i*1048576+p+s := by omega

theorem search43_score (k total score : ℕ) (hk : k < 8)
    (ht : total ≤ k*3964928) (hs : score ≤ 3964928) :
    total+score ≤ (k+1)*3964928 ∧ total+score < 2^31 := by omega

theorem search43_grid (n m : ℕ) (hn : n ≤ 8) (hm : 191 ≤ m ∧ m ≤ 12224) :
    n*m/9+1 ≤ m ∧ n*m/9*11+10 < 134464 := by
  have h : n*m ≤ 8*m := Nat.mul_le_mul_right m hn
  omega

theorem search43_axis (n m : ℕ) (hn : n < 9) (hm : m < 3) :
    n*3+m < 27 ∧ (n*3+m)/3=n ∧ (n*3+m)%3=m := by omega

theorem search43_order (i : ℕ) :
    i%2 < 2 ∧ 1-i%2 < 2 ∧ i%2 ≠ 1-i%2 := by omega

theorem search43_times (peak a b : ℕ) (h : peak < 1000000)
    (ha : a ≤ peak*12) (hb : b ≤ peak*4) : a+b < 2^32 := by omega

#print axioms split43_fields
#print axioms split43_distinct
#print axioms split43_ready
#print axioms search43_fraction
#print axioms search43_carry
#print axioms search43_score
#print axioms search43_grid
#print axioms search43_axis
#print axioms search43_order
#print axioms search43_times

theorem route44_fields (i : ℕ) (h : i < 68) :
    1+i/34 < 4 ∧ 668+i%34*28+28 ≤ 1620 ∧ 236+18*24 ≤ 668+i%34*28 := by omega

theorem route44_index (i : ℕ) (h : i < 68) :
    i/17 < 4 ∧ i%17 ≤ 16 ∧ i/17*17+i%17 = i := by omega

theorem route44_reverse (j : ℕ) (h : 1 ≤ j ∧ j ≤ 15) :
    j-1 = 15-(16-j) ∧ 15-j < 15 ∧ j-1 < 15 := by omega

theorem route44_rotation (k j : ℕ) (hk : k < 64) (hj : j < 64) :
    (j+k)%64 < 64 ∧ ((j+k)%64+64-k)%64 = j := by omega

theorem route44_center (s prod : ℤ) (hs : -4294967296 ≤ s ∧ s ≤ 4294967296)
    (hp : -70368744177664 ≤ prod ∧ prod ≤ 70368744177664) :
    -(2^63) < 16384*s-prod ∧ 16384*s-prod < 2^63 := by omega

theorem compact44_advance (p step : ℕ) (hp : p < 1048576) (hs : step ≤ 7700000) :
    p+11*step < 2^32 ∧ (p+11*step)/1048576 ≤ 81 := by omega

theorem compact44_carry (a b : ℕ) :
    a/1048576 + (a%1048576+b)/1048576 = (a+b)/1048576 ∧
    (a%1048576+b)%1048576 = (a+b)%1048576 := by omega

theorem compact44_last (n : ℕ) (h : n ≤ 1504) :
    (192+8*n)*11-1 < 134464 ∧ (192+8*n)*11-1+1 = (192+8*n)*11 := by omega

theorem compact44_fits (phase step len k : ℕ) :
    (phase+k*step)/1048576 < len ↔ phase+k*step < len*1048576 := by omega

theorem compact44_order (i : ℕ) :
    i%3 ≠ (i+1)%3 ∧ i%3 ≠ (i+2)%3 ∧ (i+1)%3 ≠ (i+2)%3 := by omega

#print axioms route44_fields
#print axioms route44_index
#print axioms route44_reverse
#print axioms route44_rotation
#print axioms route44_center
#print axioms compact44_advance
#print axioms compact44_carry
#print axioms compact44_last
#print axioms compact44_fits
#print axioms compact44_order

theorem path45_bounds (j : ℕ) (h : j < 34) :
    668+30*j+30 ≤ 1688 ∧ 1688+9 = (1697:ℕ) := by omega

theorem path45_bank (bank i : ℕ) (hb : bank = 0 ∨ bank = 2) (hi : i < 16384) :
    bank*16384+i < 65536 ∧ (bank*16384+i)/16384 = bank := by omega

theorem path45_half (a b : ℕ) (ha : a < 32) (hb : b < 32)
    (h : 2*a%64 = 2*b%64) : a=b := by omega

theorem path45_fifth (n : ℕ) : (13*(5*n%64))%64 = n%64 := by omega

theorem path45_shift (j k : ℕ) (hj : j < 64) (hk : k < 64) :
    k+5*j < 384 ∧ (k+5*j)%64 < 64 := by omega

theorem layer45_payload (n len extra : ℕ) (hn : n ≤ 1700) (h : 92+extra+len ≤ n)
    (hl : 28 ≤ len) : 92+extra+(len-4)+4 ≤ n ∧ extra ≤ 1580 := by omega

theorem layer45_edges (n edges : ℕ) (h : edges ≤ n) (hn : n < 7500) :
    edges+1 ≤ n+1 ∧ edges+1 ≤ 7500 := by omega

theorem cache45_window (x lo hi v : ℕ)
    (h1 : lo ≤ x ∧ x ≤ hi) (h2 : lo ≤ v ∧ v ≤ hi)
    (h3 : lo/1048576 = hi/1048576) : x/1048576 = v/1048576 := by omega

theorem cache45_offset (frac chip step : ℕ) (hf : frac < 1048576)
    (hc : chip ≤ 10) (hs : step ≤ 1526000) :
    (frac+chip*step)/1048576 < 16 := by
  have h : chip*step ≤ 10*1526000 := Nat.mul_le_mul hc hs
  omega

theorem cache45_carry (frac step : ℕ) (hf : frac < 1048576) (hs : step ≤ 1526000) :
    frac+step*11 < 2^32 ∧ (frac+step*11)/1048576 ≤ 17 := by omega

#print axioms path45_bounds
#print axioms path45_bank
#print axioms path45_half
#print axioms path45_fifth
#print axioms path45_shift
#print axioms layer45_payload
#print axioms layer45_edges
#print axioms cache45_window
#print axioms cache45_offset
#print axioms cache45_carry

theorem focus46_index (i : ℕ) (h : i < 56) :
    i/14 < 4 ∧ i%14 < 14 ∧ 1+i/28 < 4 ∧ i/14*14+i%14=i := by omega

theorem focus46_layout (j : ℕ) (h : j < 28) :
    668+32*j+32 ≤ 1564 ∧ 1564+14+9 = (1587:ℕ) := by omega

theorem focus46_gap (a b c n : ℕ) (h : 1 ≤ a ∧ a < b ∧ b ≤ c ∧ c < 16384)
    (hn : 2 ≤ n ∧ n-2 ≤ c-b) : n ≤ 16383 ∧ b-a < 16383 := by omega

theorem focus46_rebound (a b c : ℤ)
    (h : c-a ≤ 2 ∧ a-c ≤ 2) (h1 : b-a > 8 ∨ a-b > 8) :
    (b-a > 8 ∧ b-c > 6) ∨ (a-b > 8 ∧ c-b > 6) := by omega

theorem release46_bound (n i : ℕ) (hn : n = 236 ∨ n = 1564) (hi : i < 2) :
    n+i*4+4 ≤ n+8 ∧ n+14+9 ≤ 1587 := by omega

theorem release46_poll (k : ℕ) (hk : k < 7500) :
    1 ≤ k+1 ∧ (k+1)*32 ≤ 240000 := by omega

theorem fixed46_tap (j k : ℕ) (hj : j < 11) (hk : k < 11) :
    (16*j+k)/11 < 16 := by omega

theorem fixed46_order (j k : ℕ) :
    (16*j+k)/11 < (16*(j+1)+k)/11 ∧ (16*(j+1)+k)/11 ≤ (16*j+k)/11+2 := by omega

theorem fixed46_unique (k : ℕ) (hk : k < 11) :
    k/11+(16+k)/11+(32+k)/11+(48+k)/11+(64+k)/11+(80+k)/11+
    (96+k)/11+(112+k)/11+(128+k)/11+(144+k)/11+(160+k)/11=75+k := by
  have h : k = 0 ∨ k = 1 ∨ k = 2 ∨ k = 3 ∨ k = 4 ∨ k = 5 ∨ k = 6 ∨ k = 7 ∨ k = 8 ∨ k = 9 ∨ k = 10 := by omega
  rcases h with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide

theorem fixed46_cost (n hits : ℕ) (hn : n ≤ 576*3) (hh : hits ≤ n) :
    (n-hits)*11 + hits*11 = n*11 ∧ n*11 ≤ 19008 := by omega

#print axioms focus46_index
#print axioms focus46_layout
#print axioms focus46_gap
#print axioms focus46_rebound
#print axioms release46_bound
#print axioms release46_poll
#print axioms fixed46_tap
#print axioms fixed46_order
#print axioms fixed46_unique
#print axioms fixed46_cost

theorem setup47_crossover (i : ℕ) (hi : i < 2) :
    i + (1-i) = 1 ∧ i ≠ 1-i ∧ 1-(1-i) = i := by omega

theorem setup47_value (write : ℕ) (hw : write ≤ 1) :
    write * 201472 < 2^18 ∧ (write * 201472 = 0 ↔ write = 0) := by omega

theorem setup47_pack : 393 * 512 + 256 = (201472 : ℕ) := by decide

theorem trace47_storage :
    152 + 5 ≤ (231 : ℕ) ∧ 231 + 5 = (236 : ℕ) ∧ 236 + 14 + 9 = (259 : ℕ) := by decide

theorem trace47_stamp (t duration : ℕ) (ht : t ≤ duration) (hd : duration ≤ 250100) :
    0 < t+1 ∧ t+1 ≤ 250101 ∧ t+1-1 = t := by omega

theorem trace47_order (a b : ℕ) : a+1 < b+1 ↔ a < b := by omega

theorem trace47_frame (offset size n : ℕ)
    (h : 92 + offset + size ≤ n) (hn : n ≤ 1700) (hs : 28 ≤ size) :
    92 + offset ≤ n - 28 ∧ 92 + offset + (size - 4) + 4 ≤ n := by omega

theorem trace47_mask (returned length valid : Fin 2 → Prop)
    (hl : ∀ i, length i → returned i) (hv : ∀ i, valid i → length i) :
    ∀ i, valid i → returned i := fun i h => hl i (hv i h)

theorem stage47_add (a b c : ℕ) (hab : a ≤ b) (hbc : b ≤ c) :
    (b - a) + (c - b) = c - a := by omega

theorem stage47_sum (n cost : ℕ) (hn : n ≤ 14) (hc : cost < 1000000) :
    n * cost < 2^32 := by
  calc
    n * cost ≤ 14 * 1000000 := Nat.mul_le_mul hn (by omega)
    _ < 2^32 := by decide

#print axioms setup47_crossover
#print axioms setup47_value
#print axioms setup47_pack
#print axioms trace47_storage
#print axioms trace47_stamp
#print axioms trace47_order
#print axioms trace47_frame
#print axioms trace47_mask
#print axioms stage47_add
#print axioms stage47_sum

theorem gate48_layout : 152 + 5 = (157 : ℕ) ∧ 157 + 14 ≤ (231 : ℕ) ∧
    236 + 4 < (259 : ℕ) := by decide

theorem gate48_controls (manual : ℕ) (hm : manual ≤ 1) :
    13 + 112 * manual < 512 ∧ 141 + 48 * manual < 512 ∧
    141 + 64 * manual < 512 ∧ (141 + 64 * manual = 141 ↔ manual = 0) := by omega

theorem gate48_no_alias (a b : ℕ) (ha : a < 14) (hb : b < 14) :
    157 + a < 236 + b ∧ 236 + b < 250 := by omega

theorem rank48_key (a b x y : ℕ) (hx : x < 11) (hy : y < 11) :
    11*a+x = 11*b+y ↔ a=b ∧ x=y := by omega

theorem rank48_interval (lo t hi j step k : ℕ) (hl : lo ≤ t) (hu : t < hi)
    (ha : (lo+j*step)/1048576 = k) (hb : (hi-1+j*step)/1048576 = k) :
    (t+j*step)/1048576 = k := by omega

theorem rank48_reuse (a b x y j : ℕ) (hx : x < 11) (hy : y < 11)
    (h : 11*a+x = 11*b+y) :
    a+(16*j+x)/11 = b+(16*j+y)/11 := by
  obtain ⟨rfl,rfl⟩ := (rank48_key a b x y hx hy).mp h
  rfl

theorem rank48_bounds (base k : ℕ) (hb : base ≤ 16*(192+8*1504)) (hk : k < 11) :
    base*11+k < 2^32-1 ∧ (base*11+k)%32 < 32 := by omega

theorem rank48_hits (n hits : ℕ) (hn : n = 27*8) (hh : hits + 8 ≤ n) :
    hits ≤ 208 ∧ (n-hits)*11+hits*11=2376 := by omega

theorem rank48_anchor (s n : ℕ) (hs : 191 ≤ s) (hn : n ≤ 8) :
    (n*s/9)*11 < s*11 := by
  have h := Nat.mul_le_mul_right s hn
  omega

theorem rank48_cost (a b c : ℕ) (ha : a < 14000000) (hb : b < 14000000)
    (hc : c < 14000000) : a+b+c < 2^32 := by omega

#print axioms gate48_layout
#print axioms gate48_controls
#print axioms gate48_no_alias
#print axioms rank48_key
#print axioms rank48_interval
#print axioms rank48_reuse
#print axioms rank48_bounds
#print axioms rank48_hits
#print axioms rank48_anchor
#print axioms rank48_cost

-- Beacon eligibility is per descriptor, never the union of two slots.
def eligible49 (owned valid classified correctChannel named : Bool) : Bool :=
  owned && valid && classified && correctChannel && named

theorem target49_requires_fcs (a b c d : Bool) :
    eligible49 a false b c d = false := by simp [eligible49]

theorem target49_no_splice (a b c d : Bool) :
    (eligible49 true a b c false || eligible49 false a b c d) = false := by
  simp [eligible49]

theorem target49_packet (n : ℕ) (lo : 1 ≤ n) (hi : n ≤ 32) :
    1 + n ≤ 33 ∧ n < 33 ∧ 38 < 38 + n ∧ 38 + n ≤ 70 := by omega

theorem target49_dma (offset len n : ℕ) (a : 92 + offset + len ≤ n)
    (b : n ≤ 1700) (c : 4 ≤ len) :
    92 + offset + (len - 4) + 4 ≤ 1700 ∧ len ≤ 1608 := by omega

theorem target49_callback (sig n : ℕ) (h : sig = n + 4) :
    sig - 4 = n ∧ n < sig := by omega

theorem target49_row (i : ℕ) (h : i < 2) :
    4*i + 3 < 8 ∧ i+1 < 3 ∧ 171 < (231 : ℕ) := by omega

theorem target49_progress (remaining n : ℕ) (h : n+2 ≤ remaining) :
    remaining - (n+2) < remaining := by omega

#print axioms target49_requires_fcs
#print axioms target49_no_splice
#print axioms target49_packet
#print axioms target49_dma
#print axioms target49_callback
#print axioms target49_row
#print axioms target49_progress

-- Only the passive receive projection may change. Model the exact 32-bit RMW.
def rxMask50 : BitVec 32 := 0x2038f
def rxSelect50 (x : BitVec 32) : BitVec 32 := (x &&& ~~~rxMask50) ||| 0x20000

theorem queue50_keep (x : BitVec 32) :
    rxSelect50 x &&& ~~~rxMask50 = x &&& ~~~rxMask50 := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  have incl : (0x20000 : BitVec 32) &&& rxMask50 = 0x20000 := by decide
  have h := congrArg (fun z : BitVec 32 => z.getLsbD i) incl
  simp only [rxSelect50, BitVec.getLsbD_and, BitVec.getLsbD_or,
    BitVec.getLsbD_not, decide_eq_true hi, Bool.true_and] at h ⊢
  cases hm : rxMask50.getLsbD i <;>
    cases hs : (0x20000 : BitVec 32).getLsbD i <;> simp_all

theorem queue50_passive (x : BitVec 32) :
    rxSelect50 x &&& rxMask50 = 0x20000 := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  have incl : (0x20000 : BitVec 32) &&& rxMask50 = 0x20000 := by decide
  have h := congrArg (fun z : BitVec 32 => z.getLsbD i) incl
  simp only [rxSelect50, BitVec.getLsbD_and, BitVec.getLsbD_or,
    BitVec.getLsbD_not, decide_eq_true hi, Bool.true_and] at h ⊢
  cases hm : rxMask50.getLsbD i <;>
    cases hs : (0x20000 : BitVec 32).getLsbD i <;> simp_all

theorem queue50_restore (x : BitVec 32) :
    ((rxSelect50 x &&& ~~~rxMask50) ||| (x &&& rxMask50)) = x := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  have incl : (0x20000 : BitVec 32) &&& rxMask50 = 0x20000 := by decide
  have h := congrArg (fun z : BitVec 32 => z.getLsbD i) incl
  simp only [rxSelect50, BitVec.getLsbD_and, BitVec.getLsbD_or,
    BitVec.getLsbD_not, decide_eq_true hi, Bool.true_and] at h ⊢
  cases hm : rxMask50.getLsbD i <;>
    cases hs : (0x20000 : BitVec 32).getLsbD i <;> simp_all

theorem queue50_readiness (ctl base last ready next head : ℕ)
    (a : ctl ≤ 1) (b : base ≤ 1) (c : last ≤ 1) (d : ready ≤ 1)
    (e : next ≤ 1)
    (h : ctl + 2*base + 4*last + 8*ready + 16*next + 32*head = 63) :
    ctl = 1 ∧ base = 1 ∧ last = 1 ∧ ready = 1 ∧ next = 1 ∧ head = 1 := by omega

theorem queue50_slots (i : ℕ) (h : i < 10) :
    171 < 172+i ∧ 172+i < 231 ∧ 172+i < 259 := by omega

theorem queue50_histogram (a b c d : ℕ)
    (ha : a ≤ 1) (hb : b ≤ 1) (hc : c ≤ 1) (hd : d ≤ 1) :
    a+2*b+4*c+8*d < 16 ∧ (a+2*b+4*c+8*d = 8 ↔ a=0 ∧ b=0 ∧ c=0 ∧ d=1) := by omega

theorem queue50_all (total onlyThree other : ℕ)
    (h : total = onlyThree + other) (heq : onlyThree = total) : other = 0 := by omega

#print axioms queue50_keep
#print axioms queue50_passive
#print axioms queue50_restore
#print axioms queue50_readiness
#print axioms queue50_slots
#print axioms queue50_histogram
#print axioms queue50_all

-- Only the sampled digital controls are modelled here, never a radio frame.
def flags51 (ready enable reload : ℕ) := ready + 4*enable + 8*reload

theorem ready51_publish (r e l order : ℕ) (ho : order ≤ 1)
    (h : flags51 r e l = order) : r = order ∧ e = 0 ∧ l = 0 := by
  unfold flags51 at h
  omega

theorem ready51_listen (r e l : ℕ) (hr : r < 4)
    (h : flags51 r e l = 5) : r = 1 ∧ e = 1 ∧ l = 0 := by
  unfold flags51 at h
  omega

theorem ready51_stop (r e l : ℕ)
    (h : flags51 r e l = 1) : r = 1 ∧ e = 0 ∧ l = 0 := by
  unfold flags51 at h
  omega

theorem ready51_slots (s k : ℕ) (hs : s < 4) (hk : k < 5) :
    181 < 182 + 5*s + k ∧ 182 + 5*s + k < 202 ∧ 202 ≤ 231 := by omega

theorem ready51_unique (s k t j : ℕ) (hk : k < 5) (hj : j < 5)
    (h : 182 + 5*s + k = 182 + 5*t + j) : s = t ∧ k = j := by omega

theorem ready51_same_filter (a b : BitVec 32) :
    rxSelect50 a &&& rxMask50 = rxSelect50 b &&& rxMask50 := by
  rw [queue50_passive, queue50_passive]

#print axioms ready51_publish
#print axioms ready51_listen
#print axioms ready51_stop
#print axioms ready51_slots
#print axioms ready51_unique
#print axioms ready51_same_filter

-- RX buffer byte RMW expressed as low-byte residue and upper 24 bits.
theorem buf51_clear (x : ℕ) :
    (x / 256 * 256) % 256 = 0 ∧ (x / 256 * 256) / 256 = x / 256 := by omega

theorem buf51_restore (saved current : ℕ) :
    let restored := current / 256 * 256 + saved % 256
    restored / 256 = current / 256 ∧ restored % 256 = saved % 256 ∧
      (current / 256 = saved / 256 → restored = saved) := by
  dsimp
  omega

#print axioms buf51_clear
#print axioms buf51_restore

-- Each pair is read while RX is stopped. These are arithmetic invariants
-- on the report, with no assumption of statistical enablement or RF sync.
theorem boundary52_pair (a b : ℕ) (ha : a < 65536) (hb : b < 65536) :
    let word := a + 65536*b
    word < 4294967296 ∧ word % 65536 = a ∧ word / 65536 = b := by
  dsimp
  omega

theorem boundary52_slots (stage field : ℕ) (hs : stage < 2) (hf : field < 10) :
    210 < 211 + 10*stage + field ∧ 211 + 10*stage + field < 231 := by omega

theorem boundary52_unique (s t i j : ℕ) (hi : i < 10) (hj : j < 10)
    (h : 211+10*s+i = 211+10*t+j) : s = t ∧ i = j := by omega

theorem boundary52_repeat (a b c d : ℕ)
    (h1 : a = b) (h2 : c = d) (h3 : a + 65536*b ≠ c + 65536*d) :
    a ≠ c ∧ b ≠ d := by omega

theorem boundary52_off (p : ℕ) (h : p = 0 ∨ p = 10) :
    p % 2 = 0 ∧ p / 4 % 2 = 0 := by omega

theorem boundary52_inconclusive (x : ℕ) :
    ∃ y : ℕ, y ≠ x ∧ y % 1024 = x % 1024 ∧ y % 65536 = x % 65536 := by
  exact ⟨x + 65536, by omega⟩

#print axioms boundary52_pair
#print axioms boundary52_slots
#print axioms boundary52_unique
#print axioms boundary52_repeat
#print axioms boundary52_off
#print axioms boundary52_inconclusive

-- Candidate C6 descriptor with EOF, CPU ownership and fixed slot capacity.
theorem boundary52_descriptor (n : ℕ) (hn : 1 ≤ n ∧ n ≤ 1700) :
    let word := 1073741824 + 16384*n + 1700
    word / 1073741824 = 1 ∧ word % 16384 = 1700 ∧
      word / 16384 % 16384 = n := by
  dsimp
  omega

theorem boundary52_envelope (written extra frame : ℕ)
    (hw : written ≤ 1700) (hf : 28 ≤ frame) (h : 92 + extra + frame ≤ written) :
    extra ≤ 1580 ∧ frame ≤ 1608 ∧ 92 + extra + (frame - 4) + 4 ≤ written := by omega

#print axioms boundary52_descriptor
#print axioms boundary52_envelope

-- Address projections are compared to the allocated slots, never dereferenced.
def last53 (region last : ℕ) := region / 1048576 * 1048576 + last % 1048576

theorem last53_fields (region last : ℕ) :
    last53 region last / 1048576 = region / 1048576 ∧
    last53 region last % 1048576 = last % 1048576 := by
  unfold last53
  omega

theorem last53_unique (a b c d : ℕ) :
    last53 a b = last53 c d ↔
    a / 1048576 = c / 1048576 ∧ b % 1048576 = d % 1048576 := by
  unfold last53
  omega

theorem last53_prefix (region slot : ℕ)
    (hr : region / 1048576 = 1032) (hs : slot < 1048576) :
    last53 region slot = 1082130432 + slot := by
  unfold last53
  omega

theorem last53_banks (a b i j : ℕ)
    (ha : a ≤ 1) (hb : b ≤ 1) (hi : i ≤ 1) (hj : j ≤ 1) :
    last53 1082130432 (131328 + 131072*a + 32*i) =
      last53 1082130432 (131328 + 131072*b + 32*j) ↔ a = b ∧ i = j := by
  unfold last53
  omega

theorem last53_rejection (slot : ℕ) (hs : 0 < slot ∧ slot < 1048576) :
    last53 1082130432 slot ≠ 1082130432 := by
  unfold last53
  omega

#print axioms last53_fields
#print axioms last53_unique
#print axioms last53_prefix
#print axioms last53_banks
#print axioms last53_rejection

-- Long preamble, one bit per symbol, eleven chips per bit.
theorem link54_duration (n : ℕ) (h : 24 ≤ n ∧ n ≤ 1500) :
    let bits := (n + 4) * 8
    bits ≤ 65535 ∧ bits / 8 = n + 4 ∧
      (192 + bits) * 11 = (n + 28) * 88 ∧
      (192 + bits) * 11 ≤ 134464 := by
  dsimp
  omega

theorem link54_index (n s c : ℕ) (hs : s < (n + 28)*8) (hc : c < 11) :
    s*11 + c < (n + 28)*88 ∧ s / 8 < n + 28 ∧
      (24 ≤ s/8 → s/8 - 24 < n + 4) := by omega

theorem link54_carry (s n : ℕ) (hs : s < (n + 28)*8) :
    (n + 28)*88 - s*11 - 10 = (n + 28)*88 - (s+1)*11 + 1 := by omega

theorem link54_lfsr (input z4 z7 : Bool) :
    (((input ^^ z4) ^^ z7) ^^ z4) ^^ z7 = input := by
  cases input <;> cases z4 <;> cases z7 <;> decide

theorem link54_phase (prior raw : Bool) :
    prior ^^ (prior ^^ raw) = raw := by
  cases prior <;> cases raw <;> decide

theorem link54_chunks (n first second : ℕ) (h : first + second ≤ (n+28)*88) :
    (n+28)*88 - first - second + (first + second) = (n+28)*88 := by omega

#print axioms link54_duration
#print axioms link54_index
#print axioms link54_carry
#print axioms link54_lfsr
#print axioms link54_phase
#print axioms link54_chunks

-- Candidate divider model at 40 MHz, with the observed tail preserved.
def divider55 (w : ℕ) : ℕ := (8*w + 7) * 60000000

theorem divider55_best (w : ℕ) (h : w ≠ 40413) :
    divider55 w + 4000000 < 37000000*524288 ∨
      37000000*524288 + 4000000 < divider55 w := by
  unfold divider55
  omega

theorem divider55_error :
    divider55 40413 = 37000000*524288 + 4000000 ∧
    divider55 40414 = 37000000*524288 + 484000000 := by decide

theorem divider55_bytes :
    40413 % 256 = 56797 % 256 ∧ 40413 / 256 = 157 ∧ 56797 / 256 = 221 ∧
      157 + 64 = 221 := by decide

theorem divider55_round (tail : ℕ) (ht : tail < 8) :
    let w := (37000000*524288 - tail*60000000 + 4*60000000) / (8*60000000)
    (8*w + tail)*60000000 ≤ 37000000*524288 + 240000000 ∧
    37000000*524288 ≤ (8*w + tail)*60000000 + 240000000 := by
  dsimp
  omega

theorem divider55_code (low high : ℕ) (hl : low < 256) (hh : high < 2) :
    let code := low + 256 * high
    code ≤ 511 ∧ code % 256 = low ∧ code / 256 = high := by
  dsimp
  omega

theorem divider55_duplicate (a b : ℕ) (ha : a < 65536) :
    (a + b*65536) % 65536 = (a + b*65536) / 65536 ↔ a = b := by omega

#print axioms divider55_best
#print axioms divider55_error
#print axioms divider55_bytes
#print axioms divider55_round
#print axioms divider55_code
#print axioms divider55_duplicate

/- A valid UDP request names the next sequence or repeats its predecessor.
   The client increments only on a matching reply for the active session. -/
def pair56Step (count seq : ℕ) :=
  if seq < 16 ∧ (seq = count ∨ seq + 1 = count) then seq + 1 else count

theorem pair56_progress (count seq : ℕ) (h : count ≤ 16) :
    count ≤ pair56Step count seq ∧ pair56Step count seq ≤ count + 1 ∧
    pair56Step count seq ≤ 16 := by
  unfold pair56Step
  split <;> omega

theorem pair56_retry (seq : ℕ) :
    pair56Step (seq + 1) seq = seq + 1 := by
  unfold pair56Step
  split <;> rfl

theorem pair56_no_skip (count seq : ℕ) (h : count ≠ seq) :
    pair56Step count seq = count := by
  unfold pair56Step
  split <;> omega

theorem pair56_advance (count : ℕ) (h : count < 16) :
    pair56Step count count = count + 1 := by
  simp [pair56Step, h]

theorem pair56_volume : 16 * 256 = 4096 ∧ 2 * 16 * 256 = 8192 ∧
    14 + 20 + 8 + 256 ≤ 342 := by decide

#print axioms pair56_progress
#print axioms pair56_retry
#print axioms pair56_no_skip
#print axioms pair56_advance
#print axioms pair56_volume

/- PMU high nibble, under the explicit precondition RF_PWC[31:28] = 10.
   Model a single bit-30 change and its inverse. The unobserved interior of
   the hardware sampling intervals is outside this arithmetic model. -/
def ck57Word (low gate : ℕ) := (10 + 4*gate) * 2^28 + low

theorem ck57_rx_only (low gate : ℕ) (hl : low < 2^28) (hg : gate ≤ 1) :
    ck57Word low gate < 2^32 ∧
    ck57Word low gate / 2^28 % 2 = 0 ∧
    ck57Word low gate / 2^29 % 2 = 1 ∧
    ck57Word low gate / 2^30 % 2 = gate ∧
    ck57Word low gate / 2^31 = 1 := by
  unfold ck57Word
  omega

theorem ck57_restore (low : ℕ) (h : low < 2^28) :
    ck57Word low 1 % 2^28 = low ∧
    ck57Word low 1 - 2^30 = ck57Word low 0 := by
  unfold ck57Word
  omega

theorem ck57_windows (i : ℕ) :
    let power := if i = 2 then 14 else if i = 1 then 10 else 0
    power % 2 = 0 ∧ (power / 4 % 2 = 1 ↔ i = 2) := by
  by_cases h : i = 2
  · subst i
    decide
  by_cases k : i = 1
  · subst i
    decide
  simp [h,k]

#print axioms ck57_rx_only
#print axioms ck57_restore
#print axioms ck57_windows

-- The selector pair is packed as two 9-bit readbacks. No RF assumption.
theorem hold58_pair (a b : ℕ) (ha : a < 512) (hb : b < 512) :
    512 * a + b < 2^18 ∧ (512 * a + b = 201472 ↔ a = 393 ∧ b = 256) := by
  omega

theorem hold58_adjacent (x : ℕ) (hx : x < 2^32) :
    (x % 65536 = x / 65536 ↔ ∃ n : ℕ, n < 65536 ∧ x = n * 65537) := by
  constructor
  · intro h
    exact ⟨x / 65536, by omega, by omega⟩
  · rintro ⟨n, hn, rfl⟩
    omega

-- Bound the callback increase between two non-atomic samples.
theorem hold58_bracket (a b c d x y : ℕ)
    (ha : a ≤ x) (hb : x ≤ b) (hc : c ≤ y) (hd : y ≤ d) (h : b ≤ c) :
    c - b ≤ y - x ∧ y - x ≤ d - a := by
  omega

#print axioms hold58_pair
#print axioms hold58_adjacent
#print axioms hold58_bracket

-- Static storage and timing of the five in-window records.
theorem live59_layout (slot word : ℕ) (hs : slot < 5) (hw : word < 17) :
    let pos := 245 + slot * 17 + word
    245 ≤ pos ∧ pos < 330 ∧ (pos - 245) / 17 = slot ∧ (pos - 245) % 17 = word := by
  omega

theorem live59_time (tick start stop : ℕ) (h : tick ≤ 249)
    (a : tick * 1000 + 500 ≤ start) (b : start ≤ stop)
    (c : stop < tick * 1000 + 1000) :
    stop < 250000 ∧ stop - start < 500 ∧ start / 1000 = tick := by
  omega

-- NEXT and LAST observations are independent. With no final completion,
-- both indices must remain at the initial position.
theorem live59_empty (next last count : ℕ)
    (a : next ≤ count) (b : last ≤ count) (h : count = 0) :
    next = 0 ∧ last = 0 := by
  omega

#print axioms live59_layout
#print axioms live59_time
#print axioms live59_empty

-- The high part is left symbolic, outside the 17-bit clock projection.
theorem rx60_force (hi : ℕ) (bound : hi < 2^15) :
    let baseline := hi * 2^17 + 97791
    let released := baseline - 97791
    baseline < 2^32 ∧ released / 2^17 = hi ∧ released % 2^17 = 0 ∧
    released + 97791 = baseline := by
  omega

theorem rx60_front (hi : ℕ) :
    let full := hi * 2^17 + 131071
    let trimmed := full - 6144
    trimmed / 2^17 = hi ∧ trimmed % 2^17 = 124927 ∧
    trimmed / 2^11 % 4 = 0 ∧ trimmed / 2^10 % 2 = 1 ∧
    trimmed / 2^16 % 2 = 1 ∧ trimmed % 2^9 = 511 ∧
    trimmed + 6144 = full := by
  omega

theorem rx60_storage (slot field : ℕ) (hs : slot < 6) (hf : field < 2) :
    let pos := 330 + 2 * slot + field
    330 ≤ pos ∧ pos < 342 ∧ (pos - 330) / 2 = slot ∧ (pos - 330) % 2 = field := by
  omega

#print axioms rx60_force
#print axioms rx60_front
#print axioms rx60_storage

-- The two reads are distinct and lie between RXCLK and the DMA audit.
theorem rx61_layout (tick half field : ℕ) (ht : tick < 5)
    (hh : half < 2) (hf : field < 4) :
    let pos := 343 + 8 * tick + 4 * half + field
    343 ≤ pos ∧ pos < 383 ∧ (pos - 343) / 8 = tick ∧
    (pos - 343) / 4 % 2 = half ∧ (pos - 343) % 4 = field := by
  omega

theorem rx61_wait (cfg bit : ℕ) (hc : cfg < 65536) (hb : bit < 2) :
    let word := cfg + bit * 65536
    word < 131072 ∧ word % 65536 = cfg ∧ word / 65536 = bit := by
  omega

theorem rx61_controls (power fe adc bb : ℕ)
    (hp : power < 16) (hf : fe < 256) (ha : adc < 2) (hb : bb < 2) :
    let word := power + fe * 16 + adc * 4096 + bb * 8192
    word < 16384 ∧ word % 16 = power ∧ word / 16 % 256 = fe ∧
    word / 4096 % 2 = adc ∧ word / 8192 = bb := by
  omega

#print axioms rx61_layout
#print axioms rx61_wait
#print axioms rx61_controls

-- Digital index only. The low 24 bits include the force bit.
theorem rx62_index (lo index : ℕ) (h : lo < 2^24) (i : index = 48 ∨ index = 50) :
    let before := 48 * 2^24 + lo
    let active := index * 2^24 + before % 2^24
    active < 2^32 ∧ active / 2^24 = index ∧ active % 2^24 = lo ∧
    active / 2^23 % 2 = before / 2^23 % 2 ∧
    48 * 2^24 + active % 2^24 = before := by
  omega

-- A field formed from the second segment base and its bounded count
-- cannot denote a primary index. It cannot have the reset value 192.
theorem rx62_segments (primary n : ℕ) (p : primary < 79) (h : n ≤ 79) :
    let boundary := 80 + n
    primary < boundary ∧ boundary ≤ 159 ∧ boundary - 80 = n ∧
    boundary ≠ 192 ∧ (boundary = 151 ↔ n = 71) := by
  omega

theorem rx62_cross (window : ℕ) (h : window = 1 ∨ window = 2) :
    let forward := if window = 1 then 48 else 50
    let backward := if window = 1 then 50 else 48
    forward ≠ backward ∧ forward + backward = 98 ∧
    forward = (if 3 - window = 1 then 50 else 48) := by
  rcases h with h | h <;> subst window <;> decide

#print axioms rx62_index
#print axioms rx62_segments
#print axioms rx62_cross

-- The two C6 ADC divider bytes preserve bits 0-1 and 4-7, including
-- reset, DAC and CPU fields. Only the two ADC selection bits may differ.
theorem rx63_divider :
    99 % 4 = 107 % 4 ∧ 99 / 16 = 107 / 16 ∧
    99 / 4 % 4 = 0 ∧ 107 / 4 % 4 = 2 ∧ 107 - 8 = 99 := by
  decide

theorem rx63_select (high low : ℕ) (hh : high < 4) (hl : low < 2^29) :
    let original := high * 2^30 + 2^29 + low
    let running := original - 2^29
    original < 2^32 ∧ original / 2^29 % 2 = 1 ∧ running / 2^29 % 2 = 0 ∧
    running % 2^29 = low ∧ running / 2^30 = high ∧ running + 2^29 = original := by
  omega

theorem rx63_layout (stage field : ℕ) (hs : stage < 4) (hf : field < 3) :
    let pos := 383 + stage * 3 + field
    383 ≤ pos ∧ pos < 395 ∧ (pos - 383) / 3 = stage ∧
    (pos - 383) % 3 = field := by
  omega

#print axioms rx63_divider
#print axioms rx63_select
#print axioms rx63_layout

-- Startup record 0 lives separately. Four 8-word active snapshots share
-- two rows. The offsets neither overlap each other nor reach the MAC data.
theorem rx64_layout (i k : ℕ) (hi : 1 ≤ i) (ht : i ≤ 4) (hk : k < 8) :
    let row := 1 + (i - 1) / 2
    let col := 383 + ((i - 1) % 2) * 8 + k
    (row = 1 ∨ row = 2) ∧ 383 ≤ col ∧ col < 399 ∧
    (row - 1) * 2 + (col - 383) / 8 + 1 = i ∧ (col - 383) % 8 = k := by
  omega

-- A changing comparator byte cannot change the coarse pair or the table byte.
theorem rx64_status (lo cmp tab : ℕ) (hl : lo < 65536) (hc : cmp < 256) (ht : tab < 256) :
    let word := lo + 65536 * cmp + 16777216 * tab
    word < 2^32 ∧ word % 65536 = lo ∧ word / 65536 % 256 = cmp ∧
    word / 16777216 = tab := by
  omega

-- Check only the PLL control supply transition. Bit 28 is the TX supply.
theorem rx64_gate :
    (0x0c000000 + 2^31 : ℕ) = 0x8c000000 ∧
    (0x8c000000 : ℕ) / 2^28 % 2 = 0 ∧
    (0x8c000000 : ℕ) - 2^31 = 0x0c000000 := by
  decide

#print axioms rx64_layout
#print axioms rx64_status
#print axioms rx64_gate

-- Conditional on fresh calibration with the specific REF61 parameters.
-- A retained filter value does not uniquely identify the input measurement.
theorem rx64_filter (raw : ℕ) (hr : raw < 64) :
    min 30 ((820 * (min raw 40 + 56)) / 3744 - 8) = 10 ↔
    27 ≤ raw ∧ raw ≤ 30 := by
  omega

#print axioms rx64_filter

-- Digital BB sequencing. Both boot orders pulse bit 1 once in an active
-- window. No statement here asserts analog connectivity or RF lock.
theorem rx65_edge (hi low : ℕ) (hh : hi < 2^30) (hl : low < 2) :
    let base := hi * 4 + low
    let enabled := base + 2
    enabled < 2^32 ∧ enabled / 4 = base / 4 ∧
    enabled % 2 = base % 2 ∧ enabled / 2 % 2 = 1 ∧
    base / 2 % 2 = 0 ∧ enabled - 2 = base := by
  omega

theorem rx65_orders (i : ℕ) (h : i = 1 ∨ i = 2) :
    (22 + i = 23 ↔ 22 + i ≠ 24) ∧ (22 + (3-i) = 24 ↔ 22 + i = 23) := by
  omega

theorem rx65_slots (phase k : ℕ) (hp : phase < 2) (hk : k < 8) :
    let col := 383 + 14 + phase * 8 + k
    397 ≤ col ∧ col < 413 ∧ (col - 397) / 8 = phase ∧ (col - 397) % 8 = k := by
  omega

#print axioms rx65_edge
#print axioms rx65_orders
#print axioms rx65_slots

-- 0.0.66: live controls, a bounded prefix of passive callbacks, and the
-- pointwise stable-bit rule. No implication from matching words to an FCS.
theorem rx66_slots (tick col : ℕ) (ht : tick < 5) (hc : col < 9) :
    let i := 383 + tick * 9 + col
    i < 428 ∧ 383 ≤ i ∧ (i-383)/9 = tick ∧ (i-383)%9 = col := by
  omega

theorem rx66_prefix (count index : ℕ) :
    index < min count 32 ↔ index < count ∧ index < 32 := by
  omega

theorem rx66_bracket (before after nextBefore nextAfter total : ℕ)
    (a : before ≤ after) (b : after ≤ nextBefore)
    (c : nextBefore ≤ nextAfter) (d : nextAfter ≤ total) :
    nextBefore - after ≤ nextAfter - before ∧ nextAfter - before ≤ total := by
  omega

-- For a bit, each pair encodes (all, any). Differences are accepted
-- exactly when the groups are constant with opposite values.
theorem rx66_diff (a b c d : Bool) :
    (xor a c && !(xor a b || xor c d)) = true ↔
      a = b ∧ c = d ∧ a ≠ c := by
  cases a <;> cases b <;> cases c <;> cases d <;> decide

#print axioms rx66_slots
#print axioms rx66_prefix
#print axioms rx66_bracket
#print axioms rx66_diff

-- Replacing the 6- and 7-bit codes leaves the low half and top three
-- controls invariant. This is a layout theorem, not permission to write.
theorem rx66_fields (lo narrow wide ctrl : ℕ)
    (hl : lo < 65536) (ha : narrow < 64) (hb : wide < 128) (hc : ctrl < 8) :
    let word := lo + 65536 * narrow + 4194304 * wide + 536870912 * ctrl
    word < 4294967296 ∧ word % 65536 = lo ∧
    word / 65536 % 64 = narrow ∧ word / 4194304 % 128 = wide ∧
    word / 536870912 = ctrl := by
  omega

#print axioms rx66_fields

-- C6 live correction trial. Two control bits and a single unit of
-- narrow RX correction. No claim about analog quality or synchronization.
theorem rx67_preserve (low narrow wide ctrl highest : ℕ)
    (hl : low < 65536) (hn : narrow ≤ 1) (hw : wide < 128)
    (hc : ctrl = 0 ∨ ctrl = 3) (hh : highest ≤ 1) :
    let w := low + narrow*65536 + wide*4194304 + ctrl*536870912 + highest*2147483648
    w < 4294967296 ∧ w % 65536 = low ∧ w / 65536 % 64 = narrow ∧
    w / 4194304 % 128 = wide ∧ w / 536870912 % 4 = ctrl ∧
    w / 2147483648 = highest := by
  omega

theorem rx67_layout (phase k : ℕ) (hp : phase < 6) (hk : k < 3) :
    let pos := 428 + phase*3 + k
    428 ≤ pos ∧ pos < 446 ∧ (pos-428)/3 = phase ∧ (pos-428)%3 = k := by
  omega

theorem rx67_reverse (s : ℕ) (h : s < 3) :
    3 ≤ 5-s ∧ 5-s < 6 ∧ 5-(5-s) = s := by
  omega

theorem rx67_step (ctrl : ℕ) (h : ctrl = 1610612736) :
    ctrl + 65536 = 1610678272 ∧
    (ctrl + 65536) / 536870912 = 3 ∧
    (ctrl + 65536 - 65536 - 1610612736) = 0 := by
  omega

#print axioms rx67_preserve
#print axioms rx67_layout
#print axioms rx67_reverse
#print axioms rx67_step

-- C6 static gain layout. No assertion about analog response or live RAM.
theorem gain68_bank (i j : ℕ) (hi : i < 80) (hj : j < 72) :
    i < 80+j ∧ 80+j ≤ 151 ∧ 80+j-80 = j := by
  omega

theorem gain68_bb (coarse fine : ℕ) (c : coarse < 64) (f : fine < 6) :
    let bb := 64*fine + coarse
    bb < 512 ∧ bb % 64 = coarse ∧ bb / 64 = fine ∧
    (393*512 + bb) / 512 = 393 ∧ (393*512 + bb) % 512 = bb := by
  omega

theorem gain68_low (iq d y split : ℕ) (hi : iq < 8192) (hd : d < 512)
    (hy : y < 512) (hs : split < 2) :
    let v := iq + 8192*d + 4194304*y + 2147483648*split
    v < 4294967296 ∧ v % 8192 = iq ∧ v/8192%512 = d ∧
    v/4194304%512 = y ∧ v/2147483648 = split := by
  omega

theorem gain68_mid (upper x f c flags : ℕ) (hu : upper < 256)
    (hx : x < 512) (hf : f < 6) (hc : c < 64) (hflags : flags < 8) :
    let w := upper + 256*x + 131072*f + 1048576*c + 536870912*flags
    w < 4294967296 ∧ w%256 = upper ∧ w/256%512 = x ∧
    w/131072%8 = f ∧ w/1048576%128 = c ∧ w/536870912 = flags := by
  omega

theorem gain68_high (rf conf : ℕ) (hr : 64 ≤ rf) (hr' : rf < 128) (hc : conf < 256) :
    let word := (rf%64)*4 + conf/64
    word < 256 ∧ word/4+64 = rf ∧ word%4 = conf/64 := by
  omega

#print axioms gain68_bank
#print axioms gain68_bb
#print axioms gain68_low
#print axioms gain68_mid
#print axioms gain68_high

-- PBUS field arithmetic, independent of electrical state or timing.
theorem pbus69_pulse (upper port sub v : ℕ) (hu : upper < 32768)
    (hp : port < 2) (hs : 1 ≤ sub) (ht : sub ≤ 2) (hv : v < 512) :
    let w := upper*131072 + sub*32768 + v*64 + port*4 + 3
    w < 4294967296 ∧ w/131072 = upper ∧ w/32768%4 = sub ∧
    w/64%512 = v ∧ w/4%16 = port ∧ w%4 = 3 := by
  omega

theorem pbus69_aux (a b c : ℕ) (ha : a < 512) (hb : b < 512) (hc : c < 512) :
    let w := a + b*512 + c*262144
    w < 134217728 ∧ (w = 512 ↔ a = 0 ∧ b = 1 ∧ c = 0) := by
  omega

theorem pbus69_range (i a b : ℕ) (hi : i < 2) (ha : a ≤ b) (hb : b < 30) :
    let w := a+30*i + (b+30*i)*256
    w < 65536 ∧ w%256 = a+30*i ∧ w/256 = b+30*i ∧
    w%256 ≤ w/256 ∧ w/256 < 60 := by
  omega

theorem pbus69_undo (n : ℕ) (hn : 0 < n) (hl : n ≤ 4) :
    (n-1)/2 < 2 ∧ 1 ≤ (n-1)%2+1 ∧ (n-1)%2+1 ≤ 2 ∧
    2*((n-1)/2) + ((n-1)%2+1) = n ∧ n-1 < n := by
  omega

#print axioms pbus69_pulse
#print axioms pbus69_aux
#print axioms pbus69_range
#print axioms pbus69_undo

-- RF selector 0.1, leaving 0.2 and the upper bits untouched.
theorem rf70_edge (upper v : ℕ) (hu : upper < 32768) (hv : v = 0 ∨ v = 64) :
    let w := upper * 131072 + 32768 + v * 64 + 1
    w + 2 < 4294967296 ∧ w % 4 = 1 ∧ (w+2)%4 = 3 ∧
    (w+2)/4%16 = 0 ∧ (w+2)/32768%4 = 1 ∧
    (w+2)/64%512 = v ∧ (w+2)/131072 = upper := by
  omega

theorem rf70_pair (rf bb : ℕ) (hr : rf = 64 * 512) (hb : bb = 393 * 512 + 112) :
    rf/512 = 64 ∧ rf%512 = 0 ∧ bb/512 = 393 ∧ bb%512 = 112 ∧
    rf - 64*512 = 0 := by
  omega

#print axioms rf70_edge
#print axioms rf70_pair

-- Receiver-only 4.2 and 0.2 pulses. Arithmetic, not a calibration claim.
theorem rx71_aux (upper value : ℕ) (hu : upper < 32768) (hv : value ≤ 1) :
    let w := 131072*upper + 65536 + value*64 + 4*4 + 1
    w+2 < 4294967296 ∧ (w+2)/131072 = upper ∧ (w+2)/32768%4 = 2 ∧
    (w+2)/4%16 = 4 ∧ (w+2)/64%512 = value ∧
    w%4 = 1 ∧ (w+2)%4 = 3 := by
  omega

theorem rx71_config (upper v : ℕ) (hu : upper < 32768) (hv : v = 0 ∨ v = 191) :
    let w := 131072*upper + 65536 + 64*v + 1
    w+2 < 4294967296 ∧ (w+2)/131072 = upper ∧ (w+2)/32768%4 = 2 ∧
    (w+2)/4%16 = 0 ∧ (w+2)/64%512 = v ∧
    w%4 = 1 ∧ (w+2)%4 = 3 := by
  omega

theorem rx71_off (v : ℕ) (hv : v = 0 ∨ v = 191) :
    let pair := 64*512 + v
    pair/512 = 64 ∧ pair%512 = v ∧ pair - 64*512 = v ∧
    (pair - 64*512)/512 = 0 ∧ pair - 64*512 - v = 0 := by
  omega

theorem rx71_bound (acquired : ℕ) (h : acquired ≤ 3) :
    acquired + 2*acquired ≤ 9 := by
  omega

#print axioms rx71_aux
#print axioms rx71_config
#print axioms rx71_off
#print axioms rx71_bound

-- Only bit 29 changes. The arithmetic model does not imply RF lock.
theorem agc72_clear (upper lower : ℕ) (hu : upper < 4) (hl : lower < 536870912) :
    let inhibited := 1073741824*upper + 536870912 + lower
    let released := inhibited - 536870912
    inhibited < 4294967296 ∧ released/1073741824 = upper ∧
    (released/536870912)%2 = 0 ∧ released%536870912 = lower ∧
    released + 536870912 = inhibited := by
  omega

theorem agc72_view (upper code lower : ℕ) (hc : code < 128) (hl : lower < 4096) :
    let w := 524288*upper + 4096*code + lower
    w/4096%128 = code ∧ (w/4096%128 < 70 ↔ code ≤ 69) := by
  omega

theorem agc72_counts (n changes below held : ℕ) (hn : n < 7500)
    (hc : changes < n) (hb : below ≤ n) (hh : held ≤ n) :
    changes+1 < n+1 ∧ below+1 ≤ n+1 ∧ held+1 ≤ n+1 ∧ n+1 ≤ 7500 := by
  omega

theorem agc72_gate : (241:ℕ) - 2^6 = 177 ∧ (100:ℕ) - 2^5 = 68 := by decide

#print axioms agc72_clear
#print axioms agc72_view
#print axioms agc72_counts
#print axioms agc72_gate

-- Stopped channel-6 divider observations. No statement about physical lock.
theorem sdm73_fields (gate high flags status : ℕ) (hg : gate = 83 ∨ gate = 91)
    (hh : high = 157 ∨ high = 221) (hf : flags < 256) (hs : status < 256) :
    let word := gate*16777216 + high*65536 + flags*256 + status
    word < 4294967296 ∧ word/16777216 = gate ∧ word/65536%256 = high ∧
    word/256%256 = flags ∧ word%256 = status := by omega

theorem sdm73_preserve :
    (91:ℕ)/16 = 83/16 ∧ (91:ℕ)%8 = 83%8 ∧ (91:ℕ)-83 = 8 ∧
    (221:ℕ)/128 = 157/128 ∧ (221:ℕ)%64 = 157%64 ∧ (221:ℕ)-157 = 64 := by decide

theorem sdm73_recover (rank faults : ℕ) (hr : rank ≤ 3) (hf : faults ≤ 3) :
    rank + faults + 1 ≤ 7 := by omega

theorem sdm73_rounding :
    let ticks := (37:ℕ) * 524288
    let frac := (157*256+221)*8+7
    frac * 60 = ticks+4 ∧ (frac-1)*60 + 56 = ticks := by decide

#print axioms sdm73_fields
#print axioms sdm73_preserve
#print axioms sdm73_recover
#print axioms sdm73_rounding

-- Adjacent fields and two isolated receive noise controls.
theorem noise74_adjacent (upper code raw : ℕ) (hc : code < 128) (hr : raw < 4096) :
    let w := 524288*upper + 4096*code + raw
    w%4096 = raw ∧ w/4096%128 = code := by omega

theorem noise74_units (v : ℤ) (lo : 0 ≤ v) (hi : v < 4096) :
    -1024 ≤ (v-4096)/4 ∧ (v-4096)/4 ≤ -1 ∧
    (v-4096)/4 = v/4 - 1024 := by omega

theorem noise74_control (upper middle low : ℕ) (hu : upper < 8)
    (hm : middle < 16) (hl : low < 8388608) :
    let base := upper*536870912 + middle*16777216 + low
    let on := base + 8388608 + 268435456
    on < 4294967296 ∧ on/536870912 = upper ∧ on/16777216%16 = middle ∧
    on%8388608 = low ∧ on/8388608%2 = 1 ∧ on/268435456%2 = 1 ∧
    on - 268435456 - 8388608 = base := by omega

#print axioms noise74_adjacent
#print axioms noise74_units
#print axioms noise74_control

-- Both masters use offsets relative to the linker reservation, in bytes.
theorem flow75_disjoint (bank mac dump : ℕ) (hb : bank ≤ 1)
    (hm : mac < 131072) (hd : dump < 131072) :
    let x := bank*131072+mac
    let y := (1-bank)*131072+dump
    x ≠ y ∧ x < 262144 ∧ y < 262144 := by omega

theorem flow75_guard (slot guard : ℕ) (hs : slot < 16384) (hg : guard < 16384) :
    slot*4+3 < 65536+guard*4 ∧ 65536+guard*4+3 < 131072 := by omega

theorem flow75_lanes : (1:ℕ)*64 + 2*4096 + 3*262144 = 794688 := by decide

theorem flow75_transitions (a b both within cross : ℕ)
    (ha : both ≤ a) (hb : both ≤ b) (hc : cross ≤ 3)
    (h : within + cross + both = a+b) :
    within ≤ a+b ∧ a ≤ within+3 ∧ b ≤ within+3 := by omega

theorem flow75_components (flags : ℕ) (hf : flags < 8) :
    let word := flags * 268435456 + 985025
    word < 4294967296 ∧ (word%1024 : ℤ)-1024 = -63 ∧
    (↑(word/1024%1024) : ℤ)-1024 = -63 := by omega

theorem flow75_repeat {α : Type} (v : ℕ → α)
    (h : ∀ i, i + 64 < 16384 → v i = v (i+64))
    (i : ℕ) (hi : i + 256 < 16384) : v i = v (i+256) := by
  exact (h i (by omega)).trans ((h (i+64) (by omega)).trans
    ((h (i+128) (by omega)).trans (h (i+192) (by omega))))

#print axioms flow75_components
#print axioms flow75_repeat

#print axioms flow75_disjoint
#print axioms flow75_guard
#print axioms flow75_lanes
#print axioms flow75_transitions

-- FLOW storage precedes the ADC receipt in both 0.0.76 capture modes.
theorem pace76_disjoint (base f a tail : ℕ) (hf : f < 34) (ha : a < 13)
    (ht : tail < 23) :
    base+f < base+34+a ∧ base+34+a < base+47+tail ∧
    base+47+tail < base+70 := by omega

-- These are linked main frame sizes only, not a bound on nested calls.
theorem pace76_stack :
    let reserved : ℕ := 0x40820000 - 0x4081b4f0
    0x100 + 0x5450 > reserved ∧
    0x100 + 0x34f0 + 5408 = reserved := by decide

theorem pace76_pair (hi low : ℕ) (hh : hi < 4) (hl : low < 536870912) :
    let digital := hi * 1073741824 + 536870912 + low
    let alternate := digital - 536870912
    digital < 4294967296 ∧ alternate / 1073741824 = hi ∧
    alternate % 1073741824 = low ∧ alternate + 536870912 = digital ∧
    (107:ℕ) / 4 % 4 = 2 ∧ (99:ℕ) / 4 % 4 = 0 ∧
    (107:ℕ) / 16 = 99 / 16 ∧ (107:ℕ) % 4 = 99 % 4 := by omega

#print axioms pace76_disjoint
#print axioms pace76_stack
#print axioms pace76_pair

-- ADC control pulse. Model only bits 9:8, not its physical effect.
theorem edge77_steps (upper lower : ℕ) (hu : upper < 4194304) (hl : lower < 256) :
    let saved := upper*1024+lower
    let a := saved+512
    let b := saved+768
    a/256%4 = 2 ∧ b/256%4 = 3 ∧ (b-768)/256%4 = 0 ∧
    a/1024 = upper ∧ b/1024 = upper ∧ a%256 = lower ∧ b%256 = lower ∧
    b < 4294967296 ∧ b-768 = saved := by omega

theorem edge77_positions (i : ℕ) (hi : i=1 ∨ i=2) :
    1 ≤ 3-i ∧ 3-i ≤ 2 ∧ (i=1 ↔ 3-i=2) ∧ (i=2 ↔ 3-i=1) ∧ i ≠ 3-i := by omega

#print axioms edge77_steps
#print axioms edge77_positions

-- SLOS GP radio. Arithmetic model only, independent of the vendor stack.
theorem radio78_bounds (i : ℕ) (hi : i < 32) :
    let first := 32*i+1
    1 ≤ first ∧ first+31 ≤ 1024 ∧ first+31 < 32*(i+1)+1 := by omega

theorem radio78_capacity :
    let block := (9+32+1)*4
    let payload := 16+block+4
    payload = 188 ∧ payload + 42 ≤ 342 ∧ payload + 42 ≤ (1514 : ℕ)
    ∧ 32*payload = 6016 := by decide

theorem radio78_delivery (n s : ℕ) (h : s = n ∨ (0 < n ∧ s+1 = n))
    (lim : s < 4294967295) :
    let accepted := if s = n then n+1 else n
    accepted = s+1 ∧ accepted ≤ 4294967295 ∧ n ≤ accepted ∧ accepted ≤ n+1 := by
  split <;> omega

#print axioms radio78_bounds
#print axioms radio78_capacity
#print axioms radio78_delivery

-- TCP registration is valid at the current cursor or for exactly one
-- outstanding reply. A retry does not increase the host sample count.
theorem station79_resume (cursor committed : ℕ)
    (bound : cursor < 1024)
    (allowed : cursor = committed ∨ cursor + 1 = committed) :
    committed ≤ 1024 ∧ 32 * cursor ≤ 32 * committed ∧
    32 * committed ≤ 32 * cursor + 32 := by omega

theorem station79_interval (i : ℕ) (bound : i < 1024) :
    1 ≤ 32*i+1 ∧ 32*i+32 ≤ 32768 ∧ 32*i+32+1 = 32*(i+1)+1 := by omega

theorem station79_budget :
    (32 : ℕ) * 32 * 10000 = 10240000 ∧
    (1024 : ℕ) * 188 = 192512 ∧ 1024 * 32 * 10000 = (327680000 : ℕ) := by decide

#print axioms station79_resume
#print axioms station79_interval
#print axioms station79_budget

-- Direct UDP pulls can release only a block that has been offered.
theorem direct80_ack (committed next : ℕ) (offered : Prop)
    (bound : committed ≤ 2048)
    (eligible : offered → committed < 2048)
    (allowed : next = committed ∨ (offered ∧ next = committed + 1)) :
    committed ≤ next ∧ next ≤ 2048 ∧ next ≤ committed + 1 ∧
    (committed < next → offered) := by
  rcases allowed with same | ⟨ready, step⟩
  · subst next
    simp [bound]
  · have h := eligible ready
    exact ⟨by omega, by omega, by omega, fun _ => ready⟩

theorem direct80_window (made committed : ℕ)
    (lo : committed ≤ made) (fifo : made ≤ committed + 32 + 1)
    (limit : made ≤ 2048) :
    32 * (made - committed) ≤ 1056 ∧ 32 * committed ≤ 65536 := by omega

theorem direct80_budget :
    (2048 : ℕ) * 32 * 10000 = 655360000 ∧
    (32 : ℕ) * 32 * 10000 = 10240000 ∧
    (10000 : ℕ) / 5 = 2000 ∧
    (8 : ℕ) + 32 + 188 + 16 = 244 := by decide

-- 600 ticks at the configured 100 Hz, starting anywhere in a block.
-- The FIFO needs at least 19 free slots to cover this pause alone.
theorem direct80_pause (partialCount occupied : ℕ)
    (phase : partialCount < 32) (space : occupied ≤ 13) :
    18 ≤ (partialCount + 600) / 32 ∧ (partialCount + 600) / 32 ≤ 19 ∧
    occupied + (partialCount + 600) / 32 ≤ 32 := by omega

-- The interval filter excludes a repeated timestamp and any full extra
-- period. A passing late edge cannot round up to a missed slot.
theorem direct80_edge (previous now : ℕ)
    (lo : previous + 9500 ≤ now) (hi : now ≤ previous + 10500) :
    previous < now ∧ now < previous + 20000 ∧
    now - (previous + 10000) ≤ 500 ∧ (previous + 10000) - now ≤ 500 ∧
    (now - (previous + 10000)) / 10000 = 0 := by omega

theorem direct80_span :
    (65536 - 1 : ℕ) * 10000 = 655350000 ∧
    (500 : ℕ) + 655350000 / 10000 = 66035 := by decide

#print axioms direct80_edge
#print axioms direct80_span

#print axioms direct80_pause

#print axioms direct80_ack
#print axioms direct80_window
#print axioms direct80_budget

end SLOS
