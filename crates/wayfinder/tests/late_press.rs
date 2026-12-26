//! A press between the seam's leave point and a later exit of the same pass: what is heard goes on where it was.

use wayfinder::{
    BridgeId, DirectorAction, FrameJoin, JoinDirector, PlaceGraph, PlaceSpec, RequestRefusal,
    SegmentRef, StayRefusal, Step, ThemeId,
};

const A: ThemeId = ThemeId(1);
const B: ThemeId = ThemeId(2);
const C: ThemeId = ThemeId(3);

/// Every scene is 1,000 frames long. `A` meets itself at 800 through a clip, goes on to `B` at `own`, and can be left
/// for `C` at `other`. Its authored Stay plays 100 to `stay` again.
fn director(own: u64, other: u64, stay: Option<u64>) -> JoinDirector {
    let place = |id, seam, stay, next| PlaceSpec {
        id,
        frames: 1_000,
        seam,
        stay,
        end: None,
        next,
    };
    let clip = |leave_frame, id| FrameJoin {
        leave_frame,
        clip: Some((BridgeId(id), 50)),
        enter_frame: 50,
    };
    let whole = FrameJoin::cut(1_000, 0);
    let places = vec![
        place(
            A,
            clip(800, 11),
            stay.map(|end| FrameJoin::cut(end, 100)),
            Step::To(B),
        ),
        place(B, whole, None, Step::Loop),
        place(C, whole, None, Step::Loop),
    ];
    let joins = vec![(A, B, clip(own, 12)), (A, C, clip(other, 13))];
    JoinDirector::new(PlaceGraph::new(A, None, 0, places, joins).unwrap())
}

/// A player: it copies frames of what sounds, and takes every change at the frame it renders next.
struct Player {
    director: JoinDirector,
    frame: u64,
    sounds: Option<(SegmentRef, u64)>,
}

impl Player {
    fn new(director: JoinDirector) -> Self {
        Self {
            director,
            frame: 0,
            sounds: None,
        }
    }

    fn play_to(&mut self, end: u64) {
        while self.frame < end {
            let mut actions = Vec::new();
            self.director.advance_to(self.frame, &mut actions);
            for action in actions {
                let (at, sounds) = match action {
                    DirectorAction::StartSegment {
                        segment,
                        at_frame,
                        source_offset_frames,
                        ..
                    } => (at_frame, Some((segment, source_offset_frames))),
                    DirectorAction::StopSegment { at_frame, .. } => (at_frame, None),
                    other => panic!("a join director gives no {other:?}"),
                };
                assert_eq!(at, self.frame, "{action:?} comes after its own frame");
                self.sounds = sounds;
            }
            if let Some((_, frame)) = &mut self.sounds {
                *frame += 1;
            }
            self.frame += 1;
        }
    }

    /// The frame of `segment` that sounds next.
    fn hears(&self, segment: SegmentRef) -> u64 {
        let (sounds, frame) = self.sounds.expect("something sounds");
        assert_eq!(sounds, segment);
        frame
    }
}

const SCENE: SegmentRef = SegmentRef::Theme(A);

#[test]
fn a_stay_after_the_seam_has_passed_is_too_late_and_changes_nothing() {
    let mut player = Player::new(director(900, 500, None));
    player.play_to(850);
    assert_eq!(player.director.stay(850), Err(StayRefusal::TooLate));
    player.play_to(900);
    assert_eq!(player.hears(SCENE), 900);
    player.play_to(960);
    assert_eq!(player.hears(SegmentRef::Theme(B)), 60);
}

#[test]
fn a_scene_that_could_only_follow_a_passed_seam_is_too_late() {
    let mut player = Player::new(director(900, 500, None));
    player.play_to(850);
    assert_eq!(
        player.director.request(C, 850),
        Err(RequestRefusal::TooLate)
    );
    player.play_to(960);
    assert_eq!(player.hears(SegmentRef::Theme(B)), 60);
}

/// The listener asked for `C`, which leaves later than everything else. Taking it back would leave this pass no end.
#[test]
fn a_request_cannot_be_taken_back_when_nothing_else_is_still_ahead() {
    for take_back in [
        |d: &mut JoinDirector| d.cancel_pending(850).unwrap_err(),
        |d: &mut JoinDirector| match d.request(A, 850) {
            Err(RequestRefusal::TooLate) => StayRefusal::TooLate,
            other => panic!("{other:?}"),
        },
        |d: &mut JoinDirector| d.stay(850).unwrap_err(),
    ] {
        let mut player = Player::new(director(700, 900, None));
        player.play_to(600);
        player.director.request(C, 600).unwrap();
        player.play_to(850);
        assert_eq!(take_back(&mut player.director), StayRefusal::TooLate);
        player.play_to(960);
        assert_eq!(player.hears(SegmentRef::Theme(C)), 60);
    }
}

#[test]
fn a_held_stay_cannot_be_withdrawn_when_nothing_else_is_still_ahead() {
    let mut player = Player::new(director(700, 500, Some(950)));
    player.play_to(600);
    player.director.stay(600).unwrap();
    player.play_to(850);
    assert_eq!(
        player.director.withdraw_stay(850),
        Err(StayRefusal::Committed)
    );
    player.play_to(960);
    assert_eq!(player.hears(SCENE), 110);
}

/// Until the seam's own frame, all of it works as before.
#[test]
fn a_press_up_to_the_seam_is_in_time() {
    for now in [750, 800] {
        let mut player = Player::new(director(900, 500, None));
        player.play_to(now);
        assert_eq!(player.director.stay(now).unwrap().held_boundary, Some(800));
        player.play_to(860);
        assert_eq!(player.hears(SCENE), 60);
    }
}
