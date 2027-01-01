# plato-deploy-policy

A three-tier deployment classifier: three belief scores in `[0, 1]` map to
Live, Monitored (graduated rollout), or Human-Gated, and an in-memory ledger
counts clean observation ticks until a monitored rollout may widen. It
deploys, measures, and tests nothing itself.

## Why it exists

How much human attention does a change deserve, given how much you believe
in it? This crate answers with a threshold rule over a composite belief
score, plus a rollout schedule: start small, widen only after a fixed
number of clean observations per stage.

Negative space: it is not a deployment system, feature-flag service,
canary analyser, or approval workflow. It never touches a network, a
process, or a disk; acting on a tier, checking health, and calling
`rollback` are the caller's job. If you need statistical canary analysis,
use a metrics system; if you need persisted approvals, put this classifier
in front of your own store. Prior art is the tiered-trust model named in
the source (Oracle1's "Iron Sharpens Iron"); the thresholds below are
chosen constants, not fitted values, and no claim is made that 0.8/0.5 are
optimal for any fleet.

## Theory

For confidence `c`, trust `t`, relevance `r` in `[0, 1]`, the composite is
the geometric mean

```text
g = (c · t · r)^(1/3)
```

**Theorem (geometric mean penalises the weakest score).** For scores in
`[0, 1]`, `g ≤ (c+t+r)/3` (AM–GM), with equality iff `c = t = r`, and
`g = 0` iff any score is 0. So one near-zero score drags the composite
below any threshold even when the other two are perfect — the property the
tier rule relies on, and the reason an arithmetic mean is not used.

Classification under the default policy, in the order the code applies it:

1. **Validity gate.** Any score outside `[0, 1]` or non-finite, or an
   inapplicable policy (non-finite threshold/floor,
   `live_threshold < human_threshold`, `monitored_start_pct > 100`), is
   Human-Gated with `requires_human = true` and `rollout_pct = 0`.
2. **Floors.** `c < 0.3` or `t < 0.3` is Human-Gated regardless of `g`.
   There is **no floor on relevance**.
3. **Tiers.** `g ≥ 0.8` is Live (100%); `0.5 ≤ g < 0.8` is Monitored
   (starts at 5%); `g < 0.5` is Human-Gated (0%). Boundaries belong to the
   higher tier: `g = 0.8` exactly is Live, `g = 0.5` exactly is Monitored.

**Rollout schedule.** A monitored record widens by `monitored_increment`
(10 points by default) only after 50 ticks *at the current stage*; the
tick counter resets at each widening, so reaching 100% from 5% takes
10 stages × 50 = 500 clean ticks, not 50. This per-stage reset is pinned
by a sweep test over random start/increment pairs. Reaching 100% promotes
the record's tier to Live.

## Worked examples

All numbers below are asserted in the doctest or the unit tests.

- `(0.6, 0.6, 0.6)`: `g = 0.6`, Monitored at 5%. After 50 ticks, 15%.
- `(0.9, 0.9, 0.2)`: `g = 0.162^(1/3) ≈ 0.545`, Monitored — relevance has
  no floor, so a change judged mostly irrelevant still rolls out if
  confidence and trust are high. Callers who disagree must gate relevance
  themselves.
- `(1.0, 1.0, 0.512)`: `g = 0.8` exactly, Live.
- `(0.2, 0.9, 0.9)`: `g ≈ 0.545` would be Monitored, but the confidence
  floor (0.3) makes it Human-Gated. Floors are checked before tiers.

```rust
use plato_deploy_policy::{DeployLedger, DeployPolicy, Tier};

let mut ledger = DeployLedger::new(DeployPolicy::default());
let (id, decision) = ledger.submit(0.6, 0.6, 0.6);
assert_eq!(decision.tier, Tier::Monitored);

// One tick per check that found nothing wrong.
for _ in 0..50 {
    ledger.tick(id);
}
assert_eq!(ledger.status(id).unwrap().rollout_pct, 15);

// Your checks found a problem.
ledger.rollback(id);
assert_eq!(ledger.active_count(), 0);
```

## API guide

Install:

```toml
[dependencies]
plato-deploy-policy = "0.2.1"
```

- `DeployPolicy::default()` / `DeployPolicy::new(live, human)` — thresholds
  0.8/0.5, start 5%, increment 10, floors 0.3/0.3 by default; all fields
  are public and may be set directly.
- `policy.classify(c, t, r) -> DeployDecision` — pure, O(1), never panics;
  bad input is a Human-Gated decision, not an error. `DeployDecision`
  carries `tier`, the three scores, a human-readable `reason`,
  `requires_human`, and `rollout_pct`; `is_auto()` and
  `deployment_percentage()` (Live 100, Monitored `rollout_pct`,
  Human-Gated 0) derive from it.
- `policy.promote(pct, ticks) -> Option<u8>` — `None` if `pct` is 0 or
  ≥ 100 or `ticks < 50`; otherwise `min(pct + increment, 100)`.
- `policy.demote(pct) -> Option<u8>` — resets to the start percentage, or
  `None` at/below it. Note: the ledger never calls `demote`; it is a
  helper for callers running their own schedule.
- `DeployLedger::new(policy)`, `submit(c, t, r) -> (u64, DeployDecision)`
  — ids are sequential from 1. `tick(id) -> Option<u8>` returns the new
  percentage only on the tick that widens a monitored rollout; unknown or
  rolled-back ids return `None`. Ticking a Live or Human-Gated record
  counts ticks but never promotes it. `rollback(id) -> bool` flags the
  record (its `rollout_pct` is left unchanged; exclusion is via
  `active_count`/`by_tier`). `status(id) -> Option<&DeployRecord>`,
  `by_tier(tier) -> Vec<&DeployRecord>` (sorted by id, rolled-back
  excluded), `active_count()`, `rollback_count()`.
- `Tier::name()`, `risk_level()` (1/2/3), `minimum_observation_ticks()`
  (10/50/100; only the Monitored value, 50, is used by the schedule).

Failure modes: there are no `Result`s and no panics in library paths.
Every refusal is expressed as Human-Gated or `None`, enumerated above.

## Limitations

- In-memory only: no persistence, no `serde`, no sharing between
  processes. A restart loses every record and restarts ids at 1.
- Scores are `f32`; the composite uses `powf(1/3)`, so a composite that
  mathematically equals a threshold can land one ulp below it for inputs
  other than the exact cases tested. Treat near-threshold scores as
  belonging to either adjacent tier.
- `deployed_at`/`promoted_at` are nanoseconds since the Unix epoch cast
  to `u64` (0 if the system clock is before the epoch); they are labels,
  not a monotonic clock.
- No relevance floor, no per-tier observation requirement for Live or
  Human-Gated records, and `demote` is not wired into the ledger.
- Thresholds and floors are unvalidated constants. The crate proves the
  rule is applied as stated; it does not prove the rule is wise.

## Not this? Look next

- Need the belief scores themselves? This crate consumes three `f32`s; it
  computes none of them. A belief-scoring crate (e.g. the PLATO unified
  belief line) or your own metrics must supply confidence/trust/relevance.
- Need actual rollout mechanics (traffic shifting, flag evaluation)? Use
  a feature-flag or deployment system; this crate only returns a tier and
  a percentage.
- Need the full PLATO runtime that embeds a copy of this policy? See
  [plato-kernel](https://crates.io/crates/plato-kernel) — a binary, not a
  library; it carries its own internal `deploy_policy` module.

## Goes with

Recipe: belief scorer → `classify`/`submit` (three `f32` in `[0, 1]`) →
your deployer acts on `deployment_percentage()` → your health checks call
`tick(id)` per clean observation or `rollback(id)` on regression →
`by_tier`/`active_count` for reporting. The shared types are `Tier`,
`DeployDecision`, and `DeployRecord`; there is no wire format.

## Help improve / expand

- Add a relevance floor as a policy field with the same validity-gate
  treatment as the other floors; pin `(0.9, 0.9, 0.2)` behaviour in a test
  either way. Done when `cargo test` passes with the new test.
- Wire `demote` into the ledger as a `regress(id)` operation, or delete
  it; an unused public helper is a routing trap for minimal agents.
- Add optional `serde` derives behind a feature so ledgers can persist;
  the invariant to pin is a round-trip of `DeployRecord` with
  `rolled_back = true`.

## References

- Oracle1, "Iron Sharpens Iron" tiered trust model (named in the source
  as the design inspiration; thresholds are this crate's constants).
- AM–GM inequality: any standard analysis text, e.g. Rudin, *Principles
  of Mathematical Analysis*, 3rd ed., 1976, Ch. 3.

## License

MIT
