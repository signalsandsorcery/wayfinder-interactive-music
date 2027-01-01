//! The frame-exact join: a director for songs whose scenes are joined at frames, not at ticks.
//!
//! A [`FrameJoin`] leaves its source at a frame, plays a clip whole (or none), and enters its destination at a
//! frame. Every frame of the output comes from one segment; nothing is mixed. One theme is one *place* in the
//! arrangement, so a scene that comes twice is two places with their own next steps. The arrangement's own move is
//! made pending when a pass starts, so it is never late, and a join has no pickup: its clip starts at the exit.
//! Stay, the answered request, cancel and withdraw follow [`crate::Director`]'s rules and codes.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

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

impl PlaceSpec {
    /// Whether the place plays at least one frame from one `seam` to the next.
    fn loops_through(&self, seam: FrameJoin) -> bool {
        seam.enter_frame <= seam.leave_frame
            && seam.leave_frame <= self.frames
            && seam.leave_frame - seam.enter_frame + seam.clip_frames() >= 1
    }
}

/// Further joins from one place to another, beside the one in [`PlaceGraph::new`]. Each time that way is taken, one of
/// them all plays: any the first time, then any but the last one that played ([`PlaceGraph::with_alternates`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alternates {
    /// The place that is left.
    pub from: ThemeId,
    /// The place that is entered.
    pub to: ThemeId,
    /// Which way this is. Pairs of places with the same number remember together what played last: the same two scenes,
    /// wherever the arrangement has them. They have the same number of joins, in the same order.
    pub way: u32,
    /// The further joins. They may leave and enter at frames of their own.
    pub joins: Vec<FrameJoin>,
}

/// The places of a song and the joins between them, checked once, when the song opens.
#[derive(Clone, Debug)]
pub struct PlaceGraph {
    initial: ThemeId,
    entrance: Option<FrameJoin>,
    final_silence_frames: Frame,
    places: BTreeMap<ThemeId, PlaceSpec>,
    joins: BTreeMap<(ThemeId, ThemeId), FrameJoin>,
    /// The further joins of a pair, and the place of its way in `ways`.
    others: BTreeMap<(ThemeId, ThemeId), (usize, Vec<FrameJoin>)>,
    /// The number of every way with further joins, and how many joins it has with the first. Sorted by number.
    ways: Vec<(u32, u32)>,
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
            others: BTreeMap::new(),
            ways: Vec::new(),
        };
        graph.check()?;
        Ok(graph)
    }

    /// Gives pairs of places that have a join further ones, in place of any given before. A graph without any plays and is
    /// saved as before.
    ///
    /// Refused: a pair without a join, a pair given twice, a list with no join, a join that [`PlaceGraph::new`] would
    /// refuse, and two pairs of one way with different numbers of joins.
    pub fn with_alternates(mut self, alternates: Vec<Alternates>) -> Result<Self, WayfinderError> {
        let mut counts = BTreeMap::new();
        for Alternates { way, joins, .. } in &alternates {
            let most = u32::try_from(joins.len()).unwrap_or(u32::MAX);
            counts.entry(*way).or_insert(most.saturating_add(1));
        }
        self.ways = counts.into_iter().collect();
        self.others.clear();
        for alternate in alternates {
            let Alternates {
                from,
                to,
                way,
                joins,
            } = alternate;
            let bad = |reason| Err(WayfinderError::InvalidJoin { from, to, reason });
            if !self.joins.contains_key(&(from, to)) {
                return bad("alternates for a pair without a join");
            }
            if joins.is_empty() {
                return bad("a list of alternates without a join");
            }
            let (source, destination) = (self.places[&from].frames, self.places[&to].frames);
            if (joins.iter()).any(|j| j.leave_frame > source || j.enter_frame > destination) {
                return bad("the join is outside its scenes");
            }
            if joins
                .iter()
                .any(|j| j.clip.is_some() && j.clip_frames() < 1)
            {
                return bad("a clip of no frames");
            }
            let index = self.ways.partition_point(|&(number, _)| number < way);
            if self.ways[index].1 as usize != joins.len() + 1 {
                return bad("another number of joins than the same way has elsewhere");
            }
            if self.others.insert((from, to), (index, joins)).is_some() {
                return bad("two lists of alternates for one pair");
            }
        }
        self.check_sound()?;
        Ok(self)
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
            if !p.loops_through(seam) {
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
        self.check_sound()
    }

    /// Refuses a place the arrangement passes through without one frame of sound: no clip in, no frame, no clip out.
    fn check_sound(&self) -> Result<(), WayfinderError> {
        for p in self.places.values() {
            let Step::To(to) = p.next else { continue };
            let next = &self.places[&to];
            let silent = |into: &FrameJoin, number| {
                let way = |from, to| self.every_join(from, to).nth(number).copied();
                into.clip.is_none()
                    && own_join(next, into.enter_frame, way).is_some_and(|(_, out)| {
                        out.clip.is_none() && out.leave_frame == into.enter_frame
                    })
            };
            let outs = match next.next {
                Step::To(after) => self.every_join(to, after).count(),
                _ => 1,
            };
            if (self.every_join(p.id, to)).any(|into| (0..outs).any(|number| silent(into, number)))
            {
                return Err(WayfinderError::InvalidPlace {
                    id: to,
                    reason: "the arrangement passes through it without a frame of sound",
                });
            }
        }
        Ok(())
    }

    /// The join of a pair, then its alternates.
    fn every_join(&self, from: ThemeId, to: ThemeId) -> impl Iterator<Item = &FrameJoin> {
        let first = self.joins.get(&(from, to)).into_iter();
        first.chain(self.alternates(from, to))
    }

    /// The place the song starts in.
    pub fn initial_place(&self) -> ThemeId {
        self.initial
    }

    /// A place, by id.
    pub fn place(&self, id: ThemeId) -> Option<&PlaceSpec> {
        self.places.get(&id)
    }

    /// The join from one place to another, if the graph has one. Where it has several, this is the first.
    pub fn join(&self, from: ThemeId, to: ThemeId) -> Option<FrameJoin> {
        self.joins.get(&(from, to)).copied()
    }

    /// The further joins from one place to another. Mostly there are none.
    pub fn alternates(&self, from: ThemeId, to: ThemeId) -> &[FrameJoin] {
        self.others.get(&(from, to)).map_or(&[], |(_, joins)| joins)
    }
}

/// The arrangement's own move for a pass of `place` entered at its frame `entered`: the destination and the join,
/// or `None` for a pass that ends at its seam. A leave point behind the entry is reached after one seam; one the
/// seam can never reach becomes a cut at the scene's last frame. `way` gives the join that a way between two places takes.
fn own_join(
    place: &PlaceSpec,
    entered: Frame,
    way: impl Fn(ThemeId, ThemeId) -> Option<FrameJoin>,
) -> Option<(ThemeId, FrameJoin)> {
    let (to, join) = match place.next {
        Step::Loop => return None,
        Step::End => (
            ThemeId::END,
            place.end.unwrap_or(FrameJoin::cut(place.frames, 0)),
        ),
        Step::To(to) => (to, way(place.id, to)?),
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
        clip_start: Frame,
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

/// The change that is pending, and when it comes ([`JoinDirector::pending`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingChange {
    /// Where it leads; [`ThemeId::END`] for the end of the song.
    pub to: ThemeId,
    /// The output frame at which the scene that plays is left. `None` while the change waits for a clip to end: it is
    /// decided at the first frame of the scene the clip leads to.
    pub exit_frame: Option<Frame>,
    /// The listener asked for it; if not, it is the arrangement's own move. A request for what the arrangement does
    /// next anyway changes nothing, so the move stays the arrangement's own.
    pub asked: bool,
}

/// Which join each way with several takes next. It is drawn when the one before has played, not when a move is planned: so a
/// move that is planned again, asked for or taken back stays the same, and its frames are known beforehand.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Draws {
    seed: u64,
    /// The generator's state (SplitMix64).
    state: u64,
    /// For each of the graph's ways its number and the place of its next join, the first one being 0.
    next: Vec<(u32, u32)>,
}

impl Draws {
    fn new(graph: &PlaceGraph, seed: u64) -> Self {
        let mut draws = Self {
            seed,
            state: 0,
            next: graph.ways.iter().map(|&(way, _)| (way, 0)).collect(),
        };
        draws.restart(graph);
        draws
    }

    /// As at the start of the song. It does not allocate.
    fn restart(&mut self, graph: &PlaceGraph) {
        self.state = self.seed;
        for (index, &(_, count)) in graph.ways.iter().enumerate() {
            self.next[index].1 = self.below(count);
        }
    }

    /// A number below `count`.
    fn below(&mut self, count: u32) -> u32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.state;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        (((x >> 32) * u64::from(count)) >> 32) as u32
    }

    /// The join that `from` is left through for `to`.
    fn join(&self, graph: &PlaceGraph, from: ThemeId, to: ThemeId) -> Option<FrameJoin> {
        let first = graph.join(from, to);
        let Some((way, others)) = graph.others.get(&(from, to)) else {
            return first;
        };
        match self.next[*way].1 {
            0 => first,
            number => others.get(number as usize - 1).copied(),
        }
    }

    /// `join` plays now: the next time the way takes any of its other joins.
    fn played(&mut self, graph: &PlaceGraph, from: ThemeId, to: ThemeId, join: FrameJoin) {
        let Some(&(way, _)) = graph.others.get(&(from, to)) else {
            return;
        };
        if self.join(graph, from, to) != Some(join) {
            // The scene's end, or from a saved state that did not know of alternates: what is next is another one already.
            return;
        }
        let number = self.next[way].1;
        let drawn = self.below(graph.ways[way].1 - 1);
        self.next[way].1 = drawn + u32::from(drawn >= number);
    }
}

/// Serializable save-game checkpoint of a [`JoinDirector`]'s exact playback state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinDirectorState {
    cursor_frame: Frame,
    stay_limit: u32,
    stays_used: u32,
    held: Option<Held>,
    held_boundary: Option<Frame>,
    end_frame: Option<Frame>,
    state: State,
    /// Of a song that has alternates.
    draws: Option<Draws>,
}

impl JoinDirectorState {
    const MAGIC: [u8; 4] = *b"WFJS";
    /// The layout of a song without alternates. Version 2 is the same with [`Draws`] behind it.
    const VERSION: u8 = 1;
    const VERSION_WITH_DRAWS: u8 = 2;

    /// Output frame horizon at which this checkpoint was captured.
    pub fn cursor_frame(&self) -> Frame {
        self.cursor_frame
    }

    fn encode_pending(out: &mut Vec<u8>, p: Option<Pending>) {
        match p {
            None => out.push(0),
            Some(p) => {
                out.push(1);
                out.extend_from_slice(&p.to.0.to_le_bytes());
                out.extend_from_slice(&p.join.leave_frame.to_le_bytes());
                match p.join.clip {
                    None => out.push(0),
                    Some((bid, frames)) => {
                        out.push(1);
                        out.extend_from_slice(&bid.0.to_le_bytes());
                        out.extend_from_slice(&frames.to_le_bytes());
                    }
                }
                out.extend_from_slice(&p.join.enter_frame.to_le_bytes());
                out.push(u8::from(p.own));
                out.push(u8::from(p.wait));
                out.extend_from_slice(&p.exit_frame.to_le_bytes());
            }
        }
    }

    /// Encodes the checkpoint to a compact, deterministic little-endian byte vector.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(128);
        out.extend_from_slice(&Self::MAGIC);
        out.push(match self.draws {
            None => Self::VERSION,
            Some(_) => Self::VERSION_WITH_DRAWS,
        });
        out.extend_from_slice(&self.cursor_frame.to_le_bytes());
        out.extend_from_slice(&self.stay_limit.to_le_bytes());
        out.extend_from_slice(&self.stays_used.to_le_bytes());
        out.push(match self.held {
            None => 0,
            Some(Held::Region) => 1,
            Some(Held::Seam) => 2,
        });
        match self.held_boundary {
            None => out.push(0),
            Some(f) => {
                out.push(1);
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        match self.end_frame {
            None => out.push(0),
            Some(f) => {
                out.push(1);
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        match self.state {
            State::NotStarted => out.push(0),
            State::Place(pass) => {
                out.push(1);
                out.extend_from_slice(&pass.place.0.to_le_bytes());
                out.extend_from_slice(&pass.anchor.to_le_bytes());
                out.extend_from_slice(&pass.entered.to_le_bytes());
                out.extend_from_slice(&pass.loop_count.to_le_bytes());
                Self::encode_pending(&mut out, pass.pending);
            }
            State::Clip {
                from,
                clip,
                clip_start,
                to,
                enter,
                dest_start,
                loop_count,
                carry,
                kept,
            } => {
                out.push(2);
                match from {
                    None => out.push(0),
                    Some(id) => {
                        out.push(1);
                        out.extend_from_slice(&id.0.to_le_bytes());
                    }
                }
                out.extend_from_slice(&clip.0.to_le_bytes());
                out.extend_from_slice(&clip_start.to_le_bytes());
                out.extend_from_slice(&to.0.to_le_bytes());
                out.extend_from_slice(&enter.to_le_bytes());
                out.extend_from_slice(&dest_start.to_le_bytes());
                out.extend_from_slice(&loop_count.to_le_bytes());
                Self::encode_pending(&mut out, carry);
                match kept {
                    None => out.push(0),
                    Some(id) => {
                        out.push(1);
                        out.extend_from_slice(&id.0.to_le_bytes());
                    }
                }
            }
            State::Ended { last } => {
                out.push(3);
                out.extend_from_slice(&last.0.to_le_bytes());
            }
        }
        if let Some(draws) = &self.draws {
            out.extend_from_slice(&draws.seed.to_le_bytes());
            out.extend_from_slice(&draws.state.to_le_bytes());
            out.extend_from_slice(&(draws.next.len() as u32).to_le_bytes());
            for (way, next) in &draws.next {
                out.extend_from_slice(&way.to_le_bytes());
                out.extend_from_slice(&next.to_le_bytes());
            }
        }
        out
    }

    /// Decodes a [`JoinDirectorState`] previously produced by [`JoinDirectorState::to_bytes`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WayfinderError> {
        let mut cur = 0usize;
        let take = |cur: &mut usize, n: usize| -> Result<&[u8], WayfinderError> {
            let end = cur
                .checked_add(n)
                .ok_or(WayfinderError::InvalidState("truncated join state"))?;
            if end > bytes.len() {
                return Err(WayfinderError::InvalidState("truncated join state"));
            }
            let slice = &bytes[*cur..end];
            *cur = end;
            Ok(slice)
        };
        let u8_at = |cur: &mut usize| -> Result<u8, WayfinderError> { Ok(take(cur, 1)?[0]) };
        let bool_at = |cur: &mut usize| -> Result<bool, WayfinderError> {
            match u8_at(cur)? {
                0 => Ok(false),
                1 => Ok(true),
                _ => Err(WayfinderError::InvalidState("invalid boolean tag")),
            }
        };
        let u32_at = |cur: &mut usize| -> Result<u32, WayfinderError> {
            let b = take(cur, 4)?;
            Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let u64_at = |cur: &mut usize| -> Result<u64, WayfinderError> {
            let b = take(cur, 8)?;
            Ok(u64::from_le_bytes([
                b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
            ]))
        };
        let decode_pending = |cur: &mut usize| -> Result<Option<Pending>, WayfinderError> {
            if !bool_at(cur)? {
                return Ok(None);
            }
            let to = ThemeId(u32_at(cur)?);
            let leave_frame = u64_at(cur)?;
            let clip = if bool_at(cur)? {
                let bid = BridgeId(u32_at(cur)?);
                let frames = u64_at(cur)?;
                if frames == 0 {
                    return Err(WayfinderError::InvalidState("zero-length join clip"));
                }
                Some((bid, frames))
            } else {
                None
            };
            let enter_frame = u64_at(cur)?;
            let own = bool_at(cur)?;
            let wait = bool_at(cur)?;
            let exit_frame = u64_at(cur)?;
            Ok(Some(Pending {
                to,
                join: FrameJoin {
                    leave_frame,
                    clip,
                    enter_frame,
                },
                own,
                wait,
                exit_frame,
            }))
        };

        if take(&mut cur, 4)? != Self::MAGIC {
            return Err(WayfinderError::InvalidState("bad join state magic"));
        }
        let with_draws = match u8_at(&mut cur)? {
            Self::VERSION => false,
            Self::VERSION_WITH_DRAWS => true,
            _ => {
                return Err(WayfinderError::InvalidState(
                    "unsupported join state version",
                ));
            }
        };
        let cursor_frame = u64_at(&mut cur)?;
        let stay_limit = u32_at(&mut cur)?;
        let stays_used = u32_at(&mut cur)?;
        let held = match u8_at(&mut cur)? {
            0 => None,
            1 => Some(Held::Region),
            2 => Some(Held::Seam),
            _ => return Err(WayfinderError::InvalidState("invalid held tag")),
        };
        let held_boundary = if bool_at(&mut cur)? {
            Some(u64_at(&mut cur)?)
        } else {
            None
        };
        let end_frame = if bool_at(&mut cur)? {
            Some(u64_at(&mut cur)?)
        } else {
            None
        };
        let state = match u8_at(&mut cur)? {
            0 => State::NotStarted,
            1 => State::Place(Pass {
                place: ThemeId(u32_at(&mut cur)?),
                anchor: u64_at(&mut cur)?,
                entered: u64_at(&mut cur)?,
                loop_count: u32_at(&mut cur)?,
                pending: decode_pending(&mut cur)?,
            }),
            2 => {
                let from = if bool_at(&mut cur)? {
                    Some(ThemeId(u32_at(&mut cur)?))
                } else {
                    None
                };
                let clip = BridgeId(u32_at(&mut cur)?);
                let clip_start = u64_at(&mut cur)?;
                let to = ThemeId(u32_at(&mut cur)?);
                let enter = u64_at(&mut cur)?;
                let dest_start = u64_at(&mut cur)?;
                let loop_count = u32_at(&mut cur)?;
                let carry = decode_pending(&mut cur)?;
                let kept = if bool_at(&mut cur)? {
                    Some(ThemeId(u32_at(&mut cur)?))
                } else {
                    None
                };
                State::Clip {
                    from,
                    clip,
                    clip_start,
                    to,
                    enter,
                    dest_start,
                    loop_count,
                    carry,
                    kept,
                }
            }
            3 => State::Ended {
                last: ThemeId(u32_at(&mut cur)?),
            },
            _ => return Err(WayfinderError::InvalidState("invalid join state tag")),
        };
        let draws = if with_draws {
            let (seed, state) = (u64_at(&mut cur)?, u64_at(&mut cur)?);
            // The list grows as it is read: a count that lies reserves nothing.
            let mut next = Vec::new();
            for _ in 0..u32_at(&mut cur)? {
                next.push((u32_at(&mut cur)?, u32_at(&mut cur)?));
            }
            Some(Draws { seed, state, next })
        } else {
            None
        };
        if cur != bytes.len() {
            return Err(WayfinderError::InvalidState("trailing bytes in join state"));
        }
        Ok(Self {
            cursor_frame,
            stay_limit,
            stays_used,
            held,
            held_boundary,
            end_frame,
            state,
            draws,
        })
    }
}

/// A director for a [`PlaceGraph`]: frames in, [`DirectorAction`]s out.
///
/// The host renders up to [`JoinDirector::next_change`] and then calls [`JoinDirector::advance_to`] with it: at
/// most four actions come back, so a list with room for eight never grows. A host may also advance block by
/// block; the actions are the same.
#[derive(Clone, Debug)]
pub struct JoinDirector {
    graph: PlaceGraph,
    state: State,
    last_horizon_frame: Frame,
    stay_limit: u32,
    stays_used: u32,
    held: Option<Held>,
    held_boundary: Option<Frame>,
    end_frame: Option<Frame>,
    draws: Draws,
}

impl JoinDirector {
    /// A director at the start of the song: nothing has played. Where the graph has alternates it always draws the same:
    /// [`JoinDirector::with_seed`] gives each playing of the song its own.
    pub fn new(graph: PlaceGraph) -> Self {
        Self::with_seed(graph, 0)
    }

    /// As [`JoinDirector::new`]. `seed` decides which of a way's joins plays each time; the same seed gives the same.
    pub fn with_seed(graph: PlaceGraph, seed: u64) -> Self {
        Self {
            draws: Draws::new(&graph, seed),
            graph,
            state: State::NotStarted,
            last_horizon_frame: 0,
            stay_limit: u32::MAX,
            stays_used: 0,
            held: None,
            held_boundary: None,
            end_frame: None,
        }
    }

    /// Latest output frame horizon reached by [`JoinDirector::advance_to`], [`JoinDirector::seek`], or [`JoinDirector::restore_state`].
    pub fn cursor_frame(&self) -> Frame {
        self.last_horizon_frame
    }

    /// Captures a serializable checkpoint of the director's exact place, join clip, and stay state.
    pub fn snapshot_state(&self) -> JoinDirectorState {
        JoinDirectorState {
            cursor_frame: self.last_horizon_frame,
            stay_limit: self.stay_limit,
            stays_used: self.stays_used,
            held: self.held,
            held_boundary: self.held_boundary,
            end_frame: self.end_frame,
            state: self.state,
            draws: (!self.graph.ways.is_empty()).then(|| self.draws.clone()),
        }
    }

    /// Restores a previously captured [`JoinDirectorState`] after validating all place references against the graph,
    /// and emits the [`DirectorAction::StartSegment`] instruction needed to resume playback at `state.cursor_frame()`.
    ///
    /// A state that was saved without the graph's alternates goes on with this director's own draws.
    pub fn restore_state(
        &mut self,
        state: &JoinDirectorState,
        out: &mut Vec<DirectorAction>,
    ) -> Result<(), WayfinderError> {
        let check_place_or_end = |id: ThemeId, allow_end: bool| -> Result<(), WayfinderError> {
            if allow_end && id == ThemeId::END {
                return Ok(());
            }
            if self.graph.places.contains_key(&id) {
                Ok(())
            } else {
                Err(WayfinderError::UnknownTheme(id))
            }
        };
        match state.state {
            State::NotStarted => {}
            State::Place(pass) => {
                check_place_or_end(pass.place, false)?;
                if pass.anchor > state.cursor_frame {
                    return Err(WayfinderError::InvalidState(
                        "pass anchor exceeds cursor_frame",
                    ));
                }
                if let Some(p) = pass.pending {
                    check_place_or_end(p.to, true)?;
                }
            }
            State::Clip {
                from,
                clip_start,
                to,
                dest_start,
                carry,
                kept,
                ..
            } => {
                if let Some(f) = from {
                    check_place_or_end(f, false)?;
                }
                check_place_or_end(to, true)?;
                if dest_start < clip_start || clip_start > state.cursor_frame {
                    return Err(WayfinderError::InvalidState(
                        "clip bounds inconsistent with cursor_frame",
                    ));
                }
                if let Some(p) = carry {
                    check_place_or_end(p.to, true)?;
                }
                if let Some(k) = kept {
                    check_place_or_end(k, true)?;
                }
            }
            State::Ended { last } => {
                check_place_or_end(last, false)?;
            }
        }
        if let Some(draws) = &state.draws {
            let fits = |(&(way, next), &(known, count)): (&(u32, u32), &(u32, u32))| {
                way == known && next < count
            };
            let ways = &self.graph.ways;
            if draws.next.len() != ways.len() || !draws.next.iter().zip(ways).all(fits) {
                return Err(WayfinderError::InvalidState(
                    "the state is of a song with other alternates",
                ));
            }
            self.draws.clone_from(draws);
        }
        self.state = state.state;
        self.last_horizon_frame = state.cursor_frame;
        self.stay_limit = state.stay_limit;
        self.stays_used = state.stays_used;
        self.held = state.held;
        self.held_boundary = state.held_boundary;
        self.end_frame = state.end_frame;
        self.emit_active_segment_at(state.cursor_frame, out);
        Ok(())
    }

    /// Deterministically seeks the director from the start of the arrangement to `target_frame`,
    /// emitting only the [`DirectorAction::StartSegment`] instruction sounding at `target_frame`
    /// with exact `source_offset_frames` (or none if the arrangement has ended). It does not allocate where `out` has room for
    /// eight.
    pub fn seek(&mut self, target_frame: Frame, out: &mut Vec<DirectorAction>) {
        self.state = State::NotStarted;
        self.draws.restart(&self.graph);
        self.last_horizon_frame = 0;
        self.stays_used = 0;
        self.held = None;
        self.held_boundary = None;
        self.end_frame = None;

        let given = out.len();
        while let Some(next) = self.next_change() {
            if next > target_frame {
                break;
            }
            // Fast-skip infinite pure loops (Step::Loop with no seam clip) in O(1).
            if let State::Place(pass) = self.state
                && self.held.is_none()
                && pass.pending.is_none()
            {
                let spec = *self.spec(pass.place);
                if spec.next == Step::Loop
                    && spec.seam.clip.is_none()
                    && pass.entered == spec.seam.enter_frame
                {
                    let cycle = spec.seam.leave_frame.saturating_sub(spec.seam.enter_frame);
                    if cycle > 0 && target_frame >= pass.anchor + cycle {
                        let skips = (target_frame - pass.anchor) / cycle;
                        self.state = State::Place(Pass {
                            place: pass.place,
                            anchor: pass.anchor + skips * cycle,
                            entered: pass.entered,
                            loop_count: pass
                                .loop_count
                                .saturating_add(u32::try_from(skips).unwrap_or(u32::MAX)),
                            pending: None,
                        });
                        break;
                    }
                }
            }
            self.advance_to(next, out);
            out.truncate(given); // only what sounds at the target is told
        }
        self.last_horizon_frame = target_frame;
        self.emit_active_segment_at(target_frame, out);
    }

    fn emit_active_segment_at(&self, at_frame: Frame, out: &mut Vec<DirectorAction>) {
        match self.state {
            State::NotStarted | State::Ended { .. } => {}
            State::Place(pass) => {
                let spec_frames = self.spec(pass.place).frames;
                let source_offset_frames =
                    (pass.entered + at_frame.saturating_sub(pass.anchor)).min(spec_frames);
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(pass.place),
                    at_frame,
                    source_offset_frames,
                    fade_in_frames: 0,
                });
            }
            State::Clip {
                clip, clip_start, ..
            } => {
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Bridge(clip),
                    at_frame,
                    source_offset_frames: at_frame.saturating_sub(clip_start),
                    fade_in_frames: 0,
                });
            }
        }
    }

    /// Stays a visit to a place may use. A visit ends when the place is left for another.
    pub fn set_stay_limit(&mut self, passes: u32) {
        self.stay_limit = passes;
    }

    /// Gives a place another seam: for a song that begins before all of its sound is known, and with it how a scene
    /// meets itself. Until then the place has the seam that leaves earliest, so that none is passed.
    ///
    /// From here on the director plays as if the graph had been built with `seam`: a held Stay and a request that waits
    /// for the seam move with it. It does not allocate.
    ///
    /// Refused, with nothing changed: a place that is not there, a seam that plays no frame or has a clip of no frames,
    /// while the place's seam plays, where this pass has already gone past `seam`, and where a request that waits could
    /// not be taken behind it.
    pub fn set_seam(&mut self, place: ThemeId, seam: FrameJoin) -> Result<(), WayfinderError> {
        let bad = |reason| Err(WayfinderError::InvalidPlace { id: place, reason });
        let Some(spec) = self.graph.places.get(&place) else {
            return Err(WayfinderError::UnknownTheme(place));
        };
        if !spec.loops_through(seam) || (seam.clip.is_some() && seam.clip_frames() < 1) {
            return bad("its seam plays no frame");
        }
        if matches!(self.state, State::Clip { from: Some(from), to, .. } if from == place && to == place)
        {
            return bad("its seam plays now");
        }
        let spec = PlaceSpec { seam, ..*spec };
        let pass = self.pass().filter(|pass| pass.place == place);
        if let Some(mut pass) = pass {
            let join = pass_end_join(&spec, pass.entered);
            let end = pass.anchor + join.leave_frame.saturating_sub(pass.entered);
            let waits = pass.pending.is_none_or(|p| p.wait);
            if waits && self.held != Some(Held::Region) && end < self.last_horizon_frame {
                return bad("this pass has gone past the seam");
            }
            if let Some(p) = pass.pending.as_mut()
                && p.wait
            {
                if p.join.leave_frame < join.enter_frame {
                    return bad("what waits for the seam could not be taken behind it");
                }
                p.exit_frame = end + join.clip_frames() + p.join.leave_frame - join.enter_frame;
                self.set_pending(pass.pending);
            }
            if self.held == Some(Held::Seam) {
                self.held_boundary = Some(end);
            }
        }
        self.graph.places.entry(place).and_modify(|p| *p = spec);
        Ok(())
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

    fn own_join(&self, pass: Pass) -> Option<(ThemeId, FrameJoin)> {
        let way = |from, to| self.draws.join(&self.graph, from, to);
        own_join(self.spec(pass.place), pass.entered, way)
    }

    fn seam_end(&self, pass: Pass) -> Frame {
        let join = pass_end_join(self.spec(pass.place), pass.entered);
        pass.anchor + join.leave_frame.saturating_sub(pass.entered)
    }

    /// Whether this pass still has an end of its own at or after `now`: the arrangement's move, or the seam. Without
    /// one, taking back what is pending would end the pass at a frame that has been heard already.
    fn goes_on(&self, pass: Pass, now: Frame) -> bool {
        self.own_join(pass).is_some_and(|(_, join)| {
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
        let pending = self.own_join(pass).and_then(|(to, join)| {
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

    /// The change that is pending, with the frame it comes at and whose it is. `None` when nothing is pending: the scene
    /// meets itself, a Stay holds it, or the song has not started or has ended.
    ///
    /// A request that waits for the scene to meet itself once stays visible here while the clip of that seam plays.
    /// [`JoinDirector::snapshot`] does not name it then.
    pub fn pending(&self) -> Option<PendingChange> {
        let known = |p: Pending| PendingChange {
            to: p.to,
            exit_frame: Some(p.exit_frame),
            asked: !p.own,
        };
        match self.state {
            State::Place(pass) => pass.pending.map(known),
            // Asked for the scene the clip leads to: it takes back what was carried, and nothing is left to come.
            State::Clip {
                to, kept: Some(k), ..
            } => (k != to).then_some(PendingChange {
                to: k,
                exit_frame: None,
                asked: true,
            }),
            State::Clip { carry, .. } => carry.map(known),
            State::NotStarted | State::Ended { .. } => None,
        }
    }

    /// The join the way from one place to another takes the next time, if the graph has that way: for a host that gets its
    /// sound ready. Without alternates it is [`PlaceGraph::join`]. It changes only when the way is taken.
    pub fn next_join(&self, from: ThemeId, to: ThemeId) -> Option<FrameJoin> {
        self.draws.join(&self.graph, from, to)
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

    /// The output frame at which the place that sounds meets itself at its seam, or `None` while a clip plays and where the
    /// pass ends in another way: with a change, or an authored Stay.
    pub fn next_seam(&self) -> Option<Frame> {
        let pass = self.pass()?;
        let other = self.held == Some(Held::Region) || pass.pending.is_some_and(|p| !p.wait);
        (!other).then(|| self.seam_end(pass))
    }

    /// Advances up to `horizon_frame` and appends the actions due by then to `out`. A join's actions: the place
    /// stops at the exit and the clip starts there; the clip stops after its frames and the destination starts,
    /// with `source_offset_frames` at its entry frame. A literal join is the stop and the start at one frame.
    /// No segment leaves a tail.
    pub fn advance_to(&mut self, horizon_frame: Frame, out: &mut Vec<DirectorAction>) {
        self.last_horizon_frame = self.last_horizon_frame.max(horizon_frame);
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
                    clip_start: _,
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
                        self.draws.played(&self.graph, pass.place, p.to, p.join);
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
                    clip_start: at,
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
            match self.draws.join(&self.graph, pass.place, target) {
                Some(join) => join,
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
