//! Several joins for one way: another one plays each time, and what is pending stays what was said.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use wayfinder::{
    Alternates, BridgeId, DirectorAction, FrameJoin, JoinDirector, JoinDirectorState, PlaceGraph,
    PlaceSpec, RequestAccepted, SegmentRef, Step, ThemeId, WayfinderError,
};

struct Counting;

thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: it hands every call on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATED.try_with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const A: ThemeId = ThemeId(1);
const B: ThemeId = ThemeId(2);
const A_AGAIN: ThemeId = ThemeId(3);
const B_AGAIN: ThemeId = ThemeId(4);

fn clip(leave_frame: u64, id: u32, frames: u64, enter_frame: u64) -> FrameJoin {
    FrameJoin {
        leave_frame,
        clip: Some((BridgeId(id), frames)),
        enter_frame,
    }
}

/// The ways from `A` to `B` are 10, 11 and 12, each of other frames; back they are 20 and 21.
fn there() -> Vec<FrameJoin> {
    vec![clip(800, 11, 70, 60), clip(950, 12, 200, 0)]
}

fn places() -> Vec<PlaceSpec> {
    let place = |id, next| PlaceSpec {
        id,
        frames: 1_000,
        seam: FrameJoin::cut(1_000, 0),
        stay: Some(FrameJoin::cut(400, 200)),
        end: None,
        next: Step::To(next),
    };
    // The arrangement is A B A B, over and over.
    vec![
        place(A, B),
        place(B, A_AGAIN),
        place(A_AGAIN, B_AGAIN),
        place(B_AGAIN, A),
    ]
}

fn plain() -> PlaceGraph {
    let (on, back) = (clip(900, 10, 50, 50), clip(900, 20, 50, 50));
    let pairs = [(A, B), (A_AGAIN, B_AGAIN), (A, B_AGAIN)].map(|(from, to)| (from, to, on));
    let others = [(B, A_AGAIN), (B_AGAIN, A)].map(|(from, to)| (from, to, back));
    PlaceGraph::new(A, None, 0, places(), [&pairs[..], &others].concat()).unwrap()
}

fn alternates() -> Vec<Alternates> {
    let of = |from, to, way, joins| Alternates {
        from,
        to,
        way,
        joins,
    };
    vec![
        of(A, B, 7, there()),
        of(A_AGAIN, B_AGAIN, 7, there()),
        of(A, B_AGAIN, 7, there()),
        of(B, A_AGAIN, 3, vec![clip(900, 21, 30, 50)]),
        of(B_AGAIN, A, 3, vec![clip(900, 21, 30, 50)]),
    ]
}

fn graph() -> PlaceGraph {
    plain().with_alternates(alternates()).unwrap()
}

/// The clips that start, as they come.
fn clips(actions: &[DirectorAction]) -> Vec<u32> {
    let clip = |action: &DirectorAction| match action {
        DirectorAction::StartSegment {
            segment: SegmentRef::Bridge(id),
            ..
        } => Some(id.0),
        _ => None,
    };
    actions.iter().filter_map(clip).collect()
}

fn play(director: &mut JoinDirector, frames: u64) -> Vec<DirectorAction> {
    let mut out = Vec::new();
    director.advance_to(director.cursor_frame() + frames, &mut out);
    out
}

#[test]
fn each_way_plays_any_of_its_joins_but_never_one_twice_in_a_row() {
    let mut firsts = BTreeMap::new();
    for seed in 0..300 {
        let heard = clips(&play(&mut JoinDirector::with_seed(graph(), seed), 60_000));
        for way in [1, 2] {
            // Wherever in the arrangement: the two places of a scene remember together.
            let way: Vec<u32> = heard.iter().copied().filter(|id| id / 10 == way).collect();
            assert!(way.len() > 20);
            assert!(
                way.windows(2).all(|two| two[0] != two[1]),
                "{seed}: {way:?}"
            );
            assert_eq!(
                way.iter().collect::<BTreeSet<_>>().len(),
                if way[0] < 20 { 3 } else { 2 }
            );
            *firsts.entry(way[0]).or_insert(0) += 1;
        }
    }
    // Any may be the first, each about as often.
    for (ids, share) in [(&[10, 11, 12][..], 100), (&[20, 21], 150)] {
        for id in ids {
            assert!((share - 35..share + 35).contains(&firsts[id]), "{firsts:?}");
        }
    }
}

#[test]
fn after_one_join_the_others_come_equally_often() {
    let heard = clips(&play(&mut JoinDirector::with_seed(graph(), 9), 3_000_000));
    let way: Vec<u32> = heard.into_iter().filter(|id| id / 10 == 1).collect();
    let mut after = BTreeMap::new();
    for two in way.windows(2) {
        *after.entry((two[0], two[1])).or_insert(0) += 1;
    }
    assert_eq!(after.len(), 6);
    let sixth = way.len() / 6;
    assert!(
        after
            .values()
            .all(|n| (sixth * 8 / 10..sixth * 12 / 10).contains(n)),
        "{after:?}"
    );
}

#[test]
fn one_seed_always_plays_the_same_and_in_blocks_of_any_length() {
    let whole = play(&mut JoinDirector::with_seed(graph(), 5), 50_000);
    for block in [1, 97, 512, 4_096] {
        let mut director = JoinDirector::with_seed(graph(), 5);
        let mut out = Vec::new();
        for frame in (0..50_000).step_by(block).chain([50_000]) {
            director.advance_to(frame, &mut out);
        }
        assert_eq!(out, whole, "{block}");
    }
    let others = (6..30).map(|seed| play(&mut JoinDirector::with_seed(graph(), seed), 50_000));
    assert!(others.filter(|other| *other == whole).count() == 0);
}

/// What was said of the next change comes true, whatever was asked and taken back before it.
#[test]
fn a_change_that_is_pending_is_not_drawn_again() {
    for seed in 0..50 {
        let mut director = JoinDirector::with_seed(graph(), seed);
        play(&mut director, 1);
        for _ in 0..40 {
            let now = director.cursor_frame();
            let place = director.snapshot().current_theme;
            let pending = director.pending().unwrap();
            let change = director.next_change().unwrap();
            if let SegmentRef::Theme(A) = director.snapshot().active
                && pending.to == B
            {
                let Ok(RequestAccepted::Queued { exit_frame, .. }) = director.request(B_AGAIN, now)
                else {
                    panic!("no way there")
                };
                assert_eq!(
                    director.request(A, now),
                    Ok(RequestAccepted::ChangeCancelled { cancelled: B_AGAIN })
                );
                let again = director.request(B_AGAIN, now);
                assert!(
                    matches!(again, Ok(RequestAccepted::Queued { exit_frame: at, .. }) if at == exit_frame)
                );
                director.cancel_pending(now).unwrap();
            }
            if director.stay(now).is_ok() {
                director.withdraw_stay(now).unwrap();
            }
            assert_eq!(director.pending(), Some(pending), "{seed} in {place:?}");
            assert_eq!(director.next_change(), Some(change));
            let said = director.next_join(place, pending.to).unwrap();
            assert!(said.clip.is_some());
            let out = play(&mut director, change - now);
            if change != now && !out.is_empty() {
                let (id, _) = said.clip.unwrap();
                assert_eq!(clips(&out), [id.0], "{seed}: the join that was said");
                assert_ne!(director.next_join(place, pending.to), Some(said));
            }
            let left = out.iter().any(|action| matches!(action, DirectorAction::StopSegment { at_frame, .. } if *at_frame == change));
            assert!(left, "{seed}: {change} {out:?}");
            // On to the next scene.
            while matches!(director.snapshot().active, SegmentRef::Bridge(_)) {
                let next = director.next_change().unwrap() - director.cursor_frame();
                play(&mut director, next);
            }
        }
    }
}

/// A way the arrangement does not take by itself has its alternates too.
#[test]
fn a_scene_that_is_asked_for_comes_through_any_of_the_joins() {
    let mut heard = BTreeMap::new();
    for seed in 0..90 {
        let mut director = JoinDirector::with_seed(graph(), seed);
        play(&mut director, 1);
        director.request(B_AGAIN, 1).unwrap();
        *heard
            .entry(clips(&play(&mut director, 1_500))[0])
            .or_insert(0) += 1;
    }
    assert_eq!(heard.len(), 3);
    assert!(heard.values().all(|n| *n > 15), "{heard:?}");
}

/// Asked for while a clip plays: the frame that is answered then is the one it is left at.
#[test]
fn a_request_in_a_clip_is_answered_with_the_join_it_will_get() {
    for seed in 0..50 {
        let mut director = JoinDirector::with_seed(graph(), seed);
        // In the clip that leads back to `A`.
        play(&mut director, 1);
        loop {
            let next = director.next_change().unwrap() - director.cursor_frame();
            let out = play(&mut director, next);
            if clips(&out).iter().any(|id| id / 10 == 2) && director.snapshot().current_theme == A {
                break;
            }
        }
        let now = director.cursor_frame();
        let Ok(RequestAccepted::Queued { exit_frame, .. }) = director.request(B_AGAIN, now) else {
            panic!("no way there")
        };
        let next = director.next_change().unwrap() - now;
        play(&mut director, next);
        assert_eq!(director.pending().unwrap().exit_frame, Some(exit_frame));
        assert_eq!(director.next_change(), Some(exit_frame));
    }
}

#[test]
fn a_saved_state_goes_on_with_the_same_joins() {
    for at in [0, 500, 899, 905, 1_200, 2_345, 7_777] {
        let mut director = JoinDirector::with_seed(graph(), 3);
        if at > 0 {
            play(&mut director, at);
        }
        let bytes = director.snapshot_state().to_bytes();
        assert_eq!(bytes[4], 2);
        let state = JoinDirectorState::from_bytes(&bytes).unwrap();
        assert_eq!(state, director.snapshot_state());
        // Whatever seed the other one has.
        let mut other = JoinDirector::with_seed(graph(), 99);
        play(&mut other, 3_000);
        other.restore_state(&state, &mut Vec::new()).unwrap();
        assert_eq!(
            play(&mut other, 30_000),
            play(&mut director, 30_000),
            "{at}"
        );
        // The seed is the saved one too.
        for director in [&mut director, &mut other] {
            director.seek(12_345, &mut Vec::new());
        }
        assert_eq!(play(&mut other, 9_000), play(&mut director, 9_000), "{at}");

        for length in 0..bytes.len() {
            assert!(JoinDirectorState::from_bytes(&bytes[..length]).is_err());
        }
        for place in 0..bytes.len() {
            for bit in 0..8 {
                let mut bytes = bytes.clone();
                bytes[place] ^= 1 << bit;
                let Ok(state) = JoinDirectorState::from_bytes(&bytes) else {
                    continue;
                };
                let _ = other.restore_state(&state, &mut Vec::new());
            }
        }
    }
}

/// The bytes are those of the version before there were alternates.
#[test]
fn a_song_without_alternates_is_saved_as_before() {
    let mut director = JoinDirector::new(plain());
    play(&mut director, 950);
    let bytes = director.snapshot_state().to_bytes();
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        "57464a5301b603000000000000ffffffff000000000000000102000000b6030000000000003200000000000000000000000103000000840300000000000001140000003200000000000000320000000000000001000807000000000000"
    );
    assert_eq!(
        play(&mut JoinDirector::with_seed(plain(), 1), 9_000),
        play(&mut JoinDirector::new(plain()), 9_000)
    );
}

#[test]
fn a_state_from_before_there_were_alternates_is_still_read() {
    let mut old = JoinDirector::new(plain());
    play(&mut old, 500);
    let state = JoinDirectorState::from_bytes(&old.snapshot_state().to_bytes()).unwrap();
    for seed in 0..40 {
        let mut director = JoinDirector::with_seed(graph(), seed);
        director.restore_state(&state, &mut Vec::new()).unwrap();
        let heard = clips(&play(&mut director, 20_000));
        // What was pending then plays, and counts as heard.
        assert_eq!(heard[0], 10);
        let way: Vec<u32> = heard.into_iter().filter(|id| id / 10 == 1).collect();
        assert!(
            way.windows(2).all(|two| two[0] != two[1]),
            "{seed}: {way:?}"
        );
    }
}

#[test]
fn a_state_of_a_song_with_other_alternates_is_refused() {
    let state = JoinDirector::new(graph()).snapshot_state();
    // A join that the last way does not have.
    let mut bytes = state.to_bytes();
    let last = bytes.len() - 4;
    bytes[last] = 3;
    let beyond = JoinDirectorState::from_bytes(&bytes).unwrap();
    let refused = JoinDirector::new(graph()).restore_state(&beyond, &mut Vec::new());
    assert!(matches!(refused, Err(WayfinderError::InvalidState(_))));

    let mut fewer = alternates();
    fewer.retain(|list| list.way == 7);
    let mut renamed = alternates();
    renamed.iter_mut().for_each(|list| list.way += 1);
    for other in [Vec::new(), fewer, renamed] {
        let mut director = JoinDirector::new(plain().with_alternates(other).unwrap());
        play(&mut director, 100);
        let before = director.snapshot_state();
        let refused = director.restore_state(&state, &mut Vec::new());
        assert!(matches!(refused, Err(WayfinderError::InvalidState(_))));
        assert_eq!(director.snapshot_state(), before, "nothing has changed");
    }
}

#[test]
fn seeking_finds_what_playing_from_the_start_would() {
    let mut played = JoinDirector::with_seed(graph(), 4);
    let mut sought = JoinDirector::with_seed(graph(), 4);
    for target in [20_000, 905, 31_000, 0, 7_000] {
        sought.seek(target, &mut Vec::new());
        played = JoinDirector::with_seed(played.graph().clone(), 4);
        played.advance_to(target, &mut Vec::new());
        assert_eq!(sought.snapshot_state(), played.snapshot_state(), "{target}");
    }
}

#[test]
fn playing_asking_and_seeking_reserve_no_memory() {
    let mut director = JoinDirector::with_seed(graph(), 1);
    let mut out = Vec::with_capacity(8);
    let before = ALLOCATED.with(Cell::get);
    for _ in 0..200 {
        let next = director.next_change().unwrap();
        out.clear();
        director.advance_to(next, &mut out);
        let _ = director.request(B_AGAIN, next);
        let _ = director.stay(next);
    }
    out.clear();
    director.seek(40_000, &mut out);
    assert_eq!(ALLOCATED.with(Cell::get), before);
}

#[test]
fn lists_that_could_not_play_right_are_refused() {
    let refused = |change: &dyn Fn(&mut Vec<Alternates>)| {
        let mut lists = alternates();
        change(&mut lists);
        let refused = plain().with_alternates(lists).unwrap_err();
        let WayfinderError::InvalidJoin { reason, .. } = refused else {
            panic!("{refused}")
        };
        reason
    };
    assert!(refused(&|l| l[0].to = A_AGAIN).contains("without a join"));
    assert!(refused(&|l| l[0].joins.clear()).contains("without a join"));
    assert!(refused(&|l| l[0].joins[1].leave_frame = 1_001).contains("outside"));
    assert!(refused(&|l| l[0].joins[1].enter_frame = 1_001).contains("outside"));
    assert!(refused(&|l| l[0].joins[1].clip = Some((BridgeId(1), 0))).contains("no frames"));
    assert!(refused(&|l| l[1].joins.truncate(1)).contains("another number"));
    assert!(refused(&|l| l[1] = l[0].clone()).contains("two lists"));

    // Without a clip in and out, and without a frame between: only one of the alternates does it.
    let mut lists = alternates();
    lists[0].joins[1] = FrameJoin::cut(900, 300);
    lists[3].joins[0] = FrameJoin::cut(300, 0);
    let silent = plain().with_alternates(lists).unwrap_err();
    assert!(
        matches!(silent, WayfinderError::InvalidPlace { id: B, .. }),
        "{silent}"
    );
}
