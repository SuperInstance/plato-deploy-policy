# Changelog

## 0.2.0

- Each rollout stage is now observed for 50 ticks. Before, every tick after the
  first 50 added another step, so a change reached 100% after 59 ticks.
  `ticks_observed` now counts the current stage.
- Scores outside 0.0-1.0 or not a number, and policies that cannot be applied,
  go to a human. Before, a score of 10 could deploy without one.
- `promote` returns `None` at 0% and at 100%.
- `by_tier` is ordered by id.
- Documentation no longer claims testing, shadow mode or persistence.
