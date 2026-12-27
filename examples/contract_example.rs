// Compile-verified copy of the CONTRACT.md example.
fn main() {
    use plato_deploy_policy::{DeployPolicy, Tier};
    let policy = DeployPolicy::new(0.8, 0.4);
    let d = policy.classify(0.95, 0.95, 0.95);
    assert_eq!(d.tier, Tier::Live);
    assert!(d.is_auto() && d.deployment_percentage() == 100);
}
