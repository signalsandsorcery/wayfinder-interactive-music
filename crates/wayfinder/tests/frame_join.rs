//! The frame-exact join against the cases of the reference model (frame_join.py, join-vectors.json).
//! Generated: do not edit the cases here. Each case is also run in hops and driven by `next_change`.

use wayfinder::{
    BridgeId, DirectorAction, DirectorSnapshot, FrameJoin, JoinDirector, PlaceGraph, PlaceSpec,
    RequestAccepted, SegmentRef, StayAccepted, Step, ThemeId,
};

const END: ThemeId = ThemeId::END;

fn cut(leave_frame: u64, enter_frame: u64) -> FrameJoin {
    FrameJoin::cut(leave_frame, enter_frame)
}

fn clip(leave_frame: u64, enter_frame: u64, id: u32, frames: u64) -> FrameJoin {
    FrameJoin {
        leave_frame,
        clip: Some((BridgeId(id), frames)),
        enter_frame,
    }
}

fn place(
    id: u32,
    frames: u64,
    seam: FrameJoin,
    stay: Option<FrameJoin>,
    end: Option<FrameJoin>,
    next: Step,
) -> PlaceSpec {
    PlaceSpec {
        id: ThemeId(id),
        frames,
        seam,
        stay,
        end,
        next,
    }
}

fn graph(
    initial: u32,
    entrance: Option<FrameJoin>,
    final_silence: u64,
    places: Vec<PlaceSpec>,
    joins: Vec<(u32, u32, FrameJoin)>,
) -> Result<PlaceGraph, wayfinder::WayfinderError> {
    PlaceGraph::new(
        ThemeId(initial),
        entrance,
        final_silence,
        places,
        joins
            .into_iter()
            .map(|(from, to, join)| (ThemeId(from), ThemeId(to), join))
            .collect(),
    )
}

fn theme(id: u32) -> SegmentRef {
    SegmentRef::Theme(ThemeId(id))
}

fn bridge(id: u32) -> SegmentRef {
    SegmentRef::Bridge(BridgeId(id))
}

fn start(segment: SegmentRef, at_frame: u64, source_offset_frames: u64) -> DirectorAction {
    DirectorAction::StartSegment {
        segment,
        at_frame,
        source_offset_frames,
        fade_in_frames: 0,
    }
}

fn stop(segment: SegmentRef, at_frame: u64) -> DirectorAction {
    DirectorAction::StopSegment {
        segment,
        at_frame,
        tail_frames: 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn snap(
    active: SegmentRef,
    current: u32,
    pending: Option<u32>,
    loop_count: u32,
    held_boundary: Option<u64>,
    stays_used: u32,
    pending_end: bool,
    end_frame: Option<u64>,
) -> DirectorSnapshot {
    DirectorSnapshot {
        active,
        current_theme: ThemeId(current),
        pending_theme: pending.map(ThemeId),
        loop_count,
        held_boundary,
        stays_used,
        pending_end,
        end_frame,
    }
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Advance(u64),
    Ask(u32, u64),
    Finish(u64),
    Stay(u64),
    Withdraw(u64),
    Cancel(u64),
}

#[derive(Debug, PartialEq)]
enum Said {
    Nothing,
    Request(Result<RequestAccepted, &'static str>),
    Stay(Result<StayAccepted, &'static str>),
    Withdrawn(Result<u64, &'static str>),
    Cancelled(Result<ThemeId, &'static str>),
}

#[derive(Debug, PartialEq)]
struct Row {
    actions: Vec<DirectorAction>,
    said: Said,
    snapshot: DirectorSnapshot,
    next: Option<u64>,
}

fn apply(d: &mut JoinDirector, op: Op, actions: &mut Vec<DirectorAction>) -> Said {
    match op {
        Op::Advance(horizon) => {
            d.advance_to(horizon, actions);
            Said::Nothing
        }
        Op::Ask(to, now) => Said::Request(d.request(ThemeId(to), now).map_err(|e| e.code())),
        Op::Finish(now) => Said::Request(d.finish(now).map_err(|e| e.code())),
        Op::Stay(now) => Said::Stay(d.stay(now).map_err(|e| e.code())),
        Op::Withdraw(now) => Said::Withdrawn(d.withdraw_stay(now).map_err(|e| e.code())),
        Op::Cancel(now) => Said::Cancelled(d.cancel_pending(now).map_err(|e| e.code())),
    }
}

fn director(graph: &PlaceGraph, stay_limit: u32) -> JoinDirector {
    let mut d = JoinDirector::new(graph.clone());
    d.set_stay_limit(stay_limit);
    d
}

fn run(graph: &PlaceGraph, stay_limit: u32, ops: &[Op]) -> Vec<Row> {
    let mut d = director(graph, stay_limit);
    ops.iter()
        .map(|&op| {
            let mut actions = Vec::new();
            let said = apply(&mut d, op, &mut actions);
            Row {
                actions,
                said,
                snapshot: d.snapshot(),
                next: d.next_change(),
            }
        })
        .collect()
}

fn in_hops(ops: &[Op], hop: u64) -> Vec<Op> {
    let mut out = Vec::new();
    let mut at = 0;
    for &op in ops {
        match op {
            Op::Advance(horizon) => {
                while at < horizon {
                    at = (at + hop).min(horizon);
                    out.push(Op::Advance(at));
                }
            }
            _ => out.push(op),
        }
    }
    out
}

fn frame_of(action: &DirectorAction) -> u64 {
    match action {
        DirectorAction::StartSegment { at_frame, .. }
        | DirectorAction::StopSegment { at_frame, .. } => *at_frame,
        other => panic!("a join director gives no {other:?}"),
    }
}

/// Renders to `next_change` and advances to it, as a host does: never more than four actions, all at that frame,
/// into a list that never grows.
fn by_next_change(graph: &PlaceGraph, stay_limit: u32, ops: &[Op]) -> Vec<DirectorAction> {
    let mut d = director(graph, stay_limit);
    let mut all = Vec::new();
    let mut out = Vec::with_capacity(8);
    let room = out.capacity();
    for &op in ops {
        let Op::Advance(horizon) = op else {
            let _ = apply(&mut d, op, &mut Vec::new());
            continue;
        };
        while let Some(at) = d.next_change()
            && at <= horizon
        {
            out.clear();
            d.advance_to(at, &mut out);
            assert!(
                !out.is_empty(),
                "next_change said {at} and nothing happened there"
            );
            assert!(out.len() <= 4, "{} actions at {at}", out.len());
            assert_eq!(out.capacity(), room, "the list grew at {at}");
            assert!(
                out.iter().all(|a| frame_of(a) == at),
                "{out:?} is not all at {at}"
            );
            all.extend(out.iter().copied());
        }
    }
    all
}

fn check(graph: PlaceGraph, stay_limit: u32, ops: &[Op], want: &[Row]) {
    let got = run(&graph, stay_limit, ops);
    assert_eq!(got.len(), want.len());
    for (number, (got, want)) in got.iter().zip(want).enumerate() {
        assert_eq!(got, want, "step {number}: {:?}", ops[number]);
    }
    let whole: Vec<DirectorAction> = want
        .iter()
        .flat_map(|r| r.actions.iter().copied())
        .collect();
    let last = &want[want.len() - 1].snapshot;
    for hop in [1_000, 4_096, 50_000] {
        let rows = run(&graph, stay_limit, &in_hops(ops, hop));
        let actions: Vec<DirectorAction> = rows
            .iter()
            .flat_map(|r| r.actions.iter().copied())
            .collect();
        assert_eq!(actions, whole, "in hops of {hop}");
        assert_eq!(&rows[rows.len() - 1].snapshot, last, "in hops of {hop}");
    }
    assert_eq!(
        by_next_change(&graph, stay_limit, ops),
        whole,
        "driven by next_change"
    );
}

fn graph_arranged() -> PlaceGraph {
    graph(
        1,
        Some(clip(0, 480, 100, 480)),
        48_000,
        vec![
            place(
                1,
                96_000,
                cut(96_000, 0),
                Some(cut(48_000, 24_000)),
                Some(clip(95_520, 0, 141, 480)),
                Step::To(ThemeId(2)),
            ),
            place(
                2,
                96_000,
                cut(96_000, 0),
                None,
                Some(clip(95_520, 0, 142, 480)),
                Step::To(ThemeId(3)),
            ),
            place(
                3,
                96_000,
                cut(96_000, 0),
                None,
                Some(clip(95_520, 0, 141, 480)),
                Step::To(ThemeId(4)),
            ),
            place(
                4,
                96_000,
                cut(96_000, 0),
                None,
                Some(clip(95_520, 0, 144, 480)),
                Step::End,
            ),
        ],
        vec![
            (1, 2, clip(95_520, 480, 112, 480)),
            (2, 3, clip(95_520, 480, 121, 480)),
            (3, 4, clip(95_520, 480, 113, 480)),
            (1, 4, clip(95_520, 480, 113, 480)),
            (2, 4, clip(95_904, 96, 123, 24_000)),
            (4, 1, clip(95_520, 480, 131, 480)),
            (3, 2, clip(95_520, 480, 112, 480)),
        ],
    )
    .unwrap()
}

fn graph_endless() -> PlaceGraph {
    graph(
        1,
        Some(clip(0, 480, 100, 480)),
        48_000,
        vec![
            place(
                1,
                96_000,
                cut(96_000, 0),
                Some(cut(48_000, 24_000)),
                Some(clip(95_520, 0, 141, 480)),
                Step::To(ThemeId(2)),
            ),
            place(
                2,
                96_000,
                cut(96_000, 0),
                None,
                Some(clip(95_520, 0, 142, 480)),
                Step::To(ThemeId(3)),
            ),
            place(
                3,
                96_000,
                cut(96_000, 0),
                None,
                Some(clip(95_520, 0, 141, 480)),
                Step::To(ThemeId(4)),
            ),
            place(
                4,
                96_000,
                cut(96_000, 0),
                None,
                Some(clip(95_520, 0, 144, 480)),
                Step::To(ThemeId(1)),
            ),
        ],
        vec![
            (1, 2, clip(95_520, 480, 112, 480)),
            (2, 3, clip(95_520, 480, 121, 480)),
            (3, 4, clip(95_520, 480, 113, 480)),
            (1, 4, clip(95_520, 480, 113, 480)),
            (2, 4, clip(95_904, 96, 123, 24_000)),
            (4, 1, clip(95_520, 480, 131, 480)),
            (3, 2, clip(95_520, 480, 112, 480)),
        ],
    )
    .unwrap()
}

fn graph_one_literal() -> PlaceGraph {
    graph(
        1,
        Some(clip(0, 480, 100, 480)),
        0,
        vec![place(
            1,
            96_000,
            cut(96_000, 0),
            None,
            Some(clip(95_520, 0, 141, 480)),
            Step::Loop,
        )],
        vec![],
    )
    .unwrap()
}

fn graph_one_fade() -> PlaceGraph {
    graph(
        1,
        Some(clip(0, 480, 100, 480)),
        0,
        vec![place(
            1,
            96_000,
            clip(95_520, 480, 111, 480),
            Some(cut(48_000, 24_000)),
            None,
            Step::Loop,
        )],
        vec![],
    )
    .unwrap()
}

fn graph_late_entry() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(1, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(2))),
            place(2, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(3))),
            place(3, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(1))),
        ],
        vec![
            (1, 2, cut(96_000, 60_000)),
            (2, 3, cut(36_000, 0)),
            (3, 1, cut(96_000, 0)),
            (1, 3, cut(36_000, 0)),
            (3, 2, cut(96_000, 0)),
        ],
    )
    .unwrap()
}

fn graph_unreachable() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(
                1,
                96_000,
                clip(95_520, 480, 111, 480),
                None,
                None,
                Step::To(ThemeId(2)),
            ),
            place(
                2,
                96_000,
                clip(95_520, 480, 122, 480),
                None,
                None,
                Step::To(ThemeId(1)),
            ),
        ],
        vec![(1, 2, cut(96_000, 480)), (2, 1, cut(100, 0))],
    )
    .unwrap()
}

fn graph_wrap_before_region() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(
                1,
                96_000,
                cut(96_000, 0),
                Some(cut(80_000, 60_000)),
                None,
                Step::To(ThemeId(2)),
            ),
            place(2, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(1))),
        ],
        vec![(1, 2, cut(50_000, 0)), (2, 1, cut(96_000, 0))],
    )
    .unwrap()
}

fn graph_wrap_inside_region() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(
                1,
                96_000,
                cut(96_000, 0),
                Some(cut(80_000, 60_000)),
                None,
                Step::To(ThemeId(2)),
            ),
            place(2, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(1))),
        ],
        vec![(1, 2, cut(70_000, 0)), (2, 1, cut(96_000, 0))],
    )
    .unwrap()
}

fn graph_late_for_the_seam() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(1, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(2))),
            place(
                2,
                96_000,
                clip(95_520, 480, 122, 480),
                None,
                None,
                Step::Loop,
            ),
        ],
        vec![(1, 2, cut(96_000, 95_800))],
    )
    .unwrap()
}

fn graph_early_leave_past_a_fading_seam() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(
                1,
                96_000,
                clip(95_520, 480, 111, 480),
                None,
                None,
                Step::To(ThemeId(3)),
            ),
            place(2, 96_000, cut(96_000, 0), None, None, Step::Loop),
            place(3, 96_000, cut(96_000, 0), None, None, Step::Loop),
        ],
        vec![
            (1, 2, clip(36_000, 480, 112, 480)),
            (1, 3, clip(95_520, 480, 113, 480)),
        ],
    )
    .unwrap()
}

fn graph_entered_at_the_seams_leave() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(1, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(2))),
            place(
                2,
                96_000,
                clip(95_520, 480, 122, 480),
                None,
                None,
                Step::Loop,
            ),
        ],
        vec![(1, 2, cut(96_000, 95_520))],
    )
    .unwrap()
}

fn graph_wrap_at_region_start() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(
                1,
                96_000,
                cut(96_000, 0),
                Some(cut(80_000, 60_000)),
                None,
                Step::To(ThemeId(2)),
            ),
            place(2, 96_000, cut(96_000, 0), None, None, Step::Loop),
        ],
        vec![(1, 2, cut(60_000, 0))],
    )
    .unwrap()
}

fn graph_own_leave_at_the_seams_enter() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(1, 96_000, cut(96_000, 0), None, None, Step::To(ThemeId(2))),
            place(
                2,
                96_000,
                clip(95_520, 480, 122, 480),
                None,
                None,
                Step::To(ThemeId(1)),
            ),
        ],
        vec![(1, 2, cut(96_000, 60_000)), (2, 1, cut(480, 0))],
    )
    .unwrap()
}

fn graph_region_past_seam() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(
                1,
                96_000,
                clip(95_520, 480, 111, 480),
                Some(cut(95_904, 48_000)),
                None,
                Step::To(ThemeId(2)),
            ),
            place(2, 96_000, cut(96_000, 0), None, None, Step::Loop),
        ],
        vec![(1, 2, clip(95_904, 96, 112, 96))],
    )
    .unwrap()
}

fn graph_one_frame() -> PlaceGraph {
    graph(
        1,
        None,
        0,
        vec![
            place(1, 960, cut(960, 0), None, None, Step::To(ThemeId(2))),
            place(2, 960, cut(960, 0), None, None, Step::To(ThemeId(1))),
        ],
        vec![(1, 2, clip(1, 5, 112, 1)), (2, 1, clip(6, 0, 121, 1))],
    )
    .unwrap()
}

/// The arrangement alone: entrance, four places, the exit clip, the silence. No Stay by itself.
#[test]
fn hands_off_once() {
    check(
        graph_arranged(),
        1,
        &[Op::Advance(500_000)],
        &[Row {
            actions: vec![
                start(bridge(100), 0, 0),
                stop(bridge(100), 480),
                start(theme(1), 480, 480),
                stop(theme(1), 95_520),
                start(bridge(112), 95_520, 0),
                stop(bridge(112), 96_000),
                start(theme(2), 96_000, 480),
                stop(theme(2), 191_040),
                start(bridge(121), 191_040, 0),
                stop(bridge(121), 191_520),
                start(theme(3), 191_520, 480),
                stop(theme(3), 286_560),
                start(bridge(113), 286_560, 0),
                stop(bridge(113), 287_040),
                start(theme(4), 287_040, 480),
                stop(theme(4), 382_080),
                start(bridge(144), 382_080, 0),
                stop(bridge(144), 382_560),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(430_560)),
            next: None,
        }],
    );
}

/// The last place goes back to the first, for ever.
#[test]
fn hands_off_endless() {
    check(
        graph_endless(),
        1,
        &[Op::Advance(800_000)],
        &[Row {
            actions: vec![
                start(bridge(100), 0, 0),
                stop(bridge(100), 480),
                start(theme(1), 480, 480),
                stop(theme(1), 95_520),
                start(bridge(112), 95_520, 0),
                stop(bridge(112), 96_000),
                start(theme(2), 96_000, 480),
                stop(theme(2), 191_040),
                start(bridge(121), 191_040, 0),
                stop(bridge(121), 191_520),
                start(theme(3), 191_520, 480),
                stop(theme(3), 286_560),
                start(bridge(113), 286_560, 0),
                stop(bridge(113), 287_040),
                start(theme(4), 287_040, 480),
                stop(theme(4), 382_080),
                start(bridge(131), 382_080, 0),
                stop(bridge(131), 382_560),
                start(theme(1), 382_560, 480),
                stop(theme(1), 477_600),
                start(bridge(112), 477_600, 0),
                stop(bridge(112), 478_080),
                start(theme(2), 478_080, 480),
                stop(theme(2), 573_120),
                start(bridge(121), 573_120, 0),
                stop(bridge(121), 573_600),
                start(theme(3), 573_600, 480),
                stop(theme(3), 668_640),
                start(bridge(113), 668_640, 0),
                stop(bridge(113), 669_120),
                start(theme(4), 669_120, 480),
                stop(theme(4), 764_160),
                start(bridge(131), 764_160, 0),
                stop(bridge(131), 764_640),
                start(theme(1), 764_640, 480),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
            next: Some(859_680),
        }],
    );
}

/// A song of one scene: the last frame, then the first.
#[test]
fn one_scene_literal_seam() {
    check(
        graph_one_literal(),
        1,
        &[Op::Advance(300_000)],
        &[Row {
            actions: vec![
                start(bridge(100), 0, 0),
                stop(bridge(100), 480),
                start(theme(1), 480, 480),
                stop(theme(1), 96_000),
                start(theme(1), 96_000, 0),
                stop(theme(1), 192_000),
                start(theme(1), 192_000, 0),
                stop(theme(1), 288_000),
                start(theme(1), 288_000, 0),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(1), 1, None, 3, None, 0, false, None),
            next: Some(384_000),
        }],
    );
}

/// A song of one scene whose seam is a clip.
#[test]
fn one_scene_fade_seam() {
    check(
        graph_one_fade(),
        1,
        &[Op::Advance(300_000)],
        &[Row {
            actions: vec![
                start(bridge(100), 0, 0),
                stop(bridge(100), 480),
                start(theme(1), 480, 480),
                stop(theme(1), 95_520),
                start(bridge(111), 95_520, 0),
                stop(bridge(111), 96_000),
                start(theme(1), 96_000, 480),
                stop(theme(1), 191_040),
                start(bridge(111), 191_040, 0),
                stop(bridge(111), 191_520),
                start(theme(1), 191_520, 480),
                stop(theme(1), 286_560),
                start(bridge(111), 286_560, 0),
                stop(bridge(111), 287_040),
                start(theme(1), 287_040, 480),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(1), 1, None, 3, None, 0, false, None),
            next: Some(382_080),
        }],
    );
}

/// Finish leaves through the exit join at its leave point in the pass that is playing.
#[test]
fn one_scene_finish() {
    check(
        graph_one_literal(),
        1,
        &[
            Op::Advance(100_000),
            Op::Finish(100_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 96_000),
                    start(theme(1), 96_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 1, None, 0, false, None),
                next: Some(192_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 191_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 1, None, 0, true, None),
                next: Some(191_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 191_520),
                    start(bridge(141), 191_520, 0),
                    stop(bridge(141), 192_000),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(192_000)),
                next: None,
            },
        ],
    );
}

/// No exit join: a cut at the scene's last frame.
#[test]
fn one_scene_finish_without_an_exit() {
    check(
        graph_one_fade(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(10_000),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 96_000,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![stop(theme(1), 96_000)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(96_000)),
                next: None,
            },
        ],
    );
}

/// Place 4 instead of place 2, at that join's own leave point.
#[test]
fn ask_replaces_the_own_move() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 10_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(113), 95_520, 0),
                    stop(bridge(113), 96_000),
                    start(theme(4), 96_000, 480),
                    stop(theme(4), 191_040),
                    start(bridge(144), 191_040, 0),
                    stop(bridge(144), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// The last frame at which the own move can be replaced.
#[test]
fn ask_one_frame_before_the_own_move_leaves() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 95_519),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(113), 95_520, 0),
                    stop(bridge(113), 96_000),
                    start(theme(4), 96_000, 480),
                    stop(theme(4), 191_040),
                    start(bridge(144), 191_040, 0),
                    stop(bridge(144), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// The own move to place 2 is committed at its leave point.
#[test]
fn ask_when_the_own_move_leaves_is_too_late() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 95_520),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_TOO_LATE")),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// In place 2 the join to 4 leaves 384 frames after the own move's. Asked between them, the own move is committed.
#[test]
fn ask_between_two_leave_points_is_too_late() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(126_480),
            Op::Ask(4, 191_320),
            Op::Advance(600_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_TOO_LATE")),
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                    stop(theme(3), 286_560),
                    start(bridge(113), 286_560, 0),
                    stop(bridge(113), 287_040),
                    start(theme(4), 287_040, 480),
                    stop(theme(4), 382_080),
                    start(bridge(144), 382_080, 0),
                    stop(bridge(144), 382_560),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(430_560)),
                next: None,
            },
        ],
    );
}

/// Nothing is pending and the clip starts at the exit, so that frame is in time.
#[test]
fn finish_at_its_exit_frame_still_fits() {
    check(
        graph_one_literal(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(95_520),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(141), 95_520, 0),
                    stop(bridge(141), 96_000),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(96_000)),
                next: None,
            },
        ],
    );
}

/// The exit join whole or not at all: the scene meets itself once more.
#[test]
fn finish_one_frame_late_waits_one_pass() {
    check(
        graph_one_literal(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(95_521),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 191_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 96_000),
                    start(theme(1), 96_000, 0),
                    stop(theme(1), 191_520),
                    start(bridge(141), 191_520, 0),
                    stop(bridge(141), 192_000),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(192_000)),
                next: None,
            },
        ],
    );
}

/// Nothing of the listener's is pending: already playing.
#[test]
fn ask_for_the_playing_place_keeps_the_own_move() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(1, 10_000),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::AlreadyPlaying)),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// The request is taken back and the arrangement goes on to place 2.
#[test]
fn ask_then_ask_back_restores_the_own_move() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 10_000),
            Op::Ask(1, 20_000),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::ChangeCancelled {
                    cancelled: ThemeId(4),
                })),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// The answer names what it replaced.
#[test]
fn ask_twice_the_last_wins() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(106_480),
            Op::Ask(4, 106_480),
            Op::Ask(3, 116_480),
            Op::Advance(400_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(theme(2), 2, Some(4), 0, None, 0, false, None),
                next: Some(191_424),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(3),
                    exit_frame: 191_040,
                    replaced: Some(ThemeId(4)),
                })),
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                    stop(theme(3), 286_560),
                    start(bridge(113), 286_560, 0),
                    stop(bridge(113), 287_040),
                    start(theme(4), 287_040, 480),
                    stop(theme(4), 382_080),
                    start(bridge(144), 382_080, 0),
                    stop(bridge(144), 382_560),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(430_560)),
                next: None,
            },
        ],
    );
}

/// SCENE_NO_JOIN.
#[test]
fn ask_with_no_join() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(3, 10_000),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_NO_JOIN")),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Kept: made at the first frame of place 2, and answered now with that answer.
#[test]
fn ask_inside_a_clip() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(4, 95_620),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(bridge(112), 2, Some(4), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_424),
                    start(bridge(123), 191_424, 0),
                    stop(bridge(123), 215_424),
                    start(theme(4), 215_424, 96),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, true, None),
                next: Some(310_848),
            },
        ],
    );
}

/// Before the first advance nothing plays (refused); in the entrance clip it is kept.
#[test]
fn ask_in_the_entrance_clip() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Ask(4, 0),
            Op::Advance(100),
            Op::Ask(4, 100),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_IN_TRANSITION")),
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, None),
                next: Some(0),
            },
            Row {
                actions: vec![start(bridge(100), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(bridge(100), 1, None, 0, None, 0, false, None),
                next: Some(480),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(bridge(100), 1, Some(4), 0, None, 0, false, None),
                next: Some(480),
            },
            Row {
                actions: vec![
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(113), 95_520, 0),
                    stop(bridge(113), 96_000),
                    start(theme(4), 96_000, 480),
                    stop(theme(4), 191_040),
                    start(bridge(144), 191_040, 0),
                    stop(bridge(144), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// Asking for the scene the clip leads to takes the kept request back.
#[test]
fn kept_request_then_the_destination() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(4, 95_620),
            Op::Ask(2, 95_720),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(bridge(112), 2, Some(4), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::ChangeCancelled {
                    cancelled: ThemeId(4),
                })),
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// The last word wins and the answer names what it replaced.
#[test]
fn kept_request_replaced() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(4, 95_620),
            Op::Ask(3, 95_720),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(bridge(112), 2, Some(4), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(3),
                    exit_frame: 191_040,
                    replaced: Some(ThemeId(4)),
                })),
                snapshot: snap(bridge(112), 2, Some(3), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Cancel gives the kept request back; the own move goes on.
#[test]
fn kept_request_cancelled() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(4, 95_620),
            Op::Cancel(95_720),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(bridge(112), 2, Some(4), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Ok(ThemeId(4))),
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Refused now as it would be refused then: place 2 has no join to place 1.
#[test]
fn kept_request_with_no_join() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(1, 95_620),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_NO_JOIN")),
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Finish asked in a clip: place 2 plays and leaves through its exit.
#[test]
fn kept_finish() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Finish(95_620),
            Op::Advance(400_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 191_040,
                    replaced: None,
                })),
                snapshot: snap(bridge(112), 2, None, 0, None, 0, true, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(142), 191_040, 0),
                    stop(bridge(142), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// Nothing follows the exit clip: SCENE_IN_TRANSITION.
#[test]
fn ask_in_the_exit_clip() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(10_000),
            Op::Advance(95_620),
            Op::Ask(2, 95_620),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![stop(theme(1), 95_520), start(bridge(141), 95_520, 0)],
                said: Said::Nothing,
                snapshot: snap(bridge(141), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_IN_TRANSITION")),
                snapshot: snap(bridge(141), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![stop(bridge(141), 96_000)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
        ],
    );
}

/// The own move returns.
#[test]
fn cancel_takes_a_request_back() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 10_000),
            Op::Cancel(20_000),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Ok(ThemeId(4))),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Its clip starts at that frame.
#[test]
fn cancel_when_the_request_leaves_is_too_late() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 10_000),
            Op::Cancel(95_520),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Err("STAY_TOO_LATE")),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(113), 95_520, 0),
                    stop(bridge(113), 96_000),
                    start(theme(4), 96_000, 480),
                    stop(theme(4), 191_040),
                    start(bridge(144), 191_040, 0),
                    stop(bridge(144), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// The own move leaves at the same frame and is taken.
#[test]
fn cancel_one_frame_before_the_request_leaves() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 10_000),
            Op::Cancel(95_519),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Ok(ThemeId(4))),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// The first pass of place 2 cannot take its seam: a cut at its last frame, then the seam each pass.
#[test]
fn entered_after_the_seams_leave_point() {
    check(
        graph_late_for_the_seam(),
        1,
        &[Op::Advance(300_000)],
        &[Row {
            actions: vec![
                start(theme(1), 0, 0),
                stop(theme(1), 96_000),
                start(theme(2), 96_000, 95_800),
                stop(theme(2), 96_200),
                start(theme(2), 96_200, 0),
                stop(theme(2), 191_720),
                start(bridge(122), 191_720, 0),
                stop(bridge(122), 192_200),
                start(theme(2), 192_200, 480),
                stop(theme(2), 287_240),
                start(bridge(122), 287_240, 0),
                stop(bridge(122), 287_720),
                start(theme(2), 287_720, 480),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(2), 2, None, 3, None, 0, false, None),
            next: Some(382_760),
        }],
    );
}

/// The arrangement's own move is not the listener's to cancel.
#[test]
fn cancel_with_only_the_own_move() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Cancel(20_000),
            Op::Advance(200_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Err("NOTHING_PENDING")),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Out through place 1's exit join, then the silence.
#[test]
fn finish_replaces_the_own_move() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(10_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(141), 95_520, 0),
                    stop(bridge(141), 96_000),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
        ],
    );
}

/// The last press wins.
#[test]
fn finish_then_ask_takes_it_back() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(10_000),
            Op::Ask(4, 20_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: Some(END),
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(113), 95_520, 0),
                    stop(bridge(113), 96_000),
                    start(theme(4), 96_000, 480),
                    stop(theme(4), 191_040),
                    start(bridge(144), 191_040, 0),
                    stop(bridge(144), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// Queued once.
#[test]
fn finish_twice() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(10_000),
            Op::Finish(20_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(141), 95_520, 0),
                    stop(bridge(141), 96_000),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
        ],
    );
}

/// The song has ended.
#[test]
fn after_the_end_nothing() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Finish(10_000),
            Op::Advance(300_000),
            Op::Ask(2, 300_000),
            Op::Stay(300_000),
            Op::Advance(900_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, None, 0, None, 0, true, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(141), 95_520, 0),
                    stop(bridge(141), 96_000),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_IN_TRANSITION")),
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
            Row {
                actions: vec![],
                said: Said::Stay(Err("STAY_IN_TRANSITION")),
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
            Row {
                actions: vec![],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, Some(144_000)),
                next: None,
            },
        ],
    );
}

/// At the region's end back to its start, once; the own move happens 24,000 frames later.
#[test]
fn authored_stay() {
    check(
        graph_arranged(),
        1,
        &[Op::Advance(10_000), Op::Stay(10_000), Op::Advance(250_000)],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 48_000),
                    start(theme(1), 48_000, 24_000),
                    stop(theme(1), 119_520),
                    start(bridge(112), 119_520, 0),
                    stop(bridge(112), 120_000),
                    start(theme(2), 120_000, 480),
                    stop(theme(2), 215_040),
                    start(bridge(121), 215_040, 0),
                    stop(bridge(121), 215_520),
                    start(theme(3), 215_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(310_560),
            },
        ],
    );
}

/// The last frame at which the region can still be repeated.
#[test]
fn authored_stay_one_frame_before_its_end() {
    check(
        graph_arranged(),
        1,
        &[Op::Advance(10_000), Op::Stay(47_999), Op::Advance(250_000)],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 48_000),
                    start(theme(1), 48_000, 24_000),
                    stop(theme(1), 119_520),
                    start(bridge(112), 119_520, 0),
                    stop(bridge(112), 120_000),
                    start(theme(2), 120_000, 480),
                    stop(theme(2), 215_040),
                    start(bridge(121), 215_040, 0),
                    stop(bridge(121), 215_520),
                    start(theme(3), 215_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(310_560),
            },
        ],
    );
}

/// Choice (a), ruled: the whole scene once more at its seam; the Stay is spent.
#[test]
fn authored_stay_after_its_end_takes_the_seam() {
    check(
        graph_arranged(),
        1,
        &[Op::Advance(10_000), Op::Stay(48_000), Op::Advance(250_000)],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(96_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(96_000), 1, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 96_000),
                    start(theme(1), 96_000, 0),
                    stop(theme(1), 191_520),
                    start(bridge(112), 191_520, 0),
                    stop(bridge(112), 192_000),
                    start(theme(2), 192_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(287_040),
            },
        ],
    );
}

/// One Stay a visit.
#[test]
fn authored_stay_spent() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Stay(10_000),
            Op::Advance(60_000),
            Op::Stay(60_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![stop(theme(1), 48_000), start(theme(1), 48_000, 24_000)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 1, false, None),
                next: Some(119_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Err("STAY_SPENT")),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 1, false, None),
                next: Some(119_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 119_520),
                    start(bridge(112), 119_520, 0),
                    stop(bridge(112), 120_000),
                    start(theme(2), 120_000, 480),
                    stop(theme(2), 215_040),
                    start(bridge(121), 215_040, 0),
                    stop(bridge(121), 215_520),
                    start(theme(3), 215_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(310_560),
            },
        ],
    );
}

/// The own move returns and the Stay is given back.
#[test]
fn authored_stay_withdrawn() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Stay(10_000),
            Op::Withdraw(20_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![],
                said: Said::Withdrawn(Ok(48_000)),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// STAY_HELD_CHANGE_CANCELLED, as today.
#[test]
fn authored_stay_takes_a_request_back() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(4, 10_000),
            Op::Stay(20_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: Some(ThemeId(4)),
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 48_000),
                    start(theme(1), 48_000, 24_000),
                    stop(theme(1), 119_520),
                    start(bridge(112), 119_520, 0),
                    stop(bridge(112), 120_000),
                    start(theme(2), 120_000, 480),
                    stop(theme(2), 215_040),
                    start(bridge(121), 215_040, 0),
                    stop(bridge(121), 215_520),
                    start(theme(3), 215_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(310_560),
            },
        ],
    );
}

/// The latest word wins and the Stay is given back.
#[test]
fn ask_releases_an_authored_stay() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Stay(10_000),
            Op::Ask(4, 20_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 95_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(4), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(113), 95_520, 0),
                    stop(bridge(113), 96_000),
                    start(theme(4), 96_000, 480),
                    stop(theme(4), 191_040),
                    start(bridge(144), 191_040, 0),
                    stop(bridge(144), 191_520),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(239_520)),
                next: None,
            },
        ],
    );
}

/// Place 2 has no authored Stay: the whole scene again at its seam, then on.
#[test]
fn seam_stay_where_none_is_authored() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(106_480),
            Op::Stay(106_480),
            Op::Advance(500_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(2),
                    cancelled: None,
                    held_boundary: Some(191_520),
                })),
                snapshot: snap(theme(2), 2, None, 0, Some(191_520), 1, false, None),
                next: Some(191_520),
            },
            Row {
                actions: vec![
                    stop(theme(2), 191_520),
                    start(theme(2), 191_520, 0),
                    stop(theme(2), 287_040),
                    start(bridge(121), 287_040, 0),
                    stop(bridge(121), 287_520),
                    start(theme(3), 287_520, 480),
                    stop(theme(3), 382_560),
                    start(bridge(113), 382_560, 0),
                    stop(bridge(113), 383_040),
                    start(theme(4), 383_040, 480),
                    stop(theme(4), 478_080),
                    start(bridge(144), 478_080, 0),
                    stop(bridge(144), 478_560),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(526_560)),
                next: None,
            },
        ],
    );
}

/// Nothing sounds different; the Stay is used.
#[test]
fn seam_stay_in_a_one_scene_song() {
    check(
        graph_one_literal(),
        1,
        &[Op::Advance(10_000), Op::Stay(10_000), Op::Advance(300_000)],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(96_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(96_000), 1, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 96_000),
                    start(theme(1), 96_000, 0),
                    stop(theme(1), 192_000),
                    start(theme(1), 192_000, 0),
                    stop(theme(1), 288_000),
                    start(theme(1), 288_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 3, None, 1, false, None),
                next: Some(384_000),
            },
        ],
    );
}

/// STAY_IN_TRANSITION for the 480 frames of the seam.
#[test]
fn stay_in_a_seam_clip() {
    check(
        graph_one_fade(),
        1,
        &[Op::Advance(95_530), Op::Stay(95_530), Op::Advance(200_000)],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(111), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(111), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Err("STAY_IN_TRANSITION")),
                snapshot: snap(bridge(111), 1, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(111), 96_000),
                    start(theme(1), 96_000, 480),
                    stop(theme(1), 191_040),
                    start(bridge(111), 191_040, 0),
                    stop(bridge(111), 191_520),
                    start(theme(1), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, None, 2, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// Review 1: place 2 is entered at 60,000 and left at 36,000: one seam, then go.
#[test]
fn entered_after_the_leave_point() {
    check(
        graph_late_entry(),
        1,
        &[Op::Advance(500_000)],
        &[Row {
            actions: vec![
                start(theme(1), 0, 0),
                stop(theme(1), 96_000),
                start(theme(2), 96_000, 60_000),
                stop(theme(2), 132_000),
                start(theme(2), 132_000, 0),
                stop(theme(2), 168_000),
                start(theme(3), 168_000, 0),
                stop(theme(3), 264_000),
                start(theme(1), 264_000, 0),
                stop(theme(1), 360_000),
                start(theme(2), 360_000, 60_000),
                stop(theme(2), 396_000),
                start(theme(2), 396_000, 0),
                stop(theme(2), 432_000),
                start(theme(3), 432_000, 0),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(3), 3, Some(1), 0, None, 0, false, None),
            next: Some(528_000),
        }],
    );
}

/// The join to place 3 leaves at 36,000 and frame 50,000 is playing: the scene meets itself once, then goes. The answer carries the later frame.
#[test]
fn ask_after_the_leave_point_waits_one_seam() {
    check(
        graph_late_entry(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(3, 50_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(3),
                    exit_frame: 132_000,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(3), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 96_000),
                    start(theme(1), 96_000, 0),
                    stop(theme(1), 132_000),
                    start(theme(3), 132_000, 0),
                    stop(theme(3), 228_000),
                    start(theme(1), 228_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(324_000),
            },
        ],
    );
}

/// The last frame for this pass.
#[test]
fn ask_at_the_leave_point_goes_in_this_pass() {
    check(
        graph_late_entry(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(3, 36_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(3),
                    exit_frame: 36_000,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(3), 0, None, 0, false, None),
                next: Some(36_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 36_000),
                    start(theme(3), 36_000, 0),
                    stop(theme(3), 132_000),
                    start(theme(1), 132_000, 0),
                    stop(theme(1), 228_000),
                    start(theme(2), 228_000, 60_000),
                    stop(theme(2), 264_000),
                    start(theme(2), 264_000, 0),
                    stop(theme(2), 300_000),
                    start(theme(3), 300_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(1), 0, None, 0, false, None),
                next: Some(396_000),
            },
        ],
    );
}

/// Review 2: the own move from place 2 leaves at 100 and its seam enters at 480: a cut at the last frame.
#[test]
fn a_leave_point_no_pass_reaches() {
    check(
        graph_unreachable(),
        1,
        &[Op::Advance(500_000)],
        &[Row {
            actions: vec![
                start(theme(1), 0, 0),
                stop(theme(1), 96_000),
                start(theme(2), 96_000, 480),
                stop(theme(2), 191_520),
                start(theme(1), 191_520, 0),
                stop(theme(1), 287_520),
                start(theme(2), 287_520, 480),
                stop(theme(2), 383_040),
                start(theme(1), 383_040, 0),
                stop(theme(1), 479_040),
                start(theme(2), 479_040, 480),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(2), 2, Some(1), 0, None, 0, false, None),
            next: Some(574_560),
        }],
    );
}

/// Review 2: refused at once, SCENE_NO_JOIN.
#[test]
fn ask_for_a_leave_point_no_pass_reaches() {
    check(
        graph_unreachable(),
        1,
        &[
            Op::Advance(96_000),
            Op::Finish(96_010),
            Op::Ask(1, 96_020),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![
                    start(theme(1), 0, 0),
                    stop(theme(1), 96_000),
                    start(theme(2), 96_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(1), 0, None, 0, false, None),
                next: Some(191_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: END,
                    exit_frame: 191_520,
                    replaced: None,
                })),
                snapshot: snap(theme(2), 2, None, 0, None, 0, true, None),
                next: Some(191_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_NO_JOIN")),
                snapshot: snap(theme(2), 2, None, 0, None, 0, true, None),
                next: Some(191_520),
            },
            Row {
                actions: vec![stop(theme(2), 191_520)],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, None, 0, None, 0, false, Some(191_520)),
                next: None,
            },
        ],
    );
}

/// Review 3: no authored Stay for this pass; the seam.
#[test]
fn stay_when_the_wrap_leaves_before_the_region() {
    check(
        graph_wrap_before_region(),
        1,
        &[Op::Advance(10_000), Op::Stay(10_000), Op::Advance(400_000)],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(50_000),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(96_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(96_000), 1, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 96_000),
                    start(theme(1), 96_000, 0),
                    stop(theme(1), 146_000),
                    start(theme(2), 146_000, 0),
                    stop(theme(2), 242_000),
                    start(theme(1), 242_000, 0),
                    stop(theme(1), 292_000),
                    start(theme(2), 292_000, 0),
                    stop(theme(2), 388_000),
                    start(theme(1), 388_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(438_000),
            },
        ],
    );
}

/// Review 3: the region plays again and the wrap leaves at 70,000 of the second time.
#[test]
fn stay_when_the_wrap_leaves_inside_the_region() {
    check(
        graph_wrap_inside_region(),
        1,
        &[Op::Advance(10_000), Op::Stay(10_000), Op::Advance(400_000)],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(70_000),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(80_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(80_000), 1, false, None),
                next: Some(80_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 80_000),
                    start(theme(1), 80_000, 60_000),
                    stop(theme(1), 90_000),
                    start(theme(2), 90_000, 0),
                    stop(theme(2), 186_000),
                    start(theme(1), 186_000, 0),
                    stop(theme(1), 256_000),
                    start(theme(2), 256_000, 0),
                    stop(theme(2), 352_000),
                    start(theme(1), 352_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(422_000),
            },
        ],
    );
}

/// The region ends after the seam would leave: the pass plays to the region's end.
#[test]
fn authored_region_past_the_seams_leave_point() {
    check(
        graph_region_past_seam(),
        1,
        &[Op::Advance(10_000), Op::Stay(10_000), Op::Advance(300_000)],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_904),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(95_904),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(95_904), 1, false, None),
                next: Some(95_904),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_904),
                    start(theme(1), 95_904, 48_000),
                    stop(theme(1), 143_808),
                    start(bridge(112), 143_808, 0),
                    stop(bridge(112), 143_904),
                    start(theme(2), 143_904, 96),
                    stop(theme(2), 239_808),
                    start(theme(2), 239_808, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, None, 1, None, 0, false, None),
                next: Some(335_808),
            },
        ],
    );
}

/// The next pass starts at the seam's enter frame, 480: the change leaves at 36,000 of that pass, no later.
#[test]
fn ask_after_the_leave_point_waits_one_fading_seam() {
    check(
        graph_early_leave_past_a_fading_seam(),
        1,
        &[
            Op::Advance(10_000),
            Op::Ask(2, 50_000),
            Op::Advance(300_000),
        ],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(3), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(2),
                    exit_frame: 131_520,
                    replaced: None,
                })),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(111), 95_520, 0),
                    stop(bridge(111), 96_000),
                    start(theme(1), 96_000, 480),
                    stop(theme(1), 131_520),
                    start(bridge(112), 131_520, 0),
                    stop(bridge(112), 132_000),
                    start(theme(2), 132_000, 480),
                    stop(theme(2), 227_520),
                    start(theme(2), 227_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, None, 1, None, 0, false, None),
                next: Some(323_520),
            },
        ],
    );
}

/// The seam can still be taken: no frame of place 2, then its seam.
#[test]
fn entered_exactly_at_the_seams_leave_point() {
    check(
        graph_entered_at_the_seams_leave(),
        1,
        &[Op::Advance(300_000)],
        &[Row {
            actions: vec![
                start(theme(1), 0, 0),
                stop(theme(1), 96_000),
                start(theme(2), 96_000, 95_520),
                stop(theme(2), 96_000),
                start(bridge(122), 96_000, 0),
                stop(bridge(122), 96_480),
                start(theme(2), 96_480, 480),
                stop(theme(2), 191_520),
                start(bridge(122), 191_520, 0),
                stop(bridge(122), 192_000),
                start(theme(2), 192_000, 480),
                stop(theme(2), 287_040),
                start(bridge(122), 287_040, 0),
                stop(bridge(122), 287_520),
                start(theme(2), 287_520, 480),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(2), 2, None, 3, None, 0, false, None),
            next: Some(382_560),
        }],
    );
}

/// The request leaves 384 frames later, so it can be cancelled, and the own move still leaves at this frame.
#[test]
fn cancel_exactly_at_the_own_exit() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(106_480),
            Op::Ask(4, 106_480),
            Op::Cancel(191_040),
            Op::Advance(400_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(theme(2), 2, Some(4), 0, None, 0, false, None),
                next: Some(191_424),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Ok(ThemeId(4))),
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                    stop(theme(3), 286_560),
                    start(bridge(113), 286_560, 0),
                    stop(bridge(113), 287_040),
                    start(theme(4), 287_040, 480),
                    stop(theme(4), 382_080),
                    start(bridge(144), 382_080, 0),
                    stop(bridge(144), 382_560),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(430_560)),
                next: None,
            },
        ],
    );
}

/// The seam is 480 frames later, so the Stay can be withdrawn, and the own move still leaves at this frame.
#[test]
fn withdraw_exactly_at_the_own_exit() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(106_480),
            Op::Stay(106_480),
            Op::Withdraw(191_040),
            Op::Advance(400_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(2),
                    cancelled: None,
                    held_boundary: Some(191_520),
                })),
                snapshot: snap(theme(2), 2, None, 0, Some(191_520), 1, false, None),
                next: Some(191_520),
            },
            Row {
                actions: vec![],
                said: Said::Withdrawn(Ok(191_520)),
                snapshot: snap(theme(2), 2, Some(3), 0, None, 0, false, None),
                next: Some(191_040),
            },
            Row {
                actions: vec![
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                    stop(theme(3), 286_560),
                    start(bridge(113), 286_560, 0),
                    stop(bridge(113), 287_040),
                    start(theme(4), 287_040, 480),
                    stop(theme(4), 382_080),
                    start(bridge(144), 382_080, 0),
                    stop(bridge(144), 382_560),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, false, Some(430_560)),
                next: None,
            },
        ],
    );
}

/// The region plays to its end, goes back, and the wrap leaves there at once.
#[test]
fn stay_when_the_wrap_leaves_at_the_regions_start() {
    check(
        graph_wrap_at_region_start(),
        1,
        &[Op::Advance(10_000), Op::Stay(10_000), Op::Advance(300_000)],
        &[
            Row {
                actions: vec![start(theme(1), 0, 0)],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(60_000),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(80_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(80_000), 1, false, None),
                next: Some(80_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 80_000),
                    start(theme(1), 80_000, 60_000),
                    stop(theme(1), 80_000),
                    start(theme(2), 80_000, 0),
                    stop(theme(2), 176_000),
                    start(theme(2), 176_000, 0),
                    stop(theme(2), 272_000),
                    start(theme(2), 272_000, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(2), 2, None, 2, None, 0, false, None),
                next: Some(368_000),
            },
        ],
    );
}

/// The own move is committed at its leave point, before anything is rendered there.
#[test]
fn stay_at_the_frame_the_pass_ends_is_too_late() {
    check(
        graph_arranged(),
        1,
        &[Op::Advance(10_000), Op::Stay(95_520), Op::Advance(250_000)],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Err("STAY_TOO_LATE")),
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// The region goes back at that frame.
#[test]
fn withdraw_at_the_frame_the_stay_takes_effect_is_too_late() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(10_000),
            Op::Stay(10_000),
            Op::Withdraw(48_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
                next: Some(95_520),
            },
            Row {
                actions: vec![],
                said: Said::Stay(Ok(StayAccepted {
                    theme: ThemeId(1),
                    cancelled: None,
                    held_boundary: Some(48_000),
                })),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![],
                said: Said::Withdrawn(Err("STAY_COMMITTED")),
                snapshot: snap(theme(1), 1, None, 0, Some(48_000), 1, false, None),
                next: Some(48_000),
            },
            Row {
                actions: vec![
                    stop(theme(1), 48_000),
                    start(theme(1), 48_000, 24_000),
                    stop(theme(1), 119_520),
                    start(bridge(112), 119_520, 0),
                    stop(bridge(112), 120_000),
                    start(theme(2), 120_000, 480),
                    stop(theme(2), 215_040),
                    start(bridge(121), 215_040, 0),
                    stop(bridge(121), 215_520),
                    start(theme(3), 215_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(310_560),
            },
        ],
    );
}

/// The clip is over at that frame and place 2 has not been started: advance first, then ask.
#[test]
fn ask_at_the_frame_a_clip_ends_is_in_transition() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(4, 96_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Err("SCENE_IN_TRANSITION")),
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_040),
                    start(bridge(121), 191_040, 0),
                    stop(bridge(121), 191_520),
                    start(theme(3), 191_520, 480),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(3), 3, Some(4), 0, None, 0, false, None),
                next: Some(286_560),
            },
        ],
    );
}

/// The kept request is made at that frame, so it can no longer be taken back there.
#[test]
fn cancel_a_kept_request_at_the_frame_the_clip_ends() {
    check(
        graph_arranged(),
        1,
        &[
            Op::Advance(95_620),
            Op::Ask(4, 95_620),
            Op::Cancel(96_000),
            Op::Advance(250_000),
        ],
        &[
            Row {
                actions: vec![
                    start(bridge(100), 0, 0),
                    stop(bridge(100), 480),
                    start(theme(1), 480, 480),
                    stop(theme(1), 95_520),
                    start(bridge(112), 95_520, 0),
                ],
                said: Said::Nothing,
                snapshot: snap(bridge(112), 2, None, 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Request(Ok(RequestAccepted::Queued {
                    to: ThemeId(4),
                    exit_frame: 191_424,
                    replaced: None,
                })),
                snapshot: snap(bridge(112), 2, Some(4), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![],
                said: Said::Cancelled(Err("STAY_IN_TRANSITION")),
                snapshot: snap(bridge(112), 2, Some(4), 0, None, 0, false, None),
                next: Some(96_000),
            },
            Row {
                actions: vec![
                    stop(bridge(112), 96_000),
                    start(theme(2), 96_000, 480),
                    stop(theme(2), 191_424),
                    start(bridge(123), 191_424, 0),
                    stop(bridge(123), 215_424),
                    start(theme(4), 215_424, 96),
                ],
                said: Said::Nothing,
                snapshot: snap(theme(4), 4, None, 0, None, 0, true, None),
                next: Some(310_848),
            },
        ],
    );
}

/// One seam, then the next pass starts at the leave point and the move is taken at once: no cut at the last frame.
#[test]
fn own_leave_point_exactly_at_the_seams_enter() {
    check(
        graph_own_leave_at_the_seams_enter(),
        1,
        &[Op::Advance(300_000)],
        &[Row {
            actions: vec![
                start(theme(1), 0, 0),
                stop(theme(1), 96_000),
                start(theme(2), 96_000, 60_000),
                stop(theme(2), 131_520),
                start(bridge(122), 131_520, 0),
                stop(bridge(122), 132_000),
                start(theme(2), 132_000, 480),
                stop(theme(2), 132_000),
                start(theme(1), 132_000, 0),
                stop(theme(1), 228_000),
                start(theme(2), 228_000, 60_000),
                stop(theme(2), 263_520),
                start(bridge(122), 263_520, 0),
                stop(bridge(122), 264_000),
                start(theme(2), 264_000, 480),
                stop(theme(2), 264_000),
                start(theme(1), 264_000, 0),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
            next: Some(360_000),
        }],
    );
}

/// Review 6: one frame of scene between clips of one frame.
#[test]
fn scenes_of_one_frame() {
    check(
        graph_one_frame(),
        1,
        &[Op::Advance(12)],
        &[Row {
            actions: vec![
                start(theme(1), 0, 0),
                stop(theme(1), 1),
                start(bridge(112), 1, 0),
                stop(bridge(112), 2),
                start(theme(2), 2, 5),
                stop(theme(2), 3),
                start(bridge(121), 3, 0),
                stop(bridge(121), 4),
                start(theme(1), 4, 0),
                stop(theme(1), 5),
                start(bridge(112), 5, 0),
                stop(bridge(112), 6),
                start(theme(2), 6, 5),
                stop(theme(2), 7),
                start(bridge(121), 7, 0),
                stop(bridge(121), 8),
                start(theme(1), 8, 0),
                stop(theme(1), 9),
                start(bridge(112), 9, 0),
                stop(bridge(112), 10),
                start(theme(2), 10, 5),
                stop(theme(2), 11),
                start(bridge(121), 11, 0),
                stop(bridge(121), 12),
                start(theme(1), 12, 0),
            ],
            said: Said::Nothing,
            snapshot: snap(theme(1), 1, Some(2), 0, None, 0, false, None),
            next: Some(13),
        }],
    );
}

/// The constructor refuses a clip of no frames.
#[test]
fn refuses_a_clip_of_no_frames() {
    assert!(
        graph(
            1,
            Some(clip(0, 480, 100, 480)),
            48_000,
            vec![
                place(
                    1,
                    96_000,
                    cut(96_000, 0),
                    Some(cut(48_000, 24_000)),
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(2))
                ),
                place(
                    2,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 142, 480)),
                    Step::To(ThemeId(3))
                ),
                place(
                    3,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(4))
                ),
                place(
                    4,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 144, 480)),
                    Step::End
                ),
            ],
            vec![
                (1, 2, clip(95_520, 480, 112, 0)),
                (2, 3, clip(95_520, 480, 121, 480)),
                (3, 4, clip(95_520, 480, 113, 480)),
                (1, 4, clip(95_520, 480, 113, 480)),
                (2, 4, clip(95_904, 96, 123, 24_000)),
                (4, 1, clip(95_520, 480, 131, 480)),
                (3, 2, clip(95_520, 480, 112, 480)),
            ],
        )
        .is_err()
    );
}

/// The constructor refuses a seam that plays no frame.
#[test]
fn refuses_a_seam_that_plays_no_frame() {
    assert!(
        graph(
            1,
            Some(clip(0, 480, 100, 480)),
            48_000,
            vec![
                place(
                    1,
                    96_000,
                    cut(0, 0),
                    Some(cut(48_000, 24_000)),
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(2))
                ),
                place(
                    2,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 142, 480)),
                    Step::To(ThemeId(3))
                ),
                place(
                    3,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(4))
                ),
                place(
                    4,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 144, 480)),
                    Step::End
                ),
            ],
            vec![
                (1, 2, clip(95_520, 480, 112, 480)),
                (2, 3, clip(95_520, 480, 121, 480)),
                (3, 4, clip(95_520, 480, 113, 480)),
                (1, 4, clip(95_520, 480, 113, 480)),
                (2, 4, clip(95_904, 96, 123, 24_000)),
                (4, 1, clip(95_520, 480, 131, 480)),
                (3, 2, clip(95_520, 480, 112, 480)),
            ],
        )
        .is_err()
    );
}

/// The constructor refuses an authored Stay that plays no frame.
#[test]
fn refuses_an_authored_stay_that_plays_no_frame() {
    assert!(
        graph(
            1,
            Some(clip(0, 480, 100, 480)),
            48_000,
            vec![
                place(
                    1,
                    96_000,
                    cut(96_000, 0),
                    Some(cut(24_000, 24_000)),
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(2))
                ),
                place(
                    2,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 142, 480)),
                    Step::To(ThemeId(3))
                ),
                place(
                    3,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(4))
                ),
                place(
                    4,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 144, 480)),
                    Step::End
                ),
            ],
            vec![
                (1, 2, clip(95_520, 480, 112, 480)),
                (2, 3, clip(95_520, 480, 121, 480)),
                (3, 4, clip(95_520, 480, 113, 480)),
                (1, 4, clip(95_520, 480, 113, 480)),
                (2, 4, clip(95_904, 96, 123, 24_000)),
                (4, 1, clip(95_520, 480, 131, 480)),
                (3, 2, clip(95_520, 480, 112, 480)),
            ],
        )
        .is_err()
    );
}

/// The constructor refuses no join for the own move.
#[test]
fn refuses_no_join_for_the_own_move() {
    assert!(
        graph(
            1,
            Some(clip(0, 480, 100, 480)),
            48_000,
            vec![
                place(
                    1,
                    96_000,
                    cut(96_000, 0),
                    Some(cut(48_000, 24_000)),
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(2))
                ),
                place(
                    2,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 142, 480)),
                    Step::To(ThemeId(3))
                ),
                place(
                    3,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(4))
                ),
                place(
                    4,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 144, 480)),
                    Step::End
                ),
            ],
            vec![
                (2, 3, clip(95_520, 480, 121, 480)),
                (3, 4, clip(95_520, 480, 113, 480)),
                (1, 4, clip(95_520, 480, 113, 480)),
                (2, 4, clip(95_904, 96, 123, 24_000)),
                (4, 1, clip(95_520, 480, 131, 480)),
                (3, 2, clip(95_520, 480, 112, 480)),
            ],
        )
        .is_err()
    );
}

/// The constructor refuses a place with no frame of sound.
#[test]
fn refuses_a_place_with_no_frame_of_sound() {
    assert!(
        graph(
            1,
            Some(clip(0, 480, 100, 480)),
            48_000,
            vec![
                place(
                    1,
                    96_000,
                    cut(96_000, 0),
                    Some(cut(48_000, 24_000)),
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(2))
                ),
                place(
                    2,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 142, 480)),
                    Step::To(ThemeId(3))
                ),
                place(
                    3,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 141, 480)),
                    Step::To(ThemeId(4))
                ),
                place(
                    4,
                    96_000,
                    cut(96_000, 0),
                    None,
                    Some(clip(95_520, 0, 144, 480)),
                    Step::End
                ),
            ],
            vec![
                (1, 2, cut(95_520, 500)),
                (2, 3, cut(500, 480)),
                (3, 4, clip(95_520, 480, 113, 480)),
                (1, 4, clip(95_520, 480, 113, 480)),
                (2, 4, clip(95_904, 96, 123, 24_000)),
                (4, 1, clip(95_520, 480, 131, 480)),
                (3, 2, clip(95_520, 480, 112, 480)),
            ],
        )
        .is_err()
    );
}
