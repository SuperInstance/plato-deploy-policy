# plato-deploy-policy

Sorts changes into three tiers from belief scores you supply, and counts
observation ticks. It deploys, measures and tests nothing itself.

| Tier | When | What you get |
|------|------|--------------|
| Live | composite score at or above 0.8 | no human needed |
| Monitored | at or above 0.5 | rollout starting at 5%, plus 10 points after every 50 clean ticks |
| Human-gated | below 0.5, under a floor, or bad input | a human must approve |

The composite is the geometric mean of confidence, trust and relevance.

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
```

The ledger lives in memory only.

## Install

```sh
cargo add plato-deploy-policy
```

## Version history

See [CHANGELOG.md](CHANGELOG.md).

## Licence

MIT
