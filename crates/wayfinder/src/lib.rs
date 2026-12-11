//! `wayfinder`: the interactive music director for nonlinear audio.
//!
//! Between "a song has three themes A, B, C and transitions between them" and "which segment starts on frame 96,000,
//! when does the bridge pickup start, and how long does theme A's reverb tail decay?" sits `wayfinder`.
//!
//! - **Theme graph & transition matrix:** Themes with `TempoMap`s, exit grids (`Grid::Beat`, `Grid::Bar`,
//!   `Grid::Bars`, custom cues, or immediate), pre-entry pickups, and post-exit decay tails.
//! - **Interactive & autonomous:** Handles explicit user/game triggers (`request_transition`) *and* autonomous
//!   weighted progression rules for passive listening (such as screen-off pocket playback).
//! - **Continuous macros (RTPCs):** Maps named macro parameters (`0.0..=1.0`) to target stem/bus gains or filters.
//! - **Zero unsafe code** and **deterministic**: depends only on `orrery-time`.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::print_stderr, clippy::print_stdout)]

mod director;
mod error;
mod graph;

pub use director::{Director, DirectorAction, DirectorSnapshot};
pub use error::WayfinderError;
pub use graph::{
    AutonomousEdge, AutonomousPolicy, BridgeId, BridgeSpec, MacroId, MacroTarget, SegmentRef,
    SyncRule, ThemeId, ThemeSpec, TransitionEdge, TransitionGraph, TransitionKind,
};
