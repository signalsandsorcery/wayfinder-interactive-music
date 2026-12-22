# Wayfinder

<p align="center">
  <img src="docs/images/wayfinder.png" alt="A celestial compass connects branching musical paths" width="540">
</p>

**The interactive music director: nonlinear theme graphs, $N \times N$ transition matrices, pre-entry pickups, post-exit decay tails, and autonomous progression.**

Wayfinder is part of [Signals & Sorcery](https://signalsandsorcery.com/), a platform for creating and playing interactive music. It decides how the [Minstrel](https://github.com/signalsandsorcery/minstrel-audio-player) player moves between the parts of a song, and it works on its own in a game or any application that needs adaptive music.

**Status: Early Rust library prototype.** The workspace contains `TransitionGraph` and `Director`. Player and device integration are handled by [Minstrel](https://github.com/signalsandsorcery/minstrel-audio-player) and [Aethergate](https://github.com/signalsandsorcery/aethergate-audio-platform).

[Library source](crates/wayfinder/) · [Component catalog](https://signalsandsorcery.com/components/) · [Grimoire](https://github.com/signalsandsorcery/grimoire-daw-engine)

## What it does

- **Themes & Transition Matrix:** Define musical themes ($A, B, C, \dots$) with [Orrery](https://github.com/signalsandsorcery/orrery-musical-time) tempo maps, exit grids (`Grid::Beat`, `Grid::Bar`, `Grid::Bars`, custom cues, or immediate), and an $N \times N$ transition matrix.
- **Pre-Entry Pickups & Post-Exit Tails:** Start transition risers before the exit bar line and keep source reverb/decay tails alive while the destination theme enters on its downbeat.
- **Interactive & Autonomous:** Handle live user/game triggers (`Director::request_transition`) or run an `AutonomousPolicy` (weighted Markov progression) for passive screen-off listening.
- **Prefetch Hints:** `Director::prefetch_hints()` gives [Scriptorium](https://github.com/signalsandsorcery/scriptorium-audio-media) which transition bridges and destination themes are 1 hop away so their hot heads stay pinned in RAM.
- **Continuous Macros (RTPCs):** Map normalized `0.0..=1.0` parameters to sample-accurate `DirectorAction::SetMacroParam` ramps.

## Lab and Minstrel roadmap

The first export phase uses a directed graph of scenes within one song, with Silence as an entrance and exit endpoint and rendered audio on authored transitions. The second phase adds song-to-song routes and direct scene links across songs, addressed by stable identities. Lab owns authoring and export completeness. Minstrel resolves file destinations and supplies them to the playback director. [Interactive format](https://github.com/signalsandsorcery/runepact-contract)

## Licence

MIT. See [LICENSE](LICENSE).
