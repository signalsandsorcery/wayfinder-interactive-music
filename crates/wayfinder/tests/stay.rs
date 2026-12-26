//! Stay, cancel, withdraw and the answered request against the cases of the reference model.
//! Generated, then laid out by `cargo fmt`: do not edit the cases here.

use std::sync::Arc;

use orrery_time::{Grid, MeterChange, PPQ, TempoChange, TempoMap};
use wayfinder::{
    AutonomousEdge, AutonomousPolicy, BridgeId, BridgeSpec, Director, DirectorAction,
    DirectorSnapshot, RequestAccepted, RequestRefusal, SegmentRef, StayAccepted, StayRefusal,
    SyncRule, ThemeId, ThemeSpec, TransitionEdge, TransitionGraph, TransitionKind,
};

/// 120 BPM in 4/4 at 48 kHz: a beat is 24,000 frames and a bar 96,000.
fn map() -> Arc<TempoMap> {
    Arc::new(
        TempoMap::new(
            48_000,
            &[TempoChange::new(0, 120_000)],
            &[MeterChange::new(0, 4, 4)],
        )
        .unwrap(),
    )
}

fn start(segment: SegmentRef, at_frame: u64) -> DirectorAction {
    DirectorAction::StartSegment {
        segment,
        at_frame,
        source_offset_frames: 0,
        fade_in_frames: 0,
    }
}

fn start_fade(segment: SegmentRef, at_frame: u64, fade_in_frames: u64) -> DirectorAction {
    DirectorAction::StartSegment {
        segment,
        at_frame,
        source_offset_frames: 0,
        fade_in_frames,
    }
}

fn stop(segment: SegmentRef, at_frame: u64, tail_frames: u64) -> DirectorAction {
    DirectorAction::StopSegment {
        segment,
        at_frame,
        tail_frames,
    }
}

fn advance(d: &mut Director, horizon: u64) -> Vec<DirectorAction> {
    let mut out = Vec::new();
    d.advance_to(horizon, &mut out);
    out
}

fn snap(
    active: SegmentRef,
    current: u32,
    pending: Option<u32>,
    loop_count: u32,
    held_boundary: Option<u64>,
    stays_used: u32,
) -> DirectorSnapshot {
    DirectorSnapshot {
        active,
        current_theme: ThemeId(current),
        pending_theme: pending.map(ThemeId),
        loop_count,
        held_boundary,
        stays_used,
        pending_end: false,
        end_frame: None,
    }
}

/// Drives the director as a player does: one block at a time, each request made at the first frame of the
/// first block at or after its moment. No action may be for a frame before the block it is given in.
fn in_blocks(
    graph: TransitionGraph,
    asks: &[(u64, u32)],
    end: u64,
    block: u64,
) -> Vec<DirectorAction> {
    let mut d = Director::new(graph, 0x2a);
    let mut all = Vec::new();
    let mut next = 0;
    let mut at = 0;
    while at < end {
        while next < asks.len() && asks[next].0 <= at {
            let _ = d.request(ThemeId(asks[next].1), at);
            next += 1;
        }
        let out = advance(&mut d, at + block);
        for action in &out {
            let frame = match action {
                DirectorAction::StartSegment { at_frame, .. }
                | DirectorAction::StopSegment { at_frame, .. } => *at_frame,
                _ => at,
            };
            assert!(
                frame >= at,
                "{action:?} was announced in the block from {at}: too late to play"
            );
        }
        all.extend(out);
        at += block;
    }
    all
}

fn graph_bridge() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 4 * PPQ,
        pre_entry_ticks: 0,
        post_exit_tail_frames: 12_000,
    }];
    let edges = vec![
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            sync: None,
            kind: TransitionKind::Bridge(BridgeId(10)),
        },
        TransitionEdge {
            from: ThemeId(2),
            to: ThemeId(1),
            sync: None,
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
    ];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_pickup() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 4 * PPQ,
        pre_entry_ticks: PPQ,
        post_exit_tail_frames: 12_000,
    }];
    let edges = vec![TransitionEdge {
        from: ThemeId(1),
        to: ThemeId(2),
        sync: None,
        kind: TransitionKind::Bridge(BridgeId(10)),
    }];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_crossfade() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![];
    let edges = vec![TransitionEdge {
        from: ThemeId(2),
        to: ThemeId(1),
        sync: None,
        kind: TransitionKind::Crossfade {
            crossfade_frames: 24_000,
        },
    }];
    TransitionGraph::new(ThemeId(2), themes, bridges, edges, vec![]).unwrap()
}

fn graph_moves_on() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 1,
                next: vec![AutonomousEdge {
                    to: ThemeId(2),
                    weight: 100,
                }],
            }),
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 1,
                next: vec![AutonomousEdge {
                    to: ThemeId(1),
                    weight: 1,
                }],
            }),
        },
    ];
    let bridges = vec![];
    let edges = vec![
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            sync: None,
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(2),
            to: ThemeId(1),
            sync: None,
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
    ];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_wanders() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 12_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 3,
                next: vec![
                    AutonomousEdge {
                        to: ThemeId(2),
                        weight: 2,
                    },
                    AutonomousEdge {
                        to: ThemeId(3),
                        weight: 1,
                    },
                ],
            }),
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 12_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 3,
                next: vec![
                    AutonomousEdge {
                        to: ThemeId(3),
                        weight: 2,
                    },
                    AutonomousEdge {
                        to: ThemeId(1),
                        weight: 1,
                    },
                ],
            }),
        },
        ThemeSpec {
            id: ThemeId(3),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 12_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: Some(AutonomousPolicy {
                min_loops: 1,
                max_loops: 3,
                next: vec![
                    AutonomousEdge {
                        to: ThemeId(1),
                        weight: 2,
                    },
                    AutonomousEdge {
                        to: ThemeId(2),
                        weight: 1,
                    },
                ],
            }),
        },
    ];
    let bridges = vec![];
    let edges = vec![
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(3),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(2),
            to: ThemeId(1),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(2),
            to: ThemeId(3),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(3),
            to: ThemeId(1),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(3),
            to: ThemeId(2),
            sync: Some(SyncRule::Grid(Grid::Bar)),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
    ];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_theme_end() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::ThemeEnd,
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![];
    let edges = vec![TransitionEdge {
        from: ThemeId(1),
        to: ThemeId(2),
        sync: None,
        kind: TransitionKind::Crossfade {
            crossfade_frames: 24_000,
        },
    }];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_three() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(3),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 4 * PPQ,
        pre_entry_ticks: PPQ,
        post_exit_tail_frames: 12_000,
    }];
    let edges = vec![
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            sync: None,
            kind: TransitionKind::Bridge(BridgeId(10)),
        },
        TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(3),
            sync: None,
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
        TransitionEdge {
            from: ThemeId(2),
            to: ThemeId(1),
            sync: None,
            kind: TransitionKind::Crossfade {
                crossfade_frames: 24_000,
            },
        },
    ];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_pickup_theme_end() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::ThemeEnd,
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 4 * PPQ,
        pre_entry_ticks: PPQ,
        post_exit_tail_frames: 12_000,
    }];
    let edges = vec![TransitionEdge {
        from: ThemeId(1),
        to: ThemeId(2),
        sync: None,
        kind: TransitionKind::Bridge(BridgeId(10)),
    }];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_pickup_immediate() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 4 * PPQ,
        pre_entry_ticks: PPQ,
        post_exit_tail_frames: 12_000,
    }];
    let edges = vec![TransitionEdge {
        from: ThemeId(1),
        to: ThemeId(2),
        sync: Some(SyncRule::Immediate),
        kind: TransitionKind::Bridge(BridgeId(10)),
    }];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

fn graph_long_pickup() -> TransitionGraph {
    let map = map();
    let themes = vec![
        ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
        ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: 16 * PPQ,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        },
    ];
    let bridges = vec![BridgeSpec {
        id: BridgeId(10),
        tempo_map: map.clone(),
        length_ticks: 8 * PPQ,
        pre_entry_ticks: 5 * PPQ,
        post_exit_tail_frames: 12_000,
    }];
    let edges = vec![TransitionEdge {
        from: ThemeId(1),
        to: ThemeId(2),
        sync: None,
        kind: TransitionKind::Bridge(BridgeId(10)),
    }];
    TransitionGraph::new(ThemeId(1), themes, bridges, edges, vec![]).unwrap()
}

/// The control: asked at beat 2, the scene is left at bar 2 and the bridge leads to scene 2.
#[test]
fn no_stay_the_change_happens() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Nothing sounds different at the boundary; the scene starts again at its own end.
#[test]
fn stay_before_the_boundary_takes_the_change_back() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(50_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
}

/// The last frame at which it can be taken back.
#[test]
fn stay_one_frame_before_the_boundary() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(95_999),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(advance(&mut d, 200_000), vec![]);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
}

/// The change is committed and happens as authored.
#[test]
fn stay_at_the_boundary_is_too_late() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.stay(96_000), Err(StayRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The transition completes.
#[test]
fn stay_inside_the_bridge_is_refused() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 100_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(d.stay(100_000), Err(StayRefusal::InTransition));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// A new visit with its own Stay; scene 1 does not come back.
#[test]
fn stay_after_the_transition_holds_the_new_scene() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(200_000),
        Ok(StayAccepted {
            theme: ThemeId(2),
            cancelled: None,
            held_boundary: Some(576_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, Some(576_000), 1)
    );
    assert_eq!(
        advance(&mut d, 600_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 576_000, 24_000),
            start(SegmentRef::Theme(ThemeId(2)), 576_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 1, None, 1)
    );
}

/// One frame before the bridge's own audio.
#[test]
fn pickup_stay_before_the_pickup() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(71_999),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(advance(&mut d, 200_000), vec![]);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
}

/// The boundary is at 96,000 but the bridge's audio starts at 72,000.
#[test]
fn pickup_stay_inside_the_pickup_is_too_late() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.stay(72_000), Err(StayRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// A crossfade commits at the boundary itself.
#[test]
fn crossfade_stay_before_the_boundary() {
    let mut d = Director::new(graph_crossfade(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(2)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    d.request_transition(ThemeId(1), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, Some(1), 0, None, 0)
    );
    assert_eq!(
        d.stay(95_999),
        Ok(StayAccepted {
            theme: ThemeId(2),
            cancelled: Some(ThemeId(1)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(2)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 1, None, 1)
    );
}

/// A crossfade has no bridge: the new visit starts at the boundary.
#[test]
fn crossfade_stay_during_the_fade_holds_the_new_scene() {
    let mut d = Director::new(graph_crossfade(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(2)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    d.request_transition(ThemeId(1), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, Some(1), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 96_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 96_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(100_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(480_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(480_000), 1)
    );
    assert_eq!(
        advance(&mut d, 500_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 480_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 480_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
}

/// The control for the next case.
#[test]
fn song_moves_on_by_itself_without_a_stay() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Theme(ThemeId(1)), 0),
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 384_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// One pass later the song moves on.
#[test]
fn stay_holds_the_song_for_one_more_pass() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 768_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// A Stay in force is reported as held, not as used up, though the visit has no Stay left. The first still holds.
#[test]
fn second_stay_in_the_same_pass_is_already_held() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(d.stay(20_000), Err(StayRefusal::AlreadyHeld));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 768_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// It is one Stay per visit, not per pass.
#[test]
fn second_stay_after_the_held_pass_is_spent() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(d.stay(400_000), Err(StayRefusal::Spent));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 768_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// With two Stays a visit: held once per pass end, then spent.
#[test]
fn limit_two_second_stay_in_the_same_pass_is_already_held() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(2);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(d.stay(20_000), Err(StayRefusal::AlreadyHeld));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(
        d.stay(400_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(768_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, Some(768_000), 2)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 2, None, 2)
    );
    assert_eq!(d.stay(800_000), Err(StayRefusal::Spent));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 2, None, 2)
    );
    assert_eq!(
        advance(&mut d, 1_200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 1_152_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 1_152_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The limit is on extra passes, not on taking back your own request. Nothing is held, so the song moves on.
#[test]
fn spent_stay_still_takes_back_a_pending_change() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    d.request_transition(ThemeId(2), 400_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 1, None, 1)
    );
    assert_eq!(
        d.stay(410_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(d.stay(420_000), Err(StayRefusal::Spent));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 768_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The latest word wins, and the Stay is given back unused.
#[test]
fn a_new_request_releases_the_hold() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    d.request_transition(ThemeId(2), 20_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 100_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 96_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(100_000),
        Ok(StayAccepted {
            theme: ThemeId(2),
            cancelled: None,
            held_boundary: Some(480_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, Some(480_000), 1)
    );
    assert_eq!(
        advance(&mut d, 500_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 480_000, 24_000),
            start(SegmentRef::Theme(ThemeId(2)), 480_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 1, None, 1)
    );
}

/// The engine applies a request before a Stay: nothing changes.
#[test]
fn request_then_stay_in_the_same_frame() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(24_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(advance(&mut d, 200_000), vec![]);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
}

/// Asked exactly on a bar line, the change is at that frame, so it is already committed.
#[test]
fn request_on_the_bar_line_then_stay_is_too_late() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 96_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 96_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.stay(96_000), Err(StayRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The song moves on at its pass end as if never held.
#[test]
fn withdraw_gives_the_stay_back() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(d.withdraw_stay(20_000), Ok(384_000));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 384_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(400_000),
        Ok(StayAccepted {
            theme: ThemeId(2),
            cancelled: None,
            held_boundary: Some(768_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, Some(768_000), 1)
    );
}

/// Refused.
#[test]
fn withdraw_with_nothing_held() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(d.withdraw_stay(10_000), Err(StayRefusal::NotHeld));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
}

/// The pass end was held and is past.
#[test]
fn withdraw_after_the_held_pass_end() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(d.withdraw_stay(400_000), Err(StayRefusal::NotHeld));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
}

/// The caller is late: the hold stands.
#[test]
fn withdraw_at_the_boundary_is_committed() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(d.withdraw_stay(384_000), Err(StayRefusal::Committed));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
}

/// The listener asks for the scene again if they want it.
#[test]
fn withdraw_does_not_restore_a_cancelled_change() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(50_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(d.withdraw_stay(60_000), Ok(384_000));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// Scene 1, then 2, then 1 again: each visit one Stay.
#[test]
fn a_new_visit_has_its_own_stay() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 768_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(800_000),
        Ok(StayAccepted {
            theme: ThemeId(2),
            cancelled: None,
            held_boundary: Some(1_152_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(
            SegmentRef::Theme(ThemeId(2)),
            2,
            None,
            0,
            Some(1_152_000),
            1
        )
    );
    assert_eq!(
        advance(&mut d, 1_600_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 1_152_000, 24_000),
            start(SegmentRef::Theme(ThemeId(2)), 1_152_000),
            stop(SegmentRef::Theme(ThemeId(2)), 1_536_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(1)), 1_536_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(1_600_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(1_920_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(
            SegmentRef::Theme(ThemeId(1)),
            1,
            None,
            0,
            Some(1_920_000),
            1
        )
    );
}

/// The primitive alone: no pass end is held.
#[test]
fn cancel_before_the_boundary() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.cancel_pending(50_000), Ok(ThemeId(2)));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// Refused.
#[test]
fn cancel_with_nothing_pending() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(d.cancel_pending(24_000), Err(StayRefusal::NothingPending));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
}

/// Committed.
#[test]
fn cancel_at_the_boundary_is_too_late() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.cancel_pending(96_000), Err(StayRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Refused.
#[test]
fn cancel_inside_the_bridge_is_refused() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 100_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(d.cancel_pending(100_000), Err(StayRefusal::InTransition));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Unlike Stay, a bare cancel holds nothing.
#[test]
fn cancel_lets_the_song_move_on() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 10_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.cancel_pending(20_000), Ok(ThemeId(2)));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 384_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Pinned as it is today: asking for the scene you are in is not a Stay.
#[test]
fn request_for_the_scene_playing_does_not_cancel() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    d.request_transition(ThemeId(1), 30_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The change waited for the scene's end; so does the Stay.
#[test]
fn theme_end_sync_stay_late_in_the_pass() {
    let mut d = Director::new(graph_theme_end(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    d.request_transition(ThemeId(2), 24_000).unwrap();
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(383_999),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 2, None, 1)
    );
}

/// Wayfinder's own default: a game may hold for as long as it likes.
#[test]
fn stay_with_no_limit() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(u32::MAX);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
    assert_eq!(
        d.stay(400_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(768_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, Some(768_000), 2)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 2, None, 2)
    );
    assert_eq!(
        d.stay(800_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(1_152_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(
            SegmentRef::Theme(ThemeId(1)),
            1,
            None,
            2,
            Some(1_152_000),
            3
        )
    );
    assert_eq!(
        advance(&mut d, 1_200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 1_152_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 1_152_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 3, None, 3)
    );
}

/// The control for the next case.
#[test]
fn wanders_without_a_stay() {
    let mut d = Director::new(graph_wanders(), 0x5eedcafe);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 3_000_000),
        vec![
            start(SegmentRef::Theme(ThemeId(1)), 0),
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
            stop(SegmentRef::Theme(ThemeId(1)), 1_152_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(3)), 1_152_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(3)), 1_536_000, 12_000),
            start(SegmentRef::Theme(ThemeId(3)), 1_536_000),
            stop(SegmentRef::Theme(ThemeId(3)), 1_920_000, 12_000),
            start(SegmentRef::Theme(ThemeId(3)), 1_920_000),
            stop(SegmentRef::Theme(ThemeId(3)), 2_304_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(1)), 2_304_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(1)), 2_688_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 2_688_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// A held pass end draws no random number.
#[test]
fn wanders_held_once_is_the_same_walk_one_pass_later() {
    let mut d = Director::new(graph_wanders(), 0x5eedcafe);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 3_384_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
            stop(SegmentRef::Theme(ThemeId(1)), 1_152_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 1_152_000),
            stop(SegmentRef::Theme(ThemeId(1)), 1_536_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(3)), 1_536_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(3)), 1_920_000, 12_000),
            start(SegmentRef::Theme(ThemeId(3)), 1_920_000),
            stop(SegmentRef::Theme(ThemeId(3)), 2_304_000, 12_000),
            start(SegmentRef::Theme(ThemeId(3)), 2_304_000),
            stop(SegmentRef::Theme(ThemeId(3)), 2_688_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(1)), 2_688_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(1)), 3_072_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 3_072_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// The song had already chosen to go round once; the held pass end asks it nothing.
#[test]
fn wanders_held_in_its_second_pass_is_the_same_walk_one_pass_later() {
    let mut d = Director::new(graph_wanders(), 0x5eedcafe);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Theme(ThemeId(1)), 0),
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
    assert_eq!(
        d.stay(400_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(768_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, Some(768_000), 1)
    );
    assert_eq!(
        advance(&mut d, 3_384_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
            stop(SegmentRef::Theme(ThemeId(1)), 1_152_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 1_152_000),
            stop(SegmentRef::Theme(ThemeId(1)), 1_536_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(3)), 1_536_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(3)), 1_920_000, 12_000),
            start(SegmentRef::Theme(ThemeId(3)), 1_920_000),
            stop(SegmentRef::Theme(ThemeId(3)), 2_304_000, 12_000),
            start(SegmentRef::Theme(ThemeId(3)), 2_304_000),
            stop(SegmentRef::Theme(ThemeId(3)), 2_688_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(1)), 2_688_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(1)), 3_072_000, 12_000),
            start(SegmentRef::Theme(ThemeId(1)), 3_072_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// Asked before the first block.
#[test]
fn stay_before_anything_has_played() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        d.stay(0),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Theme(ThemeId(1)), 0),
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 1)
    );
}

/// The control through the answered call: the same audio as no_stay_the_change_happens.
#[test]
fn ask_is_answered_and_the_change_happens() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Refused, and the scene plays on.
#[test]
fn ask_for_a_scene_the_song_does_not_have() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(9), 24_000),
        Err(RequestRefusal::UnknownTheme)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(advance(&mut d, 200_000), vec![]);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
}

/// The transition completes. A scene the song does not have is still called unknown.
#[test]
fn ask_inside_the_bridge_is_refused() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 100_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(1), 100_000),
        Err(RequestRefusal::InTransition)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 100_000),
        Err(RequestRefusal::InTransition)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(9), 100_000),
        Err(RequestRefusal::UnknownTheme)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Bridge(BridgeId(10)), 2, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Answered, and nothing changes.
#[test]
fn ask_for_the_scene_playing_with_nothing_pending() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(1), 24_000),
        Ok(RequestAccepted::AlreadyPlaying)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// Nothing is held: at its end the song moves on by itself, the same audio as cancel_lets_the_song_move_on.
#[test]
fn ask_for_the_scene_playing_takes_the_change_back() {
    let mut d = Director::new(graph_moves_on(), 0x7);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 10_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(1), 20_000),
        Ok(RequestAccepted::ChangeCancelled {
            cancelled: ThemeId(2),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(2)), 384_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The last frame at which the change can be taken back by asking.
#[test]
fn ask_for_the_scene_playing_one_frame_before_the_pickup() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(1), 71_999),
        Ok(RequestAccepted::ChangeCancelled {
            cancelled: ThemeId(2),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// The bridge's own audio begins at this frame: the change happens as authored.
#[test]
fn ask_for_the_scene_playing_at_the_pickup_is_too_late() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.request(ThemeId(1), 72_000), Err(RequestRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The listener's latest word: scene 3 at the bar, and the answer names the scene it replaced.
#[test]
fn ask_for_another_scene_replaces_the_pending_one() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(3), 50_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(3),
            exit_frame: 96_000,
            replaced: Some(ThemeId(2)),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(3), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(3)), 96_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 0, None, 0)
    );
}

/// The change to scene 2 is committed and happens as authored.
#[test]
fn ask_for_another_scene_at_the_pickup_is_too_late() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.request(ThemeId(3), 72_000), Err(RequestRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// It is coming, before the pickup and inside it: the same answer and the same boundary.
#[test]
fn ask_again_for_the_pending_scene_changes_nothing() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 50_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 80_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// A host that plays authored joins only: from scene 2 nothing leads to 3, and the join to 1 is taken.
#[test]
fn ask_where_the_song_has_no_join() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    d.set_authored_edges_only(true);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 300_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(d.request(ThemeId(3), 300_000), Err(RequestRefusal::NoJoin));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(1), 300_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(1),
            exit_frame: 360_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, Some(1), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 360_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(1)), 360_000, 24_000),
            stop(SegmentRef::Theme(ThemeId(1)), 744_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 744_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 1, None, 0)
    );
}

/// Wayfinder's own default, unchanged: a pair with no join is crossed with a short fade.
#[test]
fn ask_without_authored_joins_only_gets_the_short_crossfade() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 300_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(3), 300_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(3),
            exit_frame: 360_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, Some(3), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(2)), 360_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(3)), 360_000, 2_048),
            stop(SegmentRef::Theme(ThemeId(3)), 744_000, 24_000),
            start(SegmentRef::Theme(ThemeId(3)), 744_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 1, None, 0)
    );
}

/// The listener's latest word: the hold is released and the Stay given back.
#[test]
fn ask_releases_a_held_pass_end() {
    let mut d = Director::new(graph_bridge(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 10_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(10_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: None,
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        d.request(ThemeId(2), 20_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start(SegmentRef::Bridge(BridgeId(10)), 96_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 192_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Scene 3 has no way out. A refusal changes nothing, and asking for the scene that plays is not a release.
#[test]
fn a_refused_ask_leaves_the_hold() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    d.set_authored_edges_only(true);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(3), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(3),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(3), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 200_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            start_fade(SegmentRef::Theme(ThemeId(3)), 96_000, 24_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 0, None, 0)
    );
    assert_eq!(
        d.stay(200_000),
        Ok(StayAccepted {
            theme: ThemeId(3),
            cancelled: None,
            held_boundary: Some(480_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 0, Some(480_000), 1)
    );
    assert_eq!(d.request(ThemeId(1), 210_000), Err(RequestRefusal::NoJoin));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 0, Some(480_000), 1)
    );
    assert_eq!(
        d.request(ThemeId(9), 220_000),
        Err(RequestRefusal::UnknownTheme)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 0, Some(480_000), 1)
    );
    assert_eq!(
        d.request(ThemeId(3), 230_000),
        Ok(RequestAccepted::AlreadyPlaying)
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 0, Some(480_000), 1)
    );
    assert_eq!(
        advance(&mut d, 600_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(3)), 480_000, 24_000),
            start(SegmentRef::Theme(ThemeId(3)), 480_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(3)), 3, None, 1, None, 1)
    );
}

/// Asked at the very frame the pickup starts: it fits, and the scene is left at bar 2.
#[test]
fn pickup_asked_at_its_first_frame_still_fits() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 72_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 72_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// One frame later the pickup of bar 2 has begun without it: the change takes bar 3, with its pickup whole.
#[test]
fn pickup_asked_one_frame_inside_takes_the_next_bar() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 72_001),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 72_001),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 192_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 168_000),
            stop(SegmentRef::Theme(ThemeId(1)), 192_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 264_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 264_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Asked at frame 0, the first bar a one-beat pickup fits before is bar 2: nothing starts before the song does.
#[test]
fn pickup_asked_before_anything_has_played() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        d.request(ThemeId(2), 0),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Theme(ThemeId(1)), 0),
            start(SegmentRef::Bridge(BridgeId(10)), 72_000),
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The scene's end is 14,000 frames away and the pickup is 24,000: the scene plays once more and is left at the end of the next pass.
#[test]
fn pickup_asked_late_in_the_pass_with_theme_end_sync() {
    let mut d = Director::new(graph_pickup_theme_end(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 370_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 370_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 768_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 1_000_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            start(SegmentRef::Bridge(BridgeId(10)), 744_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 840_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 840_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The pickup before the scene's end started one frame ago: the end of the next pass.
#[test]
fn pickup_one_frame_too_late_for_the_scene_end() {
    let mut d = Director::new(graph_pickup_theme_end(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 360_001),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 360_001),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 768_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 1_000_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            start(SegmentRef::Bridge(BridgeId(10)), 744_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 840_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 840_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// Asked at the frame the pickup before the scene's end starts: this pass end.
#[test]
fn pickup_just_in_time_for_the_scene_end() {
    let mut d = Director::new(graph_pickup_theme_end(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 360_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 360_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 384_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 1_000_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 360_000),
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 456_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 456_000),
            stop(SegmentRef::Theme(ThemeId(2)), 840_000, 24_000),
            start(SegmentRef::Theme(ThemeId(2)), 840_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 1, None, 0)
    );
}

/// Leaving at once with a pickup: the pickup starts now and the scene is left when it has played.
#[test]
fn pickup_with_immediate_sync_starts_now() {
    let mut d = Director::new(graph_pickup_immediate(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 50_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 50_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 74_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 50_000),
            stop(SegmentRef::Theme(ThemeId(1)), 74_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 146_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 146_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// A five-beat pickup asked for half a bar before the scene's end: bar 1 of the next pass is the first it fits before, and its audio starts before the scene starts again.
#[test]
fn long_pickup_starts_before_the_scene_loops() {
    let mut d = Director::new(graph_long_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 336_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 336_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 480_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            start(SegmentRef::Bridge(BridgeId(10)), 360_000),
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 480_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 552_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 552_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The host has advanced to 80,000, so the bridge that starts at 72,000 is announced. It then asks as of 60,000: every answer is too late, the request that answers nothing changes nothing, and the bridge plays.
#[test]
fn announced_is_committed_for_a_host_that_looks_ahead() {
    let mut d = Director::new(graph_three(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 24_000),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 24_000),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 96_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 80_000),
        vec![start(SegmentRef::Bridge(BridgeId(10)), 72_000),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.stay(60_000), Err(StayRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.cancel_pending(60_000), Err(StayRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.request(ThemeId(1), 60_000), Err(RequestRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(d.request(ThemeId(3), 60_000), Err(RequestRefusal::TooLate));
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.request_transition(ThemeId(3), 60_000),
        Err(wayfinder::WayfinderError::NotTaken(RequestRefusal::TooLate))
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        advance(&mut d, 400_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
            stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
            start(SegmentRef::Theme(ThemeId(2)), 168_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(2)), 2, None, 0, None, 0)
    );
}

/// The change waits for bar 3 (its pickup starts at 168,000). A Stay before that takes it back and holds.
#[test]
fn stay_before_the_announcement_takes_a_fitted_change_back() {
    let mut d = Director::new(graph_pickup(), 0x2a);
    d.set_stay_limit(1);
    assert_eq!(
        advance(&mut d, 72_001),
        vec![start(SegmentRef::Theme(ThemeId(1)), 0),]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, None, 0)
    );
    assert_eq!(
        d.request(ThemeId(2), 72_001),
        Ok(RequestAccepted::Queued {
            to: ThemeId(2),
            exit_frame: 192_000,
            replaced: None,
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(advance(&mut d, 150_000), vec![]);
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, Some(2), 0, None, 0)
    );
    assert_eq!(
        d.stay(150_000),
        Ok(StayAccepted {
            theme: ThemeId(1),
            cancelled: Some(ThemeId(2)),
            held_boundary: Some(384_000),
        })
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 0, Some(384_000), 1)
    );
    assert_eq!(
        advance(&mut d, 800_000),
        vec![
            stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 384_000),
            stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
            start(SegmentRef::Theme(ThemeId(1)), 768_000),
        ]
    );
    assert_eq!(
        d.snapshot(),
        snap(SegmentRef::Theme(ThemeId(1)), 1, None, 2, None, 1)
    );
}

/// The control: nothing before the bar, announced in the block that holds it.
#[test]
fn in_blocks_a_bridge_with_no_pickup() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
        start(SegmentRef::Bridge(BridgeId(10)), 96_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 192_000, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 192_000),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_bridge(), &[(23_040, 2)], 399_360, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// The bridge is announced in the block that holds frame 72,000, a beat before the bar. (Announced at the bar, a player has only the pickup's last block left to play.)
#[test]
fn in_blocks_a_pickup_starts_at_its_first_frame() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        start(SegmentRef::Bridge(BridgeId(10)), 72_000),
        stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 168_000),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_pickup(), &[(23_040, 2)], 399_360, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// Asked inside the pickup of bar 2: bar 3, and its pickup from its first frame.
#[test]
fn in_blocks_asked_inside_the_pickup() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        start(SegmentRef::Bridge(BridgeId(10)), 168_000),
        stop(SegmentRef::Theme(ThemeId(1)), 192_000, 24_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 264_000, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 264_000),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_pickup(), &[(76_800, 2)], 399_360, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// Too late for this pass end: the pickup before the next one.
#[test]
fn in_blocks_theme_end_sync() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
        start(SegmentRef::Theme(ThemeId(1)), 384_000),
        start(SegmentRef::Bridge(BridgeId(10)), 744_000),
        stop(SegmentRef::Theme(ThemeId(1)), 768_000, 24_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 840_000, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 840_000),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_pickup_theme_end(), &[(369_664, 2)], 999_936, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// The pickup starts in the block the request is made in.
#[test]
fn in_blocks_immediate_sync() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        start(SegmentRef::Bridge(BridgeId(10)), 49_664),
        stop(SegmentRef::Theme(ThemeId(1)), 73_664, 24_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 145_664, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 145_664),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_pickup_immediate(), &[(49_664, 2)], 399_360, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// The pickup starts before the scene starts again, and all of it plays.
#[test]
fn in_blocks_a_pickup_over_the_loop() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        start(SegmentRef::Bridge(BridgeId(10)), 360_000),
        stop(SegmentRef::Theme(ThemeId(1)), 384_000, 24_000),
        start(SegmentRef::Theme(ThemeId(1)), 384_000),
        stop(SegmentRef::Theme(ThemeId(1)), 480_000, 24_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 552_000, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 552_000),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_long_pickup(), &[(335_872, 2)], 799_744, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// Over the bridge with its pickup, then back by the crossfade.
#[test]
fn in_blocks_there_and_back() {
    let want = vec![
        start(SegmentRef::Theme(ThemeId(1)), 0),
        start(SegmentRef::Bridge(BridgeId(10)), 72_000),
        stop(SegmentRef::Theme(ThemeId(1)), 96_000, 24_000),
        stop(SegmentRef::Bridge(BridgeId(10)), 168_000, 12_000),
        start(SegmentRef::Theme(ThemeId(2)), 168_000),
        stop(SegmentRef::Theme(ThemeId(2)), 360_000, 24_000),
        start_fade(SegmentRef::Theme(ThemeId(1)), 360_000, 24_000),
        stop(SegmentRef::Theme(ThemeId(1)), 744_000, 24_000),
        start(SegmentRef::Theme(ThemeId(1)), 744_000),
    ];
    for block in [64, 128, 512] {
        assert_eq!(
            in_blocks(graph_three(), &[(23_040, 2), (299_520, 1)], 799_744, block),
            want,
            "in blocks of {block}"
        );
    }
}

/// The codes every host reports, by name.
#[test]
fn codes() {
    assert_eq!(StayRefusal::InTransition.code(), "STAY_IN_TRANSITION");
    assert_eq!(StayRefusal::TooLate.code(), "STAY_TOO_LATE");
    assert_eq!(StayRefusal::Spent.code(), "STAY_SPENT");
    assert_eq!(StayRefusal::AlreadyHeld.code(), "STAY_ALREADY_HELD");
    assert_eq!(StayRefusal::NothingPending.code(), "NOTHING_PENDING");
    assert_eq!(StayRefusal::NotHeld.code(), "STAY_NOT_HELD");
    assert_eq!(StayRefusal::Committed.code(), "STAY_COMMITTED");
    assert_eq!(RequestRefusal::UnknownTheme.code(), "SCENE_UNKNOWN");
    assert_eq!(RequestRefusal::NoJoin.code(), "SCENE_NO_JOIN");
    assert_eq!(RequestRefusal::TooLate.code(), "SCENE_TOO_LATE");
    assert_eq!(RequestRefusal::InTransition.code(), "SCENE_IN_TRANSITION");
}
