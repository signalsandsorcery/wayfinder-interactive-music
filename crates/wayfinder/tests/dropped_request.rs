//! A request the director does not take is an error, never an `Ok` that means nothing.

use std::sync::Arc;

use orrery_time::{Grid, MeterChange, PPQ, TempoChange, TempoMap};
use wayfinder::{
    BridgeId, BridgeSpec, Director, RequestRefusal, SyncRule, ThemeId, ThemeSpec, TransitionEdge,
    TransitionGraph, TransitionKind, WayfinderError,
};

/// Three themes of four bars at 120 BPM (a bar is 96,000 frames). A bridge of one bar leads from the first to the
/// second, with a pickup of one beat.
fn director() -> Director {
    let map = Arc::new(
        TempoMap::new(
            48_000,
            &[TempoChange::new(0, 120_000)],
            &[MeterChange::new(0, 4, 4)],
        )
        .unwrap(),
    );
    let theme = |id| ThemeSpec {
        id: ThemeId(id),
        tempo_map: map.clone(),
        length_ticks: 16 * PPQ,
        exit_cues: vec![],
        post_exit_tail_frames: 0,
        default_sync: SyncRule::Grid(Grid::Bar),
        autonomous: None,
    };
    let bridge = BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 4 * PPQ,
        pre_entry_ticks: PPQ,
        post_exit_tail_frames: 0,
    };
    let edge = TransitionEdge {
        from: ThemeId(1),
        to: ThemeId(2),
        sync: None,
        kind: TransitionKind::Bridge(BridgeId(10)),
    };
    let themes = vec![theme(1), theme(2), theme(3)];
    let graph = TransitionGraph::new(ThemeId(1), themes, vec![bridge], vec![edge], vec![]).unwrap();
    Director::new(graph, 1)
}

#[test]
fn a_request_while_a_bridge_plays_is_an_error_and_can_be_made_again() {
    let mut director = director();
    director.request_transition(ThemeId(2), 0).unwrap();
    let mut actions = Vec::new();
    director.advance_to(120_000, &mut actions);
    let before = director.snapshot();
    assert_eq!(
        director.request_transition(ThemeId(3), 120_000),
        Err(WayfinderError::NotTaken(RequestRefusal::InTransition))
    );
    assert_eq!(director.snapshot(), before);

    // Kept by the caller and made again once the second theme plays, it is taken.
    director.advance_to(200_000, &mut actions);
    director.request_transition(ThemeId(3), 200_000).unwrap();
    assert_eq!(director.snapshot().pending_theme, Some(ThemeId(3)));
}

#[test]
fn a_request_after_the_pickup_was_given_out_is_an_error() {
    let mut director = director();
    director.request_transition(ThemeId(2), 0).unwrap();
    // The pickup starts at 72,000, a beat before the bar.
    director.advance_to(80_000, &mut Vec::new());
    assert_eq!(
        director.request_transition(ThemeId(3), 80_000),
        Err(WayfinderError::NotTaken(RequestRefusal::TooLate))
    );
    assert_eq!(director.request_transition(ThemeId(2), 80_000), Ok(()));
    assert_eq!(director.snapshot().pending_theme, Some(ThemeId(2)));
}
