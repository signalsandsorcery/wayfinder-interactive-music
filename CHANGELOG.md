# Changelog

Changes to `wayfinder-music`, the crate published from this repository. It is before 1.0: a minor release may change the public
API.

## Unreleased

### Added

- `JoinDirector::set_seam` gives a place another seam while the song plays, for a song that begins before all of its sound is
  known. `JoinDirector::next_seam` says when the place that sounds meets itself, if that is how its pass ends.
- `JoinDirector::seek` does not allocate where the given list has room for eight actions.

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
