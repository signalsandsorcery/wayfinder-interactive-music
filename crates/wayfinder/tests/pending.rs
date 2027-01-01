//! What a host can show of a change that is on its way: where it leads, when it comes, and whose it is.

use wayfinder::{
    BridgeId, FrameJoin, JoinDirector, PlaceGraph, PlaceSpec, SegmentRef, Step, ThemeId,
};

const A: ThemeId = ThemeId(1);
const B: ThemeId = ThemeId(2);
const C: ThemeId = ThemeId(3);

/// Every scene is 1,000 frames long and every clip 50, which enters at 50. `A` goes on to `B` at 900, meets itself at 800
/// and can be left for `C` at 500. `B` loops and can be left for `C` at 700.
fn director() -> JoinDirector {
    let clip = |leave_frame, id| FrameJoin {
        leave_frame,
        clip: Some((BridgeId(id), 50)),
        enter_frame: 50,
    };
    let place = |id, seam, next| PlaceSpec {
        id,
        frames: 1_000,
        seam,
        stay: None,
        end: None,
        next,
    };
    let whole = FrameJoin::cut(1_000, 0);
    let places = vec![
        place(A, clip(800, 11), Step::To(B)),
        place(B, whole, Step::Loop),
        place(C, whole, Step::Loop),
    ];
    let joins = vec![
        (A, B, clip(900, 12)),
        (A, C, clip(500, 13)),
        (B, C, clip(700, 14)),
    ];
    JoinDirector::new(PlaceGraph::new(A, None, 0, places, joins).unwrap())
}

fn play_to(director: &mut JoinDirector, frame: u64) {
    director.advance_to(frame, &mut Vec::new());
}

/// Where the pending change leads, when it comes, and whether the listener asked for it.
fn pending(director: &JoinDirector) -> Option<(ThemeId, Option<u64>, bool)> {
    director
        .pending()
        .map(|change| (change.to, change.exit_frame, change.asked))
}

#[test]
fn the_arrangements_move_and_the_listeners_are_told_apart() {
    let mut director = director();
    assert_eq!(pending(&director), None, "before the song starts");
    play_to(&mut director, 100);
    assert_eq!(pending(&director), Some((B, Some(900), false)));

    director.request(C, 100).unwrap();
    assert_eq!(pending(&director), Some((C, Some(500), true)));
    // Taken back, the arrangement's own move returns.
    director.request(A, 200).unwrap();
    assert_eq!(pending(&director), Some((B, Some(900), false)));
    // Asked for, it is what comes anyway.
    director.request(B, 300).unwrap();
    assert_eq!(pending(&director), Some((B, Some(900), false)));

    play_to(&mut director, 899);
    assert_eq!(director.snapshot().active, SegmentRef::Theme(A));
    play_to(&mut director, 900);
    assert_eq!(director.snapshot().active, SegmentRef::Bridge(BridgeId(12)));
    assert_eq!(pending(&director), None, "it has come");
}

#[test]
fn a_request_that_waits_for_the_seam_stays_visible_while_the_seams_clip_plays() {
    let mut director = director();
    play_to(&mut director, 600);
    // The way to `C` has passed at 500: `A` meets itself at 800 first.
    director.request(C, 600).unwrap();
    let waits = Some((C, Some(1_300), true));
    for frame in [600, 799, 800, 849, 850, 1_299] {
        play_to(&mut director, frame);
        assert_eq!(pending(&director), waits, "at {frame}");
    }
    play_to(&mut director, 1_300);
    assert_eq!(director.snapshot().active, SegmentRef::Bridge(BridgeId(13)));
    assert_eq!(pending(&director), None);
}

#[test]
fn a_request_in_a_clip_gets_its_frame_when_the_next_scene_begins() {
    let mut director = director();
    play_to(&mut director, 910);
    director.request(C, 910).unwrap();
    assert_eq!(pending(&director), Some((C, None, true)));
    // `B` begins at 950 with its frame 50.
    play_to(&mut director, 950);
    assert_eq!(pending(&director), Some((C, Some(1_600), true)));
    play_to(&mut director, 1_600);
    assert_eq!(director.snapshot().active, SegmentRef::Bridge(BridgeId(14)));
}

#[test]
fn asking_in_a_clip_for_the_scene_it_leads_to_leaves_nothing_pending() {
    let mut director = director();
    play_to(&mut director, 910);
    director.request(B, 910).unwrap();
    assert_eq!(pending(&director), None);
}

#[test]
fn the_end_that_was_asked_for_is_pending_too() {
    let mut director = director();
    play_to(&mut director, 950);
    assert_eq!(pending(&director), None, "`B` loops");
    director.finish(950).unwrap();
    assert_eq!(pending(&director), Some((ThemeId::END, Some(1_900), true)));
    play_to(&mut director, 1_900);
    assert_eq!(pending(&director), None);
}
