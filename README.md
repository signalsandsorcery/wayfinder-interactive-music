# Wayfinder

**The interactive music director: nonlinear theme graphs, $N \times N$ transition matrices, pre-entry pickups, post-exit decay tails, and autonomous progression.**

Wayfinder is part of **Signals & Sorcery**, an ecosystem of MIT-licensed Rust audio components for building high-performance audio applications, interactive players, and DAWs.

**Status: Early prototype (`0.1.0`).** `TransitionGraph` and `Director` work with `orrery-time::TempoMap`, pass unit tests and `clippy -D warnings`, and build for desktop, `wasm32-unknown-unknown`, `aarch64-linux-android`, and `aarch64-apple-ios`.

## What it does

- **Themes & Transition Matrix:** Define musical themes ($A, B, C, \dots$) with `TempoMap`s, exit grids (`Grid::Beat`, `Grid::Bar`, `Grid::Bars`, custom cues, or immediate), and an $N \times N$ transition matrix.
- **Pre-Entry Pickups & Post-Exit Tails:** Start transition risers before the exit bar line and keep source reverb/decay tails alive while the destination theme enters on its downbeat.
- **Interactive & Autonomous:** Handle live user/game triggers (`Director::request_transition`) or run an `AutonomousPolicy` (weighted Markov progression) for passive screen-off listening.
- **Prefetch Hints:** `Director::prefetch_hints()` tells `Scriptorium` (`scriptorium-cache`) which transition bridges and destination themes are 1 hop away so their hot heads stay pinned in RAM.
- **Continuous Macros (RTPCs):** Map normalized `0.0..=1.0` parameters to sample-accurate `DirectorAction::SetMacroParam` ramps.

## Licence

MIT. See [LICENSE](LICENSE).
