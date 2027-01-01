//! `wayfinder`: the interactive music director for nonlinear audio.
//!
//! Between "a song has three themes A, B, C and transitions between them" and "which segment starts on frame 96,000,
//! when does the bridge pickup start, and how long does theme A's reverb tail decay?" sits `wayfinder`.
//!
//! - **Theme graph & transition matrix:** Themes with `TempoMap`s, exit grids (`Grid::Beat`, `Grid::Bar`,
//!   `Grid::Bars`, custom cues, or immediate), pre-entry pickups, and post-exit decay tails.
//! - **Interactive & autonomous:** Handles explicit user/game triggers (`request_transition`) *and* autonomous
//!   weighted progression rules for passive listening (such as screen-off pocket playback).
//! - **Stay:** `stay` takes back a pending transition before its own audio begins and holds the theme for one
//!   more pass; `cancel_pending` and `withdraw_stay` are its two halves.
//! - **Answered requests:** `request` is `request_transition` with an answer: what was queued, or why not.
//! - **Frame-exact joins:** `JoinDirector` plays a `PlaceGraph`: one place per row of an arrangement, joined at
//!   frames through clips that play whole, so a song cut at any frame plays sample for sample. Stay, answered
//!   requests and a finish work as above; the host renders to `next_change` and never gets more than four actions.
//! - **Continuous macros (RTPCs):** Maps named macro parameters (`0.0..=1.0`) to target stem/bus gains or filters.
//! - **Zero unsafe code** and **deterministic**: depends only on `orrery-time`.
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::print_stderr, clippy::print_stdout)]

extern crate alloc;

mod director;
mod error;
mod graph;
mod places;

pub use director::{
    Director, DirectorAction, DirectorSnapshot, DirectorState, RequestAccepted, RequestRefusal,
    StayAccepted, StayRefusal,
};
pub use error::WayfinderError;
pub use graph::{
    AutonomousEdge, AutonomousPolicy, BridgeId, BridgeSpec, MacroId, MacroTarget, SegmentRef,
    SyncRule, ThemeId, ThemeSpec, TransitionEdge, TransitionGraph, TransitionKind,
};
pub use places::{
    Alternates, FrameJoin, JoinDirector, JoinDirectorState, PendingChange, PlaceGraph, PlaceSpec,
    Step,
};
