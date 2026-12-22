//! A song of one scene: a graph with one theme, no bridge and no edge.

use std::sync::Arc;

use orrery_time::{Grid, MeterChange, PPQ, TempoChange, TempoMap};
use wayfinder::{
    Director, DirectorAction, RequestAccepted, RequestRefusal, SegmentRef, StayRefusal, SyncRule,
    ThemeId, ThemeSpec, TransitionGraph,
};

/// Four bars of 4/4 at 120 BPM and 48 kHz.
const PASS: u64 = 384_000;
const ONLY: SegmentRef = SegmentRef::Theme(ThemeId(1));

fn director() -> Director {
    let tempo = [TempoChange::new(0, 120_000)];
    let map = TempoMap::new(48_000, &tempo, &[MeterChange::new(0, 4, 4)]).unwrap();
    let theme = ThemeSpec {
        id: ThemeId(1),
        tempo_map: Arc::new(map),
        length_ticks: 16 * PPQ,
        exit_cues: vec![],
        post_exit_tail_frames: 24_000,
        default_sync: SyncRule::Grid(Grid::Bar),
        autonomous: None,
    };
    let graph = TransitionGraph::new(ThemeId(1), vec![theme], vec![], vec![], vec![]).unwrap();
    let mut director = Director::new(graph, 1);
    director.set_authored_edges_only(true);
    director.set_stay_limit(1);
    director
}

fn starts(director: &mut Director, horizon: u64) -> Vec<u64> {
    let mut actions = Vec::new();
    director.advance_to(horizon, &mut actions);
    let starts = actions.into_iter().filter_map(|action| match action {
        DirectorAction::StartSegment {
            segment, at_frame, ..
        } => {
            assert_eq!(segment, ONLY);
            Some(at_frame)
        }
        _ => None,
    });
    starts.collect()
}

#[test]
fn the_only_scene_repeats_without_a_gap() {
    let mut director = director();
    let passes: Vec<u64> = (0..=4).map(|pass| pass * PASS).collect();
    assert_eq!(starts(&mut director, 4 * PASS + 1), passes);
}

#[test]
fn it_takes_one_stay_and_goes_on() {
    let mut director = director();
    starts(&mut director, 100_000);
    assert_eq!(director.stay(100_000).unwrap().held_boundary, Some(PASS));
    assert_eq!(director.stay(100_001), Err(StayRefusal::AlreadyHeld));
    assert_eq!(starts(&mut director, PASS + 1), [PASS]);
    assert_eq!(director.stay(PASS + 1), Err(StayRefusal::Spent));
    assert_eq!(starts(&mut director, 2 * PASS + 1), [2 * PASS]);
}

#[test]
fn a_request_for_itself_changes_nothing_and_another_scene_is_unknown() {
    let mut director = director();
    starts(&mut director, 100_000);
    let before = director.snapshot();
    assert_eq!(
        director.request(ThemeId(1), 100_000),
        Ok(RequestAccepted::AlreadyPlaying)
    );
    assert_eq!(
        director.request(ThemeId(2), 100_000),
        Err(RequestRefusal::UnknownTheme)
    );
    assert_eq!(director.snapshot(), before);
}
