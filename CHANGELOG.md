# Changelog

Changes to `wayfinder-music`, the crate published from this repository. It is before 1.0: a minor release may change the public
API.

## Unreleased

### Added

- **Saving and going on.** `Director::snapshot_state` and `JoinDirector::snapshot_state` give the exact state, `to_bytes` and
  `from_bytes` store it, and `restore_state` starts what has to sound. A state that does not fit the graph is refused.
- `seek` on both directors goes to a frame, and starts only what sounds there. The same seed gives the same way.
- `cursor_frame` on both directors: how far they have been advanced.
- **`no_std`.** The crate needs only `core` and `alloc` without its default feature `std`.
- `JoinDirector::set_seam` gives a place another seam while the song plays, for a song that begins before all of its sound is
  known. `JoinDirector::next_seam` says when the place that sounds meets itself, if that is how its pass ends.
- `JoinDirector::pending` says which change is pending, at which frame it comes, and whether the listener asked for it.
- **Several joins for one way.** `PlaceGraph::with_alternates` gives a pair of places further joins. Each time the way is taken
  another one plays: any the first time, then any but the last. Pairs that are the same two scenes remember it together.
  `JoinDirector::with_seed` decides the draw, and `JoinDirector::next_join` tells it beforehand. What is pending never changes because it is planned again. A saved state of such
  a song has a new version; the states of all other songs are the same bytes, and older ones are still read.
- `JoinDirector::seek` does not allocate where the given list has room for eight actions.

### Changed

- `DirectorAction::StartSegment` has a new field, `fade_in_frames`: how long the segment fades in where two cross. A `match`
  that names every field of it needs `..`.

### Fixed

- `Director`: a bridge with a pickup, chosen without a request when a theme ended, asked for a start in the past. The theme
  now plays once more, and the pickup begins before its next end.

## 0.2.0 (2026-12-24)

### Added

- `JoinDirector`, with `PlaceGraph`, `PlaceSpec`, `FrameJoin` and `Step`: scenes that are joined at exact frames.
- `Director::request`, which says what became of a request: queued, taken back, or refused, and why.
- `Director::stay` and `withdraw_stay` hold a theme for one more pass and take that back, `cancel_pending` takes a transition
  back, and `set_stay_limit` says how often a theme may be held.
- `Director::set_authored_edges_only`: a pair of themes with no edge is refused, not crossfaded.
- `ThemeId::END`.

### Changed

- `Director::request_transition` returns `WayfinderError::NotTaken` with the reason when a request is not taken. It returned
  `Ok` and did nothing.
- A transition is queued for an exit that its pickup fits before. It could be told too late to play its beginning.
- A bridge's start is given when its first frame is reached.
- `WayfinderError` has new variants: `NotTaken`, `InvalidPlace` and `InvalidJoin`.
- `DirectorSnapshot` has new public fields: `held_boundary`, `stays_used`, `pending_end` and `end_frame`.

## 0.1.0

First release: theme graphs, transition matrices, pickups, tails and autonomous progression.
