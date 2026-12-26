//! The frame-exact join: a director for songs whose scenes are joined at frames, not at ticks.
//!
//! A [`FrameJoin`] leaves its source at a frame, plays a clip whole (or none), and enters its destination at a
//! frame. Every frame of the output comes from one segment; nothing is mixed. One theme is one *place* in the
//! arrangement, so a scene that comes twice is two places with their own next steps. The arrangement's own move is
//! made pending when a pass starts, so it is never late, and a join has no pickup: its clip starts at the exit.
//! Stay, the answered request, cancel and withdraw follow [`crate::Director`]'s rules and codes.

use std::collections::BTreeMap;

use orrery_time::Frame;

use crate::{
    BridgeId, DirectorAction, DirectorSnapshot, RequestAccepted, RequestRefusal, SegmentRef,
    StayAccepted, StayRefusal, ThemeId, WayfinderError,
};

/// How one place is left for another (or for itself, or for the end of the song).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameJoin {
    /// The source's own frame at which it is left.
    pub leave_frame: Frame,
    /// The clip that plays whole between the two, and its length in frames. `None` is a literal cut.
    pub clip: Option<(BridgeId, Frame)>,
    /// The destination's own frame at which its audio starts.
    pub enter_frame: Frame,
}

impl FrameJoin {
    /// A literal cut: leave at `leave_frame`, enter at `enter_frame`, no clip.
    pub const fn cut(leave_frame: Frame, enter_frame: Frame) -> Self {
        Self {
            leave_frame,
            clip: None,
            enter_frame,
        }
    }

    fn clip_frames(&self) -> Frame {
        self.clip.map_or(0, |(_, frames)| frames)
    }
}

/// The arrangement's own move after a pass of a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The place meets itself at its seam, for ever (a song of one scene).
    Loop,
    /// The place is left for another place, through the join between them.
    To(ThemeId),
    /// The place is left through its exit join, then the final silence, and the song ends.
    End,
}

/// One place in the arrangement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceSpec {
    /// The place's id. [`ThemeId::END`] is not a place.
    pub id: ThemeId,
    /// The scene's length in frames.
    pub frames: Frame,
    /// How the place meets itself: its loop.
    pub seam: FrameJoin,
    /// The authored Stay: at its `leave_frame` the place goes back to its `enter_frame`, once.
    pub stay: Option<FrameJoin>,
    /// The way out to silence. `None` is a cut at the scene's last frame.
    pub end: Option<FrameJoin>,
    /// The arrangement's own move.
    pub next: Step,
}

/// The places of a song and the joins between them, checked once, when the song opens.
#[derive(Clone, Debug)]
pub struct PlaceGraph {
    initial: ThemeId,
    entrance: Option<FrameJoin>,
    final_silence_frames: Frame,
    places: BTreeMap<ThemeId, PlaceSpec>,
    joins: BTreeMap<(ThemeId, ThemeId), FrameJoin>,
}

impl PlaceGraph {
    /// Builds and checks a graph of places.
    ///
    /// `entrance` is the join from silence into `initial` (`None`: the place starts at its frame 0). `joins` are
    /// the joins between ordered pairs of places a listener or the arrangement may take.
    ///
    /// Refused: no places, a duplicate place or join, a place or join naming a place that is not there, a join
    /// outside its scenes, a clip of no frames, a seam or authored Stay that plays no frame, a place whose own move
    /// has no join, and a place the arrangement would pass through without one frame of sound. A theme that can be
    /// entered after the frame it is left at is not refused: the director plays its seam once, then leaves.
    pub fn new(
        initial: ThemeId,
        entrance: Option<FrameJoin>,
        final_silence_frames: Frame,
        places: Vec<PlaceSpec>,
        joins: Vec<(ThemeId, ThemeId, FrameJoin)>,
    ) -> Result<Self, WayfinderError> {
        if places.is_empty() {
            return Err(WayfinderError::EmptyGraph);
        }
        let mut place_map = BTreeMap::new();
        for p in places {
            if p.id == ThemeId::END {
                return Err(WayfinderError::InvalidPlace {
                    id: p.id,
                    reason: "the end of the song is not a place",
                });
            }
            if place_map.insert(p.id, p).is_some() {
                return Err(WayfinderError::DuplicateTheme(p.id));
            }
        }
        if !place_map.contains_key(&initial) {
            return Err(WayfinderError::UnknownTheme(initial));
        }
        let mut join_map = BTreeMap::new();
        for (from, to, join) in joins {
            for id in [from, to] {
                if !place_map.contains_key(&id) {
                    return Err(WayfinderError::UnknownTheme(id));
                }
            }
            if join.leave_frame > place_map[&from].frames
                || join.enter_frame > place_map[&to].frames
            {
                return Err(WayfinderError::InvalidJoin {
                    from,
                    to,
                    reason: "the join is outside its scenes",
                });
            }
            if join_map.insert((from, to), join).is_some() {
                return Err(WayfinderError::InvalidJoin {
                    from,
                    to,
                    reason: "two joins for one pair",
                });
            }
        }
        let graph = Self {
            initial,
            entrance,
            final_silence_frames,
            places: place_map,
            joins: join_map,
        };
        graph.check()?;
        Ok(graph)
    }

    fn check(&self) -> Result<(), WayfinderError> {
        let bad_join = |from, to, reason| Err(WayfinderError::InvalidJoin { from, to, reason });
        if let Some(entrance) = self.entrance
            && entrance.enter_frame > self.places[&self.initial].frames
        {
            return bad_join(
                ThemeId::END,
                self.initial,
                "the entrance is outside its scene",
            );
        }
        let mut every = Vec::new();
        every.extend(self.entrance.map(|j| (ThemeId::END, self.initial, j)));
        every.extend(self.joins.iter().map(|(&(from, to), &j)| (from, to, j)));
        for p in self.places.values() {
            let bad = |reason| Err(WayfinderError::InvalidPlace { id: p.id, reason });
            let seam = p.seam;
            if seam.enter_frame > seam.leave_frame
                || seam.leave_frame > p.frames
                || seam.leave_frame - seam.enter_frame + seam.clip_frames() < 1
            {
                return bad("its seam plays no frame");
            }
            if let Some(stay) = p.stay
                && (stay.enter_frame >= stay.leave_frame || stay.leave_frame > p.frames)
            {
                return bad("its authored Stay plays no frame");
            }
            if let Some(end) = p.end
                && end.leave_frame > p.frames
            {
                return bad_join(p.id, ThemeId::END, "the exit is outside its scene");
            }
            if let Step::To(to) = p.next
                && !self.joins.contains_key(&(p.id, to))
            {
                return bad("no join for its own move");
            }
            every.extend(
                [Some(seam), p.stay, p.end]
                    .into_iter()
                    .flatten()
                    .map(|j| (p.id, p.id, j)),
            );
        }
        for (from, to, j) in every {
            if j.clip.is_some() && j.clip_frames() < 1 {
                return bad_join(from, to, "a clip of no frames");
            }
        }
        // A place the arrangement passes through without one frame of sound: no clip in, no frame, no clip out.
        for p in self.places.values() {
            let Step::To(to) = p.next else { continue };
            let into = self.joins[&(p.id, to)];
            let next = &self.places[&to];
            if into.clip.is_none()
                && let Some((_, out)) = own_join(self, next, into.enter_frame)
                && out.clip.is_none()
                && out.leave_frame == into.enter_frame
            {
                return Err(WayfinderError::InvalidPlace {
                    id: to,
                    reason: "the arrangement passes through it without a frame of sound",
                });
            }
        }
        Ok(())
    }

    /// The place the song starts in.
    pub fn initial_place(&self) -> ThemeId {
        self.initial
    }

    /// A place, by id.
    pub fn place(&self, id: ThemeId) -> Option<&PlaceSpec> {
        self.places.get(&id)
    }

    /// The join from one place to another, if the graph has one.
    pub fn join(&self, from: ThemeId, to: ThemeId) -> Option<FrameJoin> {
        self.joins.get(&(from, to)).copied()
    }
}

/// The arrangement's own move for a pass of `place` entered at its frame `entered`: the destination and the join,
/// or `None` for a pass that ends at its seam. A leave point behind the entry is reached after one seam; one the
/// seam can never reach becomes a cut at the scene's last frame.
fn own_join(graph: &PlaceGraph, place: &PlaceSpec, entered: Frame) -> Option<(ThemeId, FrameJoin)> {
    let (to, join) = match place.next {
        Step::Loop => return None,
        Step::End => (
            ThemeId::END,
            place.end.unwrap_or(FrameJoin::cut(place.frames, 0)),
        ),
        Step::To(to) => (to, graph.joins[&(place.id, to)]),
    };
    if join.leave_frame >= entered {
        Some((to, join))
    } else if join.leave_frame >= place.seam.enter_frame {
        None
    } else {
        Some((to, FrameJoin::cut(place.frames, join.enter_frame)))
    }
}

/// How a pass entered at `entered` meets the place's start: its seam, or a cut at its last frame when the pass
/// entered after the seam's leave point.
fn pass_end_join(place: &PlaceSpec, entered: Frame) -> FrameJoin {
    if place.seam.leave_frame >= entered {
        place.seam
    } else {
        FrameJoin::cut(place.frames, 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    to: ThemeId,
    join: FrameJoin,
    /// The arrangement's own move, not the listener's.
    own: bool,
    /// Taken after one more seam: its leave point has passed in this pass.
    wait: bool,
    exit_frame: Frame,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pass {
    place: ThemeId,
    /// The output frame at which this pass started.
    anchor: Frame,
    /// The place's own frame at which this pass started.
    entered: Frame,
    loop_count: u32,
    pending: Option<Pending>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    NotStarted,
    Place(Pass),
    Clip {
        from: Option<ThemeId>,
        clip: BridgeId,
        to: ThemeId,
        enter: Frame,
        dest_start: Frame,
        loop_count: u32,
        carry: Option<Pending>,
        /// A request made while the clip plays: made at the first frame of `to`.
        kept: Option<ThemeId>,
    },
    Ended {
        last: ThemeId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// The authored region: at its end the place goes back to its start.
    Region,
    /// The seam: the place plays to its seam and starts again.
    Seam,
}

/// Whether a Stay pressed after the authored region has ended in this pass is honoured at the seam (the whole
/// scene once more) rather than refused. Ruled provisionally (2026-12-22, for the artist's ear): honoured.
const LATE_STAY_TAKES_THE_SEAM: bool = true;

/// Whether a scene asked for while a clip plays is kept and asked for at the first frame of the scene the clip leads
/// to, rather than refused as in version 2.
const KEEP_REQUESTS_IN_A_CLIP: bool = true;

/// A director for a [`PlaceGraph`]: frames in, [`DirectorAction`]s out.
///
/// The host renders up to [`JoinDirector::next_change`] and then calls [`JoinDirector::advance_to`] with it: at
/// most four actions come back, so a list with room for eight never grows. A host may also advance block by
/// block; the actions are the same.
#[derive(Clone, Debug)]
pub struct JoinDirector {
    graph: PlaceGraph,
    state: State,
    stay_limit: u32,
    stays_used: u32,
    held: Option<Held>,
    held_boundary: Option<Frame>,
    end_frame: Option<Frame>,
}

impl JoinDirector {
    /// A director at the start of the song: nothing has played.
    pub fn new(graph: PlaceGraph) -> Self {
        Self {
            graph,
            state: State::NotStarted,
            stay_limit: u32::MAX,
            stays_used: 0,
            held: None,
            held_boundary: None,
            end_frame: None,
        }
    }

    /// Stays a visit to a place may use. A visit ends when the place is left for another.
    pub fn set_stay_limit(&mut self, passes: u32) {
        self.stay_limit = passes;
    }

    /// The graph this director plays.
    pub fn graph(&self) -> &PlaceGraph {
        &self.graph
    }

    fn spec(&self, id: ThemeId) -> &PlaceSpec {
        &self.graph.places[&id]
    }

    fn pass(&self) -> Option<Pass> {
        match self.state {
            State::Place(pass) => Some(pass),
            _ => None,
        }
    }

    fn set_pending(&mut self, pending: Option<Pending>) {
        if let State::Place(ref mut pass) = self.state {
            pass.pending = pending;
        }
    }

    fn seam_end(&self, pass: Pass) -> Frame {
        let join = pass_end_join(self.spec(pass.place), pass.entered);
        pass.anchor + join.leave_frame.saturating_sub(pass.entered)
    }

    /// Whether this pass still has an end of its own at or after `now`: the arrangement's move, or the seam. Without
    /// one, taking back what is pending would end the pass at a frame that has been heard already.
    fn goes_on(&self, pass: Pass, now: Frame) -> bool {
        own_join(&self.graph, self.spec(pass.place), pass.entered).is_some_and(|(_, join)| {
            pass.anchor + join.leave_frame.saturating_sub(pass.entered) >= now
        }) || self.seam_end(pass) >= now
    }

    /// The output frame at which this pass ends: a held authored region's end, else the exit of a change pending
    /// for this pass, else the seam. From this frame on, what happens there is committed.
    fn pass_end(&self, pass: Pass) -> Frame {
        if self.held == Some(Held::Region)
            && let Some(boundary) = self.held_boundary
        {
            return boundary;
        }
        match pass.pending {
            Some(p) if !p.wait => p.exit_frame,
            _ => self.seam_end(pass),
        }
    }

    /// Makes the arrangement's own move pending, if this pass can still take it at or after `now`.
    fn place_own(&mut self, now: Frame) {
        let Some(pass) = self.pass() else { return };
        let pending =
            own_join(&self.graph, self.spec(pass.place), pass.entered).and_then(|(to, join)| {
                let exit_frame = pass.anchor + join.leave_frame.saturating_sub(pass.entered);
                (exit_frame >= now).then_some(Pending {
                    to,
                    join,
                    own: true,
                    wait: false,
                    exit_frame,
                })
            });
        self.set_pending(pending);
    }

    /// Whether this pass has an authored Stay: it entered before the region's end, and the arrangement's own move
    /// does not leave before the region's start.
    fn stay_applies(&self, pass: Pass) -> bool {
        self.spec(pass.place).stay.is_some_and(|stay| {
            pass.entered < stay.leave_frame
                && !matches!(pass.pending, Some(p) if p.own && p.join.leave_frame < stay.enter_frame)
        })
    }

    fn hold(&mut self, which: Held) {
        let Some(pass) = self.pass() else { return };
        let boundary = match (which, self.spec(pass.place).stay) {
            (Held::Region, Some(stay)) => {
                pass.anchor + stay.leave_frame.saturating_sub(pass.entered)
            }
            _ => self.seam_end(pass),
        };
        self.held = Some(which);
        self.held_boundary = Some(boundary);
        self.stays_used += 1;
        // The arrangement's own move is decided again after the hold.
        self.set_pending(None);
    }

    /// A new request is the listener's latest word: a Stay that has not taken effect is given back.
    fn release_hold(&mut self) {
        if self.held_boundary.take().is_some() {
            self.held = None;
            self.stays_used = self.stays_used.saturating_sub(1);
        }
    }

    /// Returns a snapshot for UI display. Before the first [`JoinDirector::advance_to`] it names the first place;
    /// after the end it names the last, with `end_frame` set. A pending finish is `pending_end`, not a theme.
    pub fn snapshot(&self) -> DirectorSnapshot {
        let mut snapshot = DirectorSnapshot {
            active: SegmentRef::Theme(self.graph.initial),
            current_theme: self.graph.initial,
            pending_theme: None,
            loop_count: 0,
            held_boundary: self.held_boundary,
            stays_used: self.stays_used,
            pending_end: false,
            end_frame: self.end_frame,
        };
        match self.state {
            State::NotStarted => {}
            State::Place(pass) => {
                snapshot.active = SegmentRef::Theme(pass.place);
                snapshot.current_theme = pass.place;
                snapshot.pending_theme =
                    pass.pending.map(|p| p.to).filter(|&to| to != ThemeId::END);
                snapshot.loop_count = pass.loop_count;
                snapshot.pending_end = matches!(pass.pending, Some(p) if p.to == ThemeId::END);
            }
            State::Clip {
                from,
                clip,
                to,
                kept,
                ..
            } => {
                snapshot.active = SegmentRef::Bridge(clip);
                snapshot.pending_theme = kept.filter(|&k| k != ThemeId::END);
                snapshot.pending_end = kept == Some(ThemeId::END);
                snapshot.current_theme = if to == ThemeId::END {
                    from.unwrap_or(self.graph.initial)
                } else {
                    to
                };
                snapshot.held_boundary = None;
            }
            State::Ended { last } => {
                snapshot.active = SegmentRef::Theme(last);
                snapshot.current_theme = last;
            }
        }
        snapshot
    }

    /// The output frame of the next action, or `None` once the song has ended. A host that renders up to it and
    /// then advances to it gets at most four actions back.
    pub fn next_change(&self) -> Option<Frame> {
        match self.state {
            State::NotStarted => Some(0),
            State::Ended { .. } => None,
            State::Clip { dest_start, .. } => Some(dest_start),
            State::Place(pass) => Some(self.pass_end(pass)),
        }
    }

    /// Advances up to `horizon_frame` and appends the actions due by then to `out`. A join's actions: the place
    /// stops at the exit and the clip starts there; the clip stops after its frames and the destination starts,
    /// with `source_offset_frames` at its entry frame. A literal join is the stop and the start at one frame.
    /// No segment leaves a tail.
    pub fn advance_to(&mut self, horizon_frame: Frame, out: &mut Vec<DirectorAction>) {
        if self.state == State::NotStarted {
            let entrance = self.graph.entrance.unwrap_or(FrameJoin::cut(0, 0));
            self.take(None, self.graph.initial, entrance, 0, 0, None, out);
        }
        loop {
            match self.state {
                State::NotStarted | State::Ended { .. } => return,
                State::Clip {
                    from,
                    clip,
                    to,
                    enter,
                    dest_start,
                    loop_count,
                    carry,
                    kept,
                } => {
                    if dest_start > horizon_frame {
                        return;
                    }
                    out.push(DirectorAction::StopSegment {
                        segment: SegmentRef::Bridge(clip),
                        at_frame: dest_start,
                        tail_frames: 0,
                    });
                    self.arrive(from, to, dest_start, enter, loop_count, carry, out);
                    if let Some(kept) = kept {
                        // Made at the first frame of the new scene, as it was answered when it was kept.
                        let _ = self.request(kept, dest_start);
                    }
                }
                State::Place(pass) => {
                    let spec = *self.spec(pass.place);
                    if self.held == Some(Held::Region)
                        && let Some(at) = self.held_boundary
                        && at <= horizon_frame
                        && let Some(region) = spec.stay
                    {
                        // The authored Stay: at the region's end, back to its start. The visit goes on.
                        self.held = None;
                        self.held_boundary = None;
                        out.push(DirectorAction::StopSegment {
                            segment: SegmentRef::Theme(pass.place),
                            at_frame: at,
                            tail_frames: 0,
                        });
                        self.begin(
                            pass.place,
                            at,
                            region.enter_frame,
                            pass.loop_count,
                            None,
                            out,
                        );
                        continue;
                    }
                    let end = self.pass_end(pass);
                    if end > horizon_frame {
                        return;
                    }
                    if let Some(p) = pass.pending
                        && !p.wait
                    {
                        // The place is left: the next one is a new visit with its own Stays.
                        self.stays_used = 0;
                        self.held = None;
                        self.held_boundary = None;
                        self.take(Some(pass.place), p.to, p.join, end, 0, None, out);
                        continue;
                    }
                    if self.held_boundary == Some(end) {
                        self.held = None;
                        self.held_boundary = None;
                    }
                    let seam = pass_end_join(&spec, pass.entered);
                    self.take(
                        Some(pass.place),
                        pass.place,
                        seam,
                        end,
                        pass.loop_count + 1,
                        pass.pending,
                        out,
                    );
                }
            }
        }
    }

    /// A pass of `place` starts at output frame `at`, at the place's own frame `entered`.
    fn begin(
        &mut self,
        place: ThemeId,
        at: Frame,
        entered: Frame,
        loop_count: u32,
        carry: Option<Pending>,
        out: &mut Vec<DirectorAction>,
    ) {
        out.push(DirectorAction::StartSegment {
            segment: SegmentRef::Theme(place),
            at_frame: at,
            source_offset_frames: entered,
            fade_in_frames: 0,
        });
        self.enter_pass(place, at, entered, loop_count, carry);
    }

    /// The state of a pass of `place` that starts at output frame `at`, without its action.
    fn enter_pass(
        &mut self,
        place: ThemeId,
        at: Frame,
        entered: Frame,
        loop_count: u32,
        carry: Option<Pending>,
    ) {
        let mut pending = carry;
        if let Some(p) = pending.as_mut()
            && p.wait
        {
            p.wait = false;
            p.exit_frame = at + p.join.leave_frame.saturating_sub(entered);
        }
        self.state = State::Place(Pass {
            place,
            anchor: at,
            entered,
            loop_count,
            pending,
        });
        if pending.is_none() {
            self.place_own(at);
        }
    }

    /// Leaves `source` at output frame `at` through `join`: its clip whole, then `to`.
    #[allow(clippy::too_many_arguments)]
    fn take(
        &mut self,
        source: Option<ThemeId>,
        to: ThemeId,
        join: FrameJoin,
        at: Frame,
        loop_count: u32,
        carry: Option<Pending>,
        out: &mut Vec<DirectorAction>,
    ) {
        if let Some(source) = source {
            out.push(DirectorAction::StopSegment {
                segment: SegmentRef::Theme(source),
                at_frame: at,
                tail_frames: 0,
            });
        }
        match join.clip {
            None => self.arrive(source, to, at, join.enter_frame, loop_count, carry, out),
            Some((clip, frames)) => {
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Bridge(clip),
                    at_frame: at,
                    source_offset_frames: 0,
                    fade_in_frames: 0,
                });
                self.state = State::Clip {
                    from: source,
                    clip,
                    to,
                    enter: join.enter_frame,
                    dest_start: at + frames,
                    loop_count,
                    carry,
                    kept: None,
                };
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn arrive(
        &mut self,
        source: Option<ThemeId>,
        to: ThemeId,
        at: Frame,
        enter: Frame,
        loop_count: u32,
        carry: Option<Pending>,
        out: &mut Vec<DirectorAction>,
    ) {
        if to == ThemeId::END {
            self.end_frame = Some(at + self.graph.final_silence_frames);
            self.state = State::Ended {
                last: source.unwrap_or(self.graph.initial),
            };
            return;
        }
        self.begin(to, at, enter, loop_count, carry, out);
    }

    /// Requests the place `target` (or [`ThemeId::END`], as [`JoinDirector::finish`] does) as of `now_frame`, the
    /// first frame the caller can still change, and says what became of it.
    ///
    /// - Made while a clip plays, it is kept and made at the first frame of the scene the clip leads to, and
    ///   answered now as it will be then. Refused in the exit clip, before the song starts and after it ends
    ///   ([`RequestRefusal::InTransition`]), and from the frame the pass ends at ([`RequestRefusal::TooLate`]):
    ///   what happens there is committed.
    /// - A request for what is pending changes nothing. A request for the place that is playing takes the
    ///   listener's pending request back and the arrangement's own move returns.
    /// - A pair of places with no join is refused ([`RequestRefusal::NoJoin`]), as is a join whose leave point no
    ///   pass can reach. A join that has to wait for a seam this pass has gone past is refused
    ///   ([`RequestRefusal::TooLate`]).
    /// - The join is taken at its leave point in this pass if that is still ahead; otherwise the place meets itself
    ///   at its seam once and the join is taken in the next pass. The answer gives the exit either way.
    /// - A held Stay that has not taken effect is released and given back.
    pub fn request(
        &mut self,
        target: ThemeId,
        now_frame: Frame,
    ) -> Result<RequestAccepted, RequestRefusal> {
        if target != ThemeId::END && !self.graph.places.contains_key(&target) {
            return Err(RequestRefusal::UnknownTheme);
        }
        if KEEP_REQUESTS_IN_A_CLIP && matches!(self.state, State::Clip { .. }) {
            return self.keep(target, now_frame);
        }
        let Some(pass) = self.pass() else {
            return Err(RequestRefusal::InTransition);
        };
        if now_frame >= self.pass_end(pass) {
            return Err(RequestRefusal::TooLate);
        }
        let pending = pass.pending;
        if let Some(p) = pending
            && p.to == target
        {
            return Ok(RequestAccepted::Queued {
                to: target,
                exit_frame: p.exit_frame,
                replaced: None,
            });
        }
        if pass.place == target {
            return match pending {
                Some(p) if !p.own => {
                    if !self.goes_on(pass, now_frame) {
                        return Err(RequestRefusal::TooLate);
                    }
                    self.place_own(now_frame);
                    Ok(RequestAccepted::ChangeCancelled { cancelled: p.to })
                }
                _ => Ok(RequestAccepted::AlreadyPlaying),
            };
        }
        let spec = *self.spec(pass.place);
        let join = if target == ThemeId::END {
            spec.end.unwrap_or(FrameJoin::cut(spec.frames, 0))
        } else {
            match self.graph.joins.get(&(pass.place, target)) {
                Some(&join) => join,
                None => return Err(RequestRefusal::NoJoin),
            }
        };
        let this_pass = (join.leave_frame >= pass.entered)
            .then(|| pass.anchor + (join.leave_frame - pass.entered))
            .filter(|&exit| exit >= now_frame);
        let (wait, exit_frame) = match this_pass {
            Some(exit) => (false, exit),
            None => {
                let seam = pass_end_join(&spec, pass.entered);
                if join.leave_frame < seam.enter_frame {
                    return Err(RequestRefusal::NoJoin);
                }
                if self.seam_end(pass) < now_frame {
                    return Err(RequestRefusal::TooLate);
                }
                let exit =
                    self.seam_end(pass) + seam.clip_frames() + join.leave_frame - seam.enter_frame;
                (true, exit)
            }
        };
        self.release_hold();
        self.set_pending(Some(Pending {
            to: target,
            join,
            own: false,
            wait,
            exit_frame,
        }));
        Ok(RequestAccepted::Queued {
            to: target,
            exit_frame,
            replaced: pending.filter(|p| !p.own).map(|p| p.to),
        })
    }

    /// A request made while a clip plays is kept and made at the first frame of the scene the clip leads to. It is
    /// answered now with what that request will be answered then: the director is arrived, asked and put back.
    /// Nothing follows the exit clip, so a request in it is refused.
    fn keep(
        &mut self,
        target: ThemeId,
        now_frame: Frame,
    ) -> Result<RequestAccepted, RequestRefusal> {
        let State::Clip {
            to,
            enter,
            dest_start,
            loop_count,
            carry,
            kept,
            ..
        } = self.state
        else {
            return Err(RequestRefusal::InTransition);
        };
        if to == ThemeId::END || now_frame >= dest_start {
            return Err(RequestRefusal::InTransition);
        }
        let saved = (self.state, self.held, self.held_boundary, self.stays_used);
        self.enter_pass(to, dest_start, enter, loop_count, carry);
        let answer = self.request(target, dest_start);
        (self.state, self.held, self.held_boundary, self.stays_used) = saved;
        let answer = answer?;
        let mut keep = Some(target);
        let answer = match (kept, answer) {
            (Some(before), RequestAccepted::Queued { to, exit_frame, .. }) if before != target => {
                RequestAccepted::Queued {
                    to,
                    exit_frame,
                    replaced: Some(before),
                }
            }
            (Some(before), RequestAccepted::AlreadyPlaying) if before != target => {
                keep = None;
                RequestAccepted::ChangeCancelled { cancelled: before }
            }
            (Some(before), RequestAccepted::ChangeCancelled { .. }) if before != target => {
                RequestAccepted::ChangeCancelled { cancelled: before }
            }
            (_, answer) => answer,
        };
        if let State::Clip { ref mut kept, .. } = self.state {
            *kept = keep;
        }
        Ok(answer)
    }

    /// Finish: leave through the place's exit join, then the final silence. A request for [`ThemeId::END`], with
    /// the same rules: it can be taken back by a later request until it is committed.
    pub fn finish(&mut self, now_frame: Frame) -> Result<RequestAccepted, RequestRefusal> {
        self.request(ThemeId::END, now_frame)
    }

    /// Takes back the listener's pending request as of `now_frame`; the arrangement's own move returns. Returns the
    /// destination that was pending ([`ThemeId::END`] for a finish).
    pub fn cancel_pending(&mut self, now_frame: Frame) -> Result<ThemeId, StayRefusal> {
        if let State::Clip {
            ref mut kept,
            dest_start,
            ..
        } = self.state
            && KEEP_REQUESTS_IN_A_CLIP
            && now_frame < dest_start
            && let Some(target) = kept.take()
        {
            return Ok(target);
        }
        let Some(pass) = self.pass() else {
            return Err(StayRefusal::InTransition);
        };
        let Some(p) = pass.pending.filter(|p| !p.own) else {
            return Err(StayRefusal::NothingPending);
        };
        if now_frame >= self.pass_end(pass) {
            return Err(StayRefusal::TooLate);
        }
        if !self.goes_on(pass, now_frame) {
            return Err(StayRefusal::TooLate);
        }
        self.place_own(now_frame);
        Ok(p.to)
    }

    /// Stay, as of `now_frame`.
    ///
    /// - The listener's pending request is taken back. The arrangement's own move is decided again after the Stay.
    /// - Where the place has an authored Stay that applies to this pass, the region plays again once: at its end
    ///   the place goes back to its start. Where it has none, or the press comes after the region has ended in
    ///   this pass, the place plays to its seam and starts again.
    /// - Refused while a clip plays, from the frame the pass ends at, after the seam where only the seam could be
    ///   held, and when there is nothing to do (a Stay already held, or none left, with nothing of the listener's
    ///   pending).
    pub fn stay(&mut self, now_frame: Frame) -> Result<StayAccepted, StayRefusal> {
        let Some(pass) = self.pass() else {
            return Err(StayRefusal::InTransition);
        };
        if now_frame >= self.pass_end(pass) {
            return Err(StayRefusal::TooLate);
        }
        let asked = pass.pending.filter(|p| !p.own);
        let left = self.stays_used < self.stay_limit;
        if asked.is_none() {
            if self.held_boundary.is_some() {
                return Err(StayRefusal::AlreadyHeld);
            }
            if !left {
                return Err(StayRefusal::Spent);
            }
        }
        if left && self.held_boundary.is_none() {
            if asked.is_some() {
                // Judge the authored Stay against the arrangement's own move.
                self.place_own(now_frame);
            }
            let which = match self.stay_join(now_frame) {
                Ok(which) => which,
                Err(refusal) => {
                    self.set_pending(pass.pending); // a refusal changes nothing
                    return Err(refusal);
                }
            };
            self.hold(which);
        } else if asked.is_some() {
            if !self.goes_on(pass, now_frame) {
                return Err(StayRefusal::TooLate);
            }
            self.place_own(now_frame);
        }
        Ok(StayAccepted {
            theme: pass.place,
            cancelled: asked.map(|p| p.to),
            held_boundary: self.held_boundary,
        })
    }

    /// The one decision point for what a Stay repeats: the authored region where one applies and is still ahead,
    /// else the whole scene at its seam.
    fn stay_join(&self, now_frame: Frame) -> Result<Held, StayRefusal> {
        let Some(pass) = self.pass() else {
            return Err(StayRefusal::InTransition);
        };
        let seam = if self.seam_end(pass) < now_frame {
            Err(StayRefusal::TooLate)
        } else {
            Ok(Held::Seam)
        };
        if !self.stay_applies(pass) {
            return seam;
        }
        let region_end = self.spec(pass.place).stay.map_or(0, |stay| {
            pass.anchor + stay.leave_frame.saturating_sub(pass.entered)
        });
        if now_frame < region_end {
            Ok(Held::Region)
        } else if LATE_STAY_TAKES_THE_SEAM {
            seam
        } else {
            Err(StayRefusal::TooLate)
        }
    }

    /// Withdraws a held Stay before it takes effect and gives it back; the arrangement's own move returns.
    /// Returns the frame that was held.
    pub fn withdraw_stay(&mut self, now_frame: Frame) -> Result<Frame, StayRefusal> {
        let Some(boundary) = self.held_boundary else {
            return Err(StayRefusal::NotHeld);
        };
        if now_frame >= boundary {
            return Err(StayRefusal::Committed);
        }
        if self
            .pass()
            .is_some_and(|pass| !self.goes_on(pass, now_frame))
        {
            return Err(StayRefusal::Committed);
        }
        self.held = None;
        self.held_boundary = None;
        self.stays_used = self.stays_used.saturating_sub(1);
        self.place_own(now_frame);
        Ok(boundary)
    }
}
