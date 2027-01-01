//! A seam that is known only after the song has begun.

use wayfinder::{
    BridgeId, DirectorAction, FrameJoin, JoinDirector, PlaceGraph, PlaceSpec, SegmentRef, Step,
    ThemeId, WayfinderError,
};

const A: ThemeId = ThemeId(1);
const B: ThemeId = ThemeId(2);
const FRAMES: u64 = 1000;
/// The fade over the last and the first 100 frames: it leaves before any other seam below.
const FADE: FrameJoin = FrameJoin {
    leave_frame: 900,
    clip: Some((BridgeId(7), 100)),
    enter_frame: 100,
};
const CUT: FrameJoin = FrameJoin::cut(FRAMES, 0);

/// A loops, or goes on to B. B goes back to A.
fn director(seam: FrameJoin, stay: bool, next: Step) -> JoinDirector {
    let place = |id, seam, stay, next| PlaceSpec {
        id,
        frames: FRAMES,
        seam,
        stay,
        end: None,
        next,
    };
    let stay = stay.then_some(FrameJoin::cut(600, 300));
    let places = vec![place(A, seam, stay, next), place(B, CUT, None, Step::To(A))];
    let joins = vec![
        (A, B, FrameJoin::cut(400, 0)),
        (B, A, FrameJoin::cut(FRAMES, 50)),
    ];
    let mut director = JoinDirector::new(PlaceGraph::new(A, None, 10, places, joins).unwrap());
    director.set_stay_limit(1);
    director
}

fn to(director: &mut JoinDirector, frame: u64) -> Vec<DirectorAction> {
    let mut actions = Vec::new();
    director.advance_to(frame, &mut actions);
    actions
}

/// A small generator, so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

fn press(director: &mut JoinDirector, which: u64, now: u64) -> String {
    match which {
        0 => format!("{:?}", director.request(B, now)),
        1 => format!("{:?}", director.request(A, now)),
        2 => format!("{:?}", director.finish(now)),
        3 => format!("{:?}", director.stay(now)),
        4 => format!("{:?}", director.withdraw_stay(now)),
        _ => format!("{:?}", director.cancel_pending(now)),
    }
}

#[test]
fn from_then_on_it_plays_as_if_it_had_always_been_so() {
    let mut set_with = [0; 3];
    for seed in 0..40_000 {
        let mut dice = Dice(seed);
        let stay = dice.roll(2) == 0;
        let next = if dice.roll(2) == 0 {
            Step::Loop
        } else {
            Step::To(B)
        };
        let seam = [CUT, FADE, FrameJoin::cut(950, 20)][dice.roll(3) as usize];
        let (mut late, mut always) = (director(FADE, stay, next), director(seam, stay, next));
        let mut now = 0;
        // Before the first seam that could be taken, a listener presses this and that.
        for _ in 0..dice.roll(4) {
            now += dice.roll(290);
            assert_eq!(to(&mut late, now), to(&mut always, now), "{seed}");
            let which = dice.roll(6);
            press(&mut late, which, now + 1);
            press(&mut always, which, now + 1);
        }
        let snapshot = late.snapshot();
        set_with[0] += usize::from(snapshot.held_boundary.is_some());
        set_with[1] += usize::from(snapshot.pending_theme.is_some());
        set_with[2] += usize::from(snapshot.pending_end);
        assert_eq!(late.set_seam(A, seam), Ok(()), "{seed}");
        for _ in 0..12 {
            assert_eq!(late.snapshot(), always.snapshot(), "{seed}");
            assert_eq!(late.snapshot_state(), always.snapshot_state(), "{seed}");
            assert_eq!(late.next_change(), always.next_change(), "{seed}");
            assert_eq!(late.next_seam(), always.next_seam(), "{seed}");
            now += dice.roll(700);
            assert_eq!(to(&mut late, now), to(&mut always, now), "{seed}");
            let which = dice.roll(6);
            assert_eq!(
                press(&mut late, which, now + 1),
                press(&mut always, which, now + 1),
                "{seed}"
            );
        }
    }
    assert!(set_with.iter().all(|&n| n > 1000), "{set_with:?}");
}

#[test]
fn a_song_of_one_scene_takes_it_at_the_last_frame_before_the_first_seam() {
    let mut song = director(FADE, false, Step::Loop);
    to(&mut song, 899);
    assert_eq!(song.next_change(), Some(900));
    song.set_seam(A, CUT).unwrap();
    assert_eq!(song.next_change(), Some(1000));
    assert_eq!(to(&mut song, 900), []);
    let again = DirectorAction::StartSegment {
        segment: SegmentRef::Theme(A),
        at_frame: 1000,
        source_offset_frames: 0,
        fade_in_frames: 0,
    };
    assert_eq!(to(&mut song, 1000)[1], again);
    assert_eq!(song.graph().place(A).unwrap().seam, CUT);
}

#[test]
fn what_it_cannot_play_is_refused_and_changes_nothing() {
    let refused = |song: &mut JoinDirector, place, seam, why: &str| {
        let before = (song.snapshot_state(), *song.graph().place(A).unwrap());
        let error = song.set_seam(place, seam).unwrap_err();
        let known = match &error {
            WayfinderError::InvalidPlace { reason, .. } => reason.contains(why),
            error => *error == WayfinderError::UnknownTheme(ThemeId(9)) && why.is_empty(),
        };
        assert!(known, "{error:?}");
        assert_eq!(
            before,
            (song.snapshot_state(), *song.graph().place(A).unwrap())
        );
    };
    let mut song = director(FADE, false, Step::Loop);
    to(&mut song, 500);
    refused(&mut song, ThemeId(9), CUT, "");
    refused(&mut song, A, FrameJoin::cut(FRAMES + 1, 0), "no frame");
    refused(&mut song, A, FrameJoin::cut(10, 10), "no frame");
    refused(&mut song, A, FrameJoin::cut(10, 11), "no frame");
    let empty = FrameJoin {
        clip: Some((BridgeId(7), 0)),
        ..FADE
    };
    refused(&mut song, A, empty, "no frame");
    refused(&mut song, A, FrameJoin::cut(499, 0), "gone past");
    // The way to B leaves at 400: this pass has gone past it, and behind such a seam it would never come.
    song.request(B, 501).unwrap();
    refused(&mut song, A, FrameJoin::cut(FRAMES, 401), "what waits");
    song.set_seam(A, FrameJoin::cut(FRAMES, 400)).unwrap();

    let mut song = director(FADE, false, Step::Loop);
    to(&mut song, 900);
    refused(&mut song, A, CUT, "plays now");
    song.set_seam(B, FrameJoin::cut(FRAMES, 5)).unwrap();
    // At the first frame of the next pass it can change again.
    to(&mut song, 1000);
    song.set_seam(A, CUT).unwrap();
    assert_eq!(song.next_change(), Some(1900));
}

#[test]
fn a_pass_that_does_not_end_at_its_seam_takes_any() {
    // The way out at 1000 is pending, so the seam at 300 is for later passes.
    let mut song = director(FADE, false, Step::Loop);
    to(&mut song, 500);
    song.finish(501).unwrap();
    song.set_seam(A, FrameJoin::cut(300, 0)).unwrap();
    assert_eq!(song.next_change(), Some(1000));
    // The Stay goes back before the seam comes.
    let mut song = director(FADE, true, Step::Loop);
    to(&mut song, 500);
    song.stay(501).unwrap();
    song.set_seam(A, FrameJoin::cut(450, 0)).unwrap();
    assert_eq!(song.next_change(), Some(600));
}

#[test]
fn it_says_when_the_seam_comes_and_when_the_pass_ends_otherwise() {
    let mut song = director(FADE, true, Step::Loop);
    assert_eq!(song.next_seam(), None);
    to(&mut song, 0);
    assert_eq!(song.next_seam(), Some(900));
    song.stay(1).unwrap(); // back to 300 at 600
    assert_eq!(song.next_seam(), None);
    to(&mut song, 600);
    assert_eq!(song.next_seam(), Some(1200));
    song.request(B, 701).unwrap(); // B's way out is behind: first the seam
    assert_eq!(song.next_seam(), Some(1200));
    to(&mut song, 1200);
    assert_eq!(song.next_seam(), None); // the fade plays
    to(&mut song, 1300);
    assert_eq!(song.next_seam(), None); // and then B
    assert_eq!(song.next_change(), Some(1600));
}

#[test]
fn a_jump_keeps_what_was_in_the_list_and_tells_one_thing() {
    let mut song = director(FADE, false, Step::Loop);
    let mut actions = to(&mut song, 0);
    let before = actions.clone();
    song.seek(10_950, &mut actions);
    assert_eq!(actions[..before.len()], before);
    assert_eq!(actions.len(), before.len() + 1);
    assert!(actions.capacity() <= 8, "{}", actions.capacity());
}

#[test]
fn the_seam_may_lie_at_the_very_frame_that_is_rendered_next() {
    let mut song = director(FADE, false, Step::Loop);
    to(&mut song, 500);
    song.set_seam(A, FrameJoin::cut(500, 0)).unwrap();
    assert_eq!(song.next_change(), Some(500));
    assert_eq!(to(&mut song, 500).len(), 2);
}

#[test]
fn a_clip_that_leads_in_from_another_scene_is_not_the_seam() {
    let place = |id, next| PlaceSpec {
        id,
        frames: FRAMES,
        seam: FADE,
        stay: None,
        end: None,
        next,
    };
    let over = FrameJoin {
        leave_frame: 400,
        clip: Some((BridgeId(1), 50)),
        enter_frame: 0,
    };
    let places = vec![place(B, Step::To(A)), place(A, Step::Loop)];
    let graph = PlaceGraph::new(B, None, 0, places, vec![(B, A, over)]).unwrap();
    let mut song = JoinDirector::new(graph);
    to(&mut song, 420);
    song.set_seam(A, CUT).unwrap();
    to(&mut song, 450);
    assert_eq!(song.next_change(), Some(450 + FRAMES));
}
