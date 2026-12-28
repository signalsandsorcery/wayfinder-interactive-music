use std::sync::Arc;

use orrery_time::{Grid, MeterChange, PPQ, TempoChange, TempoMap};
use wayfinder::{
    AutonomousEdge, AutonomousPolicy, BridgeId, BridgeSpec, Director, DirectorAction,
    DirectorState, FrameJoin, JoinDirector, JoinDirectorState, PlaceGraph, PlaceSpec, SegmentRef,
    Step, SyncRule, ThemeId, ThemeSpec, TransitionEdge, TransitionGraph, TransitionKind,
    WayfinderError,
};

fn build_nonlinear_graph() -> TransitionGraph {
    let map = Arc::new(
        TempoMap::new(
            48_000,
            &[TempoChange::new(0, 120_000)],
            &[MeterChange::new(0, 4, 4)],
        )
        .unwrap(),
    );
    let two_bars = 8 * PPQ; // 4 s = 192_000 frames at 120 BPM / 48 kHz
    let one_bar = 4 * PPQ; // 2 s = 96_000 frames
    let one_beat = PPQ; // 0.5 s = 24_000 frames

    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: two_bars,
            exit_cues: vec![],
            post_exit_tail_frames: 4_800,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 2,
                next: vec![
                    AutonomousEdge {
                        to: ThemeId(2),
                        weight: 60,
                    },
                    AutonomousEdge {
                        to: ThemeId(3),
                        weight: 40,
                    },
                ],
            }),
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: two_bars,
            exit_cues: vec![],
            post_exit_tail_frames: 4_800,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 2,
                next: vec![AutonomousEdge {
                    to: ThemeId(3),
                    weight: 100,
                }],
            }),
        },
        ThemeSpec {
            id: ThemeId(3),
            tempo_map: map.clone(),
            length_ticks: two_bars,
            exit_cues: vec![],
            post_exit_tail_frames: 4_800,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 2,
                next: vec![AutonomousEdge {
                    to: ThemeId(1),
                    weight: 100,
                }],
            }),
        },
    ];

    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map,
        length_ticks: one_bar,
        pre_entry_ticks: one_beat,
        post_exit_tail_frames: 2_400,
    }];

    let edges = vec![
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Bridge(BridgeId(10)),
        },
        TransitionEdge {
            from: ThemeId(2),
            to: ThemeId(3),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 2_048,
            },
        },
        TransitionEdge {
            from: ThemeId(3),
            to: ThemeId(1),
            sync: Some(SyncRule::ThemeEnd),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 1_024,
            },
        },
    ];

    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

#[test]
fn director_state_binary_roundtrip_and_future_continuity() {
    let graph = build_nonlinear_graph();
    let mut reference = Director::new(graph.clone(), 0xCAFE_BABE);
    let mut actions_ref = Vec::new();

    // Advance partway into bar 1, queue interactive transition to Theme 2 (uses Bridge 10 with 24_000-frame pickup)
    reference.advance_to(30_000, &mut actions_ref);
    reference.request_transition(ThemeId(2), 30_000).unwrap();
    // Bridge 10 exits at bar boundary 96_000, pickup starts at 72_000. Advance into middle of bridge (110_000).
    actions_ref.clear();
    reference.advance_to(110_000, &mut actions_ref);

    let state = reference.snapshot_state();
    assert_eq!(state.cursor_frame(), 110_000);
    let encoded = state.to_bytes();
    let decoded = DirectorState::from_bytes(&encoded).unwrap();
    assert_eq!(state, decoded);

    // Restore into a fresh director and verify immediate resume action + identical future timeline
    let mut restored = Director::new(graph.clone(), 1);
    let mut resume_actions = Vec::new();
    restored
        .restore_state(&decoded, &mut resume_actions)
        .unwrap();
    assert_eq!(
        resume_actions,
        vec![DirectorAction::StartSegment {
            segment: SegmentRef::Bridge(BridgeId(10)),
            at_frame: 110_000,
            source_offset_frames: 110_000 - 72_000,
            fade_in_frames: 0,
        }]
    );

    // Now advance both directors for 20 minutes of autonomous transitions and compare action-for-action!
    let mut future_ref = Vec::new();
    let mut future_restored = Vec::new();
    for step in 1..=400 {
        let horizon = 110_000 + step * 144_000;
        reference.advance_to(horizon, &mut future_ref);
        restored.advance_to(horizon, &mut future_restored);
    }
    assert_eq!(future_ref, future_restored);
    assert!(future_ref.len() > 80);
}

#[test]
fn director_state_rejects_corrupt_bytes_and_unknown_segments() {
    assert!(matches!(
        DirectorState::from_bytes(b"NOPE"),
        Err(WayfinderError::InvalidState(_))
    ));
    let graph = build_nonlinear_graph();
    let mut dir = Director::new(graph, 7);
    let mut out = Vec::new();
    dir.advance_to(12_000, &mut out);
    let mut bytes = dir.snapshot_state().to_bytes();
    // Trailing garbage rejected
    bytes.push(0xFF);
    assert!(matches!(
        DirectorState::from_bytes(&bytes),
        Err(WayfinderError::InvalidState(_))
    ));
    bytes.pop();
    // Truncation rejected
    assert!(matches!(
        DirectorState::from_bytes(&bytes[..bytes.len() - 3]),
        Err(WayfinderError::InvalidState(_))
    ));

    // Restoring into a graph without ThemeId(2) when pending ThemeId(2) is rejected cleanly
    dir.request_transition(ThemeId(2), 12_000).unwrap();
    let pending_bytes = dir.snapshot_state().to_bytes();
    let pending_state = DirectorState::from_bytes(&pending_bytes).unwrap();

    let map = Arc::new(
        TempoMap::new(
            48_000,
            &[TempoChange::new(0, 120_000)],
            &[MeterChange::new(0, 4, 4)],
        )
        .unwrap(),
    );
    let one_theme_graph = TransitionGraph::new(
        ThemeId(1),
        vec![ThemeSpec {
            id: ThemeId(1),
            tempo_map: map,
            length_ticks: 8 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 0,
            default_sync: SyncRule::ThemeEnd,
            autonomous: None,
        }],
        vec![],
        vec![],
        vec![],
    )
    .unwrap();
    let mut small_dir = Director::new(one_theme_graph, 7);
    assert_eq!(
        small_dir.restore_state(&pending_state, &mut out),
        Err(WayfinderError::UnknownTheme(ThemeId(2)))
    );
}

#[test]
fn director_seek_matches_continuous_autonomous_play_and_fast_skips_infinite_loops() {
    let graph = build_nonlinear_graph();
    let target = 1_234_567;

    let mut continuous = Director::new(graph.clone(), 42);
    let mut scratch = Vec::new();
    continuous.advance_to(target, &mut scratch);

    let mut sought = Director::new(graph, 42);
    let mut seek_actions = Vec::new();
    sought.seek(target, &mut seek_actions);

    assert_eq!(continuous.snapshot(), sought.snapshot());
    assert!(!seek_actions.is_empty());

    // Subsequent actions after `target` must match bit-for-bit
    let mut next_cont = Vec::new();
    let mut next_sought = Vec::new();
    continuous.advance_to(target + 2_000_000, &mut next_cont);
    sought.advance_to(target + 2_000_000, &mut next_sought);
    assert_eq!(next_cont, next_sought);

    // Multi-hour O(1) seek on an infinite loop theme
    let map = Arc::new(
        TempoMap::new(
            48_000,
            &[TempoChange::new(0, 120_000)],
            &[MeterChange::new(0, 4, 4)],
        )
        .unwrap(),
    );
    let loop_graph = TransitionGraph::new(
        ThemeId(1),
        vec![ThemeSpec {
            id: ThemeId(1),
            tempo_map: map,
            length_ticks: 4 * PPQ, // 96_000 frames
            exit_cues: vec![],
            post_exit_tail_frames: 0,
            default_sync: SyncRule::ThemeEnd,
            autonomous: None,
        }],
        vec![],
        vec![],
        vec![],
    )
    .unwrap();
    let mut loop_dir = Director::new(loop_graph, 99);
    let mut loop_out = Vec::new();
    let huge_frame = 96_000 * 1_000_000 + 12_345;
    loop_dir.seek(huge_frame, &mut loop_out);
    assert_eq!(
        loop_out,
        vec![DirectorAction::StartSegment {
            segment: SegmentRef::Theme(ThemeId(1)),
            at_frame: huge_frame,
            source_offset_frames: 12_345,
            fade_in_frames: 0,
        }]
    );
}

#[test]
fn join_director_state_roundtrip_and_seek() {
    let places = vec![
        PlaceSpec {
            id: ThemeId(1),
            frames: 10_000,
            seam: FrameJoin::cut(10_000, 0),
            stay: Some(FrameJoin::cut(8_000, 2_000)),
            end: None,
            next: Step::To(ThemeId(2)),
        },
        PlaceSpec {
            id: ThemeId(2),
            frames: 12_000,
            seam: FrameJoin::cut(12_000, 0),
            stay: None,
            end: Some(FrameJoin {
                leave_frame: 12_000,
                clip: Some((BridgeId(99), 3_000)),
                enter_frame: 0,
            }),
            next: Step::Loop,
        },
    ];
    let joins = vec![(
        ThemeId(1),
        ThemeId(2),
        FrameJoin {
            leave_frame: 10_000,
            clip: Some((BridgeId(50), 4_000)),
            enter_frame: 1_000,
        },
    )];
    let graph = PlaceGraph::new(ThemeId(1), None, 500, places, joins).unwrap();

    let mut dir = JoinDirector::new(graph.clone());
    let mut out = Vec::new();
    // Advance into the join clip between Place 1 and Place 2 (10_000..14_000) at frame 11_500
    dir.advance_to(10_000, &mut out);
    dir.advance_to(11_500, &mut out);
    // Queue finish while inside the join clip!
    dir.finish(11_500).unwrap();

    let snap = dir.snapshot_state();
    let bytes = snap.to_bytes();
    let decoded = JoinDirectorState::from_bytes(&bytes).unwrap();
    assert_eq!(snap, decoded);

    let mut restored = JoinDirector::new(graph.clone());
    let mut resume = Vec::new();
    restored.restore_state(&decoded, &mut resume).unwrap();
    assert_eq!(
        resume,
        vec![DirectorAction::StartSegment {
            segment: SegmentRef::Bridge(BridgeId(50)),
            at_frame: 11_500,
            source_offset_frames: 1_500,
            fade_in_frames: 0,
        }]
    );

    let mut rest_ref = Vec::new();
    let mut rest_new = Vec::new();
    dir.advance_to(50_000, &mut rest_ref);
    restored.advance_to(50_000, &mut rest_new);
    assert_eq!(rest_ref, rest_new);

    // Seek directly into Place 2 after multiple loops (14_000 + 11_000 + 12_000 * 500 + 777)
    let mut seeker = JoinDirector::new(graph);
    let mut seek_out = Vec::new();
    let target = 14_000 + 11_000 + 12_000 * 500 + 777;
    seeker.seek(target, &mut seek_out);
    assert_eq!(
        seek_out,
        vec![DirectorAction::StartSegment {
            segment: SegmentRef::Theme(ThemeId(2)),
            at_frame: target,
            source_offset_frames: 777,
            fade_in_frames: 0,
        }]
    );
}
