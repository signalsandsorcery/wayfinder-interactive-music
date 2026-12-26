use orrery_time::{Frame, Ticks};

use crate::{
    BridgeId, MacroId, SegmentRef, SyncRule, ThemeId, TransitionGraph, TransitionKind,
    WayfinderError,
};

/// Sample-accurate instruction emitted by [`Director::advance_to`] for `Procession` / `Leyline`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum DirectorAction {
    /// Start playing a theme or bridge segment at `at_frame`, from `source_offset_frames`.
    StartSegment {
        /// Which segment to start.
        segment: SegmentRef,
        /// Exact output frame when playback begins.
        at_frame: Frame,
        /// Offset within the segment's audio/MIDI source in frames.
        source_offset_frames: Frame,
        /// Frames over which to fade the incoming segment in (0 for hard/seam entry; `crossfade_frames` for Crossfade transitions).
        fade_in_frames: Frame,
    },
    /// Stop a segment cleanly at `at_frame`, letting any decay tail ring for `tail_frames`.
    StopSegment {
        /// Which segment to stop.
        segment: SegmentRef,
        /// Exact output frame when the body stops.
        at_frame: Frame,
        /// Additional frames to keep the tail voice alive with a fade-out.
        tail_frames: Frame,
    },
    /// Ramp a target node parameter in response to a macro (RTPC) change.
    SetMacroParam {
        /// Target node ID.
        target_node: u32,
        /// Target parameter index.
        param_index: u32,
        /// Target parameter value.
        value: f32,
        /// Exact frame to start the ramp.
        at_frame: Frame,
        /// Ramp length in frames.
        ramp_frames: Frame,
    },
}

/// Lightweight read-only UI/lock-screen snapshot of the director's current state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectorSnapshot {
    /// Currently sounding segment.
    pub active: SegmentRef,
    /// Current or target theme.
    pub current_theme: ThemeId,
    /// Pending destination theme if a transition is queued.
    pub pending_theme: Option<ThemeId>,
    /// Completed loops on the current theme.
    pub loop_count: u32,
    /// The pass end a Stay holds, if one is held: the theme starts again there.
    pub held_boundary: Option<Frame>,
    /// Stays accepted in this visit to the theme, the held one included.
    pub stays_used: u32,
    /// A finish is pending: the next exit leads to the end of the song ([`crate::JoinDirector`] only).
    pub pending_end: bool,
    /// The output frame at which the song has ended, after its exit and final silence; `None` while it plays
    /// ([`crate::JoinDirector`] only).
    pub end_frame: Option<Frame>,
}

/// What an accepted [`Director::stay`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StayAccepted {
    /// The theme that stays.
    pub theme: ThemeId,
    /// The destination of the pending transition that was taken back, if one was pending.
    pub cancelled: Option<ThemeId>,
    /// The pass end that is now held. `None` when this visit had no Stay left: the pending transition was still
    /// taken back, and autonomous progression is free at the pass end.
    pub held_boundary: Option<Frame>,
}

/// Why [`Director::stay`], [`Director::cancel_pending`] or [`Director::withdraw_stay`] was refused. A refusal
/// changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StayRefusal {
    /// A bridge is playing. The transition completes.
    InTransition,
    /// The pending transition is committed (its own audio has begun or begins at this frame), or the pass has
    /// ended.
    TooLate,
    /// This visit to the theme has used its Stays, none of them is in force now, and nothing is pending.
    Spent,
    /// The next pass end is already held, and nothing is pending. Reported before [`StayRefusal::Spent`]: a
    /// Stay that is in force is not called used up.
    AlreadyHeld,
    /// No transition is pending ([`Director::cancel_pending`] only).
    NothingPending,
    /// No pass end is held ([`Director::withdraw_stay`] only).
    NotHeld,
    /// The held pass end is at or before this frame ([`Director::withdraw_stay`] only).
    Committed,
}

impl StayRefusal {
    /// The code every host reports. Stable.
    pub fn code(&self) -> &'static str {
        match self {
            StayRefusal::InTransition => "STAY_IN_TRANSITION",
            StayRefusal::TooLate => "STAY_TOO_LATE",
            StayRefusal::Spent => "STAY_SPENT",
            StayRefusal::AlreadyHeld => "STAY_ALREADY_HELD",
            StayRefusal::NothingPending => "NOTHING_PENDING",
            StayRefusal::NotHeld => "STAY_NOT_HELD",
            StayRefusal::Committed => "STAY_COMMITTED",
        }
    }
}

impl std::fmt::Display for StayRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for StayRefusal {}

/// What an accepted [`Director::request`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestAccepted {
    /// The transition is pending: the theme is left at `exit_frame`.
    Queued {
        /// The theme asked for.
        to: ThemeId,
        /// The frame at which the playing theme is left.
        exit_frame: Frame,
        /// The destination of the pending transition this request took the place of, if another was pending.
        replaced: Option<ThemeId>,
    },
    /// The theme asked for is the one playing: the pending transition was taken back. Nothing is held.
    ChangeCancelled {
        /// The destination that was pending.
        cancelled: ThemeId,
    },
    /// The theme asked for is the one playing and nothing was pending. Nothing changed.
    AlreadyPlaying,
}

/// Why [`Director::request`] was refused. A refusal changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestRefusal {
    /// The graph has no such theme. Reported before every other refusal.
    UnknownTheme,
    /// The graph has no edge from the playing theme to the one asked for, and the director takes authored edges
    /// only (see [`Director::set_authored_edges_only`]).
    NoJoin,
    /// Another transition is committed: its own audio has begun or begins at this frame.
    TooLate,
    /// A bridge is playing. The transition completes.
    InTransition,
}

impl RequestRefusal {
    /// The code every host reports. Stable.
    pub fn code(&self) -> &'static str {
        match self {
            RequestRefusal::UnknownTheme => "SCENE_UNKNOWN",
            RequestRefusal::NoJoin => "SCENE_NO_JOIN",
            RequestRefusal::TooLate => "SCENE_TOO_LATE",
            RequestRefusal::InTransition => "SCENE_IN_TRANSITION",
        }
    }
}

impl std::fmt::Display for RequestRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for RequestRefusal {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveState {
    PlayingTheme {
        theme: ThemeId,
        pass_start_frame: Frame,
        loop_count: u32,
        pending: Option<PendingTransition>,
    },
    PlayingBridge {
        from: ThemeId,
        bridge: BridgeId,
        to: ThemeId,
        bridge_start_frame: Frame,
        dest_start_frame: Frame,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingTransition {
    to: ThemeId,
    exit_frame: Frame,
    kind: TransitionKind,
    /// The bridge's start has been given to the host: the transition is committed whatever "now" is.
    announced: bool,
}

/// Deterministic interactive & autonomous music director.
pub struct Director {
    graph: TransitionGraph,
    state: ActiveState,
    started: bool,
    rng_state: u64,
    pending_actions: Vec<DirectorAction>,
    /// Stays a visit to a theme may use.
    stay_limit: u32,
    /// Stays accepted in this visit, the held one included.
    stays_used: u32,
    /// The pass end a Stay holds.
    held_boundary: Option<Frame>,
    /// Held pass ends already passed in this visit. They are extra to the theme's own loop limits.
    held_passes: u32,
    /// Whether [`Director::request`] refuses a pair of themes that has no edge.
    authored_edges_only: bool,
}

impl Director {
    /// Creates a new director starting at `graph.initial_theme()`.
    pub fn new(graph: TransitionGraph, seed: u64) -> Self {
        let initial = graph.initial_theme();
        Self {
            graph,
            state: ActiveState::PlayingTheme {
                theme: initial,
                pass_start_frame: 0,
                loop_count: 0,
                pending: None,
            },
            started: false,
            rng_state: seed ^ 0x9E37_79B9_7F4A_7C15,
            pending_actions: Vec::new(),
            stay_limit: u32::MAX,
            stays_used: 0,
            held_boundary: None,
            held_passes: 0,
            authored_edges_only: false,
        }
    }

    /// Sets whether [`Director::request`] refuses a transition between two themes that have no edge
    /// ([`RequestRefusal::NoJoin`]). The default is `false`: such a pair is crossed with a short fade, as
    /// [`Director::request_transition`] does. Autonomous progression is not affected.
    pub fn set_authored_edges_only(&mut self, only: bool) {
        self.authored_edges_only = only;
    }

    /// Sets how many Stays one visit to a theme may use. The default is no limit.
    pub fn set_stay_limit(&mut self, passes: u32) {
        self.stay_limit = passes;
    }

    /// Returns a snapshot suitable for UI display or lock-screen metadata.
    pub fn snapshot(&self) -> DirectorSnapshot {
        match self.state {
            ActiveState::PlayingTheme {
                theme,
                loop_count,
                pending,
                ..
            } => DirectorSnapshot {
                active: SegmentRef::Theme(theme),
                current_theme: theme,
                pending_theme: pending.map(|p| p.to),
                loop_count,
                held_boundary: self.held_boundary,
                stays_used: self.stays_used,
                pending_end: false,
                end_frame: None,
            },
            ActiveState::PlayingBridge { bridge, to, .. } => DirectorSnapshot {
                active: SegmentRef::Bridge(bridge),
                current_theme: to,
                pending_theme: None,
                loop_count: 0,
                held_boundary: None,
                stays_used: 0,
                pending_end: false,
                end_frame: None,
            },
        }
    }

    /// Returns the segments reachable in 1 hop from the active theme (for `Scriptorium` L1 hot-head pinning).
    pub fn prefetch_hints(&self) -> Vec<SegmentRef> {
        match self.state {
            ActiveState::PlayingTheme { theme, .. } => self.graph.reachable_from(theme),
            ActiveState::PlayingBridge { to, .. } => self.graph.reachable_from(to),
        }
    }

    /// Sets a continuous macro parameter (RTPC) in `0.0..=1.0`, emitting ramp actions at `at_frame`.
    pub fn set_macro(
        &mut self,
        id: MacroId,
        normalized: f32,
        at_frame: Frame,
        ramp_frames: Frame,
    ) -> Result<(), WayfinderError> {
        if !normalized.is_finite() || !(0.0..=1.0).contains(&normalized) {
            return Err(WayfinderError::InvalidMacroValue { id });
        }
        for m in self.graph.macros() {
            if m.macro_id == id {
                let value = m.min_value + (m.max_value - m.min_value) * normalized;
                self.pending_actions.push(DirectorAction::SetMacroParam {
                    target_node: m.target_node,
                    param_index: m.param_index,
                    value,
                    at_frame,
                    ramp_frames,
                });
            }
        }
        Ok(())
    }

    /// Requests an interactive transition to `target` as of `now_frame`.
    ///
    /// A request that the director cannot take now is an error ([`WayfinderError::NotTaken`]) and changes nothing: one
    /// made while a bridge plays, or for another theme once the pending transition's own audio has been given to the
    /// host. A request for the theme that is playing is `Ok(())` and leaves a pending transition as it is.
    /// [`Director::request`] is the same request with a full answer.
    pub fn request_transition(
        &mut self,
        target: ThemeId,
        now_frame: Frame,
    ) -> Result<(), WayfinderError> {
        if self.graph.theme(target).is_none() {
            return Err(WayfinderError::UnknownTheme(target));
        }

        if let ActiveState::PlayingTheme {
            theme,
            pass_start_frame,
            ref mut pending,
            ..
        } = self.state
        {
            if theme == target {
                return Ok(());
            }
            if let Some(p) = *pending
                && p.announced
            {
                // Its own audio has been given to the host: it happens as authored.
                return if p.to == target {
                    Ok(())
                } else {
                    Err(WayfinderError::NotTaken(RequestRefusal::TooLate))
                };
            }
            let spec = self.graph.theme(theme).expect("validated theme");
            let edge = self.graph.edge(theme, target);
            let sync = edge.and_then(|e| e.sync).unwrap_or(spec.default_sync);
            let kind = edge.map(|e| e.kind).unwrap_or(TransitionKind::Crossfade {
                crossfade_frames: 2_048,
            });
            // A bridge's own audio starts its pickup before the exit: the exit is one the pickup fits before.
            let pickup_frames = match kind {
                TransitionKind::Bridge(bid) => {
                    let bspec = self.graph.bridge(bid).expect("validated bridge");
                    bspec.tempo_map.frame_at(bspec.pre_entry_ticks)
                }
                TransitionKind::Crossfade { .. } => 0,
            };

            let exit_frame =
                fitting_exit_frame(spec, pass_start_frame, now_frame, sync, pickup_frames);
            *pending = Some(PendingTransition {
                to: target,
                exit_frame,
                kind,
                announced: false,
            });
            // A new request is the listener's latest word: a held pass end is released and its Stay given back.
            if self.held_boundary.take().is_some() {
                self.stays_used = self.stays_used.saturating_sub(1);
            }
            Ok(())
        } else {
            Err(WayfinderError::NotTaken(RequestRefusal::InTransition))
        }
    }

    /// Requests an interactive transition to `target` as of `now_frame` (the first frame the caller can still
    /// change), and says what became of the request.
    ///
    /// - A theme the graph does not have is refused, whatever is playing.
    /// - While a bridge plays the request is refused: the transition completes.
    /// - A request for the theme that is already pending is accepted again and changes nothing.
    /// - Once another pending transition is committed (see [`Director::cancel_pending`]) the request is refused,
    ///   whichever theme it asks for.
    /// - A request for the theme that is playing takes back a pending transition and holds nothing. With nothing
    ///   pending it changes nothing: a held pass end stays held.
    /// - With [`Director::set_authored_edges_only`], a pair of themes with no edge is refused.
    /// - Otherwise the transition is pending, in place of an uncommitted one if there was one, exactly as
    ///   [`Director::request_transition`] queues it: a held pass end is released and its Stay given back.
    ///
    /// A refusal changes nothing.
    pub fn request(
        &mut self,
        target: ThemeId,
        now_frame: Frame,
    ) -> Result<RequestAccepted, RequestRefusal> {
        if self.graph.theme(target).is_none() {
            return Err(RequestRefusal::UnknownTheme);
        }
        let ActiveState::PlayingTheme {
            theme,
            pass_start_frame,
            loop_count,
            pending,
        } = self.state
        else {
            return Err(RequestRefusal::InTransition);
        };
        if let Some(p) = pending {
            if p.to == target {
                return Ok(RequestAccepted::Queued {
                    to: target,
                    exit_frame: p.exit_frame,
                    replaced: None,
                });
            }
            if now_frame >= self.commit_frame(p) {
                return Err(RequestRefusal::TooLate);
            }
        }
        if theme == target {
            let Some(p) = pending else {
                return Ok(RequestAccepted::AlreadyPlaying);
            };
            self.state = ActiveState::PlayingTheme {
                theme,
                pass_start_frame,
                loop_count,
                pending: None,
            };
            return Ok(RequestAccepted::ChangeCancelled { cancelled: p.to });
        }
        if self.authored_edges_only && self.graph.edge(theme, target).is_none() {
            return Err(RequestRefusal::NoJoin);
        }
        self.request_transition(target, now_frame)
            .map_err(|error| match error {
                WayfinderError::NotTaken(why) => why,
                _ => RequestRefusal::UnknownTheme,
            })?;
        // `request_transition` has just queued it; the fallback is never taken.
        let exit_frame = match self.state {
            ActiveState::PlayingTheme {
                pending: Some(queued),
                ..
            } => queued.exit_frame,
            _ => now_frame,
        };
        Ok(RequestAccepted::Queued {
            to: target,
            exit_frame,
            replaced: pending.map(|p| p.to),
        })
    }

    /// Takes back the pending transition, as of `now_frame`: the first frame the caller can still change.
    ///
    /// It can be taken back until its commit frame, the first frame of its own audio: the exit frame for a
    /// crossfade, the exit frame less the pickup for a bridge. Nothing is emitted, because nothing had started:
    /// the theme plays on. Returns the destination that was pending.
    pub fn cancel_pending(&mut self, now_frame: Frame) -> Result<ThemeId, StayRefusal> {
        match self.state {
            ActiveState::PlayingBridge { .. } => Err(StayRefusal::InTransition),
            ActiveState::PlayingTheme {
                theme,
                pass_start_frame,
                loop_count,
                pending,
            } => {
                let Some(p) = pending else {
                    return Err(StayRefusal::NothingPending);
                };
                if now_frame >= self.commit_frame(p) {
                    return Err(StayRefusal::TooLate);
                }
                self.state = ActiveState::PlayingTheme {
                    theme,
                    pass_start_frame,
                    loop_count,
                    pending: None,
                };
                Ok(p.to)
            }
        }
    }

    /// Stay: keep the current theme at its next boundary, as of `now_frame` (the first frame the caller can
    /// still change).
    ///
    /// - A pending transition is taken back, as [`Director::cancel_pending`] does.
    /// - If this visit still has a Stay (see [`Director::set_stay_limit`]), the theme's next pass end is held:
    ///   the theme starts again there and autonomous progression is not consulted. A held pass is extra: it
    ///   does not count toward the theme's `min_loops` and `max_loops` and draws no random number, so later
    ///   autonomous steps are the same ones, one pass later.
    /// - With no Stay left, a pending transition is still taken back and nothing is held.
    ///
    /// Refused while a bridge plays, once a pending transition is committed, and when there is nothing to do
    /// (the pass end already held, or no Stay left, with nothing pending). A refusal changes nothing.
    pub fn stay(&mut self, now_frame: Frame) -> Result<StayAccepted, StayRefusal> {
        match self.state {
            ActiveState::PlayingBridge { .. } => Err(StayRefusal::InTransition),
            ActiveState::PlayingTheme {
                theme,
                pass_start_frame,
                loop_count,
                pending,
            } => {
                let pass_end_frame = pass_start_frame + self.pass_frames(theme);
                if let Some(p) = pending
                    && now_frame >= self.commit_frame(p)
                {
                    return Err(StayRefusal::TooLate);
                }
                if now_frame >= pass_end_frame {
                    return Err(StayRefusal::TooLate);
                }
                let left = self.stays_used < self.stay_limit;
                if pending.is_none() {
                    if self.held_boundary.is_some() {
                        return Err(StayRefusal::AlreadyHeld);
                    }
                    if !left {
                        return Err(StayRefusal::Spent);
                    }
                }
                self.state = ActiveState::PlayingTheme {
                    theme,
                    pass_start_frame,
                    loop_count,
                    pending: None,
                };
                if left && self.held_boundary.is_none() {
                    self.held_boundary = Some(pass_end_frame);
                    self.stays_used += 1;
                }
                Ok(StayAccepted {
                    theme,
                    cancelled: pending.map(|p| p.to),
                    held_boundary: self.held_boundary,
                })
            }
        }
    }

    /// Withdraws a Stay's held pass end before it is reached, and gives the Stay back. Returns the frame that
    /// was held. It does not bring back a transition that the Stay took back.
    pub fn withdraw_stay(&mut self, now_frame: Frame) -> Result<Frame, StayRefusal> {
        let Some(boundary) = self.held_boundary else {
            return Err(StayRefusal::NotHeld);
        };
        if now_frame >= boundary {
            return Err(StayRefusal::Committed);
        }
        self.held_boundary = None;
        self.stays_used = self.stays_used.saturating_sub(1);
        Ok(boundary)
    }

    /// Frames in one pass of `theme`.
    fn pass_frames(&self, theme: ThemeId) -> Frame {
        let spec = self.graph.theme(theme).expect("validated theme");
        spec.tempo_map.frame_at(spec.length_ticks)
    }

    /// The first frame of a pending transition's own audio. From here on it cannot be taken back. A transition
    /// whose bridge has been given to the host is committed whatever "now" is: a host may advance ahead of it.
    fn commit_frame(&self, p: PendingTransition) -> Frame {
        if p.announced {
            return 0;
        }
        match p.kind {
            TransitionKind::Bridge(bid) => {
                let bspec = self.graph.bridge(bid).expect("validated bridge");
                p.exit_frame
                    .saturating_sub(bspec.tempo_map.frame_at(bspec.pre_entry_ticks))
            }
            TransitionKind::Crossfade { .. } => p.exit_frame,
        }
    }

    /// Advances the director up to `horizon_frame` and appends any scheduled [`DirectorAction`]s to `out`.
    ///
    /// A bridge's start is given when the horizon reaches its first frame (its exit less its pickup), not its
    /// exit. So a host that advances one block at a time, and asks as of the frame it has advanced to, is
    /// never given an action for a frame before that block. The theme is left at the exit: until then it is
    /// the one playing.
    pub fn advance_to(&mut self, horizon_frame: Frame, out: &mut Vec<DirectorAction>) {
        out.append(&mut self.pending_actions);

        if !self.started {
            self.started = true;
            if let ActiveState::PlayingTheme { theme, .. } = self.state {
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(theme),
                    at_frame: 0,
                    source_offset_frames: 0,
                    fade_in_frames: 0,
                });
            }
        }

        loop {
            match self.state {
                ActiveState::PlayingTheme {
                    theme,
                    pass_start_frame,
                    loop_count,
                    pending,
                } => {
                    let (pass_len_frames, tail_frames) = {
                        let spec = self.graph.theme(theme).expect("validated theme");
                        (
                            spec.tempo_map.frame_at(spec.length_ticks),
                            spec.post_exit_tail_frames,
                        )
                    };
                    let pass_end_frame = pass_start_frame + pass_len_frames;

                    // A bridge with a pickup is announced when the horizon reaches its first frame.
                    if let Some(p) = pending
                        && !p.announced
                        && let TransitionKind::Bridge(bid) = p.kind
                    {
                        let first_frame = self.commit_frame(p);
                        if first_frame < p.exit_frame
                            && first_frame <= horizon_frame
                            && (first_frame < pass_end_frame || p.exit_frame <= pass_end_frame)
                        {
                            out.push(DirectorAction::StartSegment {
                                segment: SegmentRef::Bridge(bid),
                                at_frame: first_frame,
                                source_offset_frames: 0,
                                fade_in_frames: 0,
                            });
                            self.state = ActiveState::PlayingTheme {
                                theme,
                                pass_start_frame,
                                loop_count,
                                pending: Some(PendingTransition {
                                    announced: true,
                                    ..p
                                }),
                            };
                            continue;
                        }
                    }

                    // Check if a pending transition fires before or at pass_end_frame
                    if let Some(p) = pending
                        && p.exit_frame <= horizon_frame
                        && p.exit_frame <= pass_end_frame
                    {
                        self.execute_transition(theme, p, out);
                        continue;
                    }

                    // Check if current loop pass ends before horizon_frame
                    if pass_end_frame <= horizon_frame {
                        let next_loop_count = loop_count + 1;
                        // A pass end that a Stay holds: the theme starts again and the policy is not consulted.
                        let held = self.held_boundary == Some(pass_end_frame);
                        if held {
                            self.held_boundary = None;
                            self.held_passes += 1;
                        }
                        // The policy counts the theme's own passes: held passes are extra.
                        let own_loops = next_loop_count.saturating_sub(self.held_passes);
                        if pending.is_none()
                            && !held
                            && let Some(target) = self.pick_autonomous_target(theme, own_loops)
                        {
                            let edge = self.graph.edge(theme, target);
                            let kind = edge.map(|e| e.kind).unwrap_or(TransitionKind::Crossfade {
                                crossfade_frames: 2_048,
                            });
                            let pickup_frames = match kind {
                                TransitionKind::Bridge(bid) => self
                                    .graph
                                    .bridge(bid)
                                    .map(|b| b.tempo_map.frame_at(b.pre_entry_ticks))
                                    .unwrap_or(0),
                                TransitionKind::Crossfade { .. } => 0,
                            };
                            if pickup_frames == 0 {
                                self.execute_transition(
                                    theme,
                                    PendingTransition {
                                        to: target,
                                        exit_frame: pass_end_frame,
                                        kind,
                                        announced: false,
                                    },
                                    out,
                                );
                                continue;
                            }
                            // A bridge with pre-entry pickup cannot fire at `pass_end_frame` without
                            // emitting `StartSegment` in the past; schedule it for the next pass boundary.
                            let spec = self.graph.theme(theme).expect("validated theme");
                            let next_pass_end =
                                pass_end_frame + spec.tempo_map.frame_at(spec.length_ticks);
                            out.push(DirectorAction::StopSegment {
                                segment: SegmentRef::Theme(theme),
                                at_frame: pass_end_frame,
                                tail_frames,
                            });
                            out.push(DirectorAction::StartSegment {
                                segment: SegmentRef::Theme(theme),
                                at_frame: pass_end_frame,
                                source_offset_frames: 0,
                                fade_in_frames: 0,
                            });
                            self.state = ActiveState::PlayingTheme {
                                theme,
                                pass_start_frame: pass_end_frame,
                                loop_count: next_loop_count,
                                pending: Some(PendingTransition {
                                    to: target,
                                    exit_frame: next_pass_end,
                                    kind,
                                    announced: false,
                                }),
                            };
                            continue;
                        }

                        // Loop the same theme seamlessly
                        out.push(DirectorAction::StopSegment {
                            segment: SegmentRef::Theme(theme),
                            at_frame: pass_end_frame,
                            tail_frames,
                        });
                        out.push(DirectorAction::StartSegment {
                            segment: SegmentRef::Theme(theme),
                            at_frame: pass_end_frame,
                            source_offset_frames: 0,
                            fade_in_frames: 0,
                        });
                        self.state = ActiveState::PlayingTheme {
                            theme,
                            pass_start_frame: pass_end_frame,
                            loop_count: next_loop_count,
                            pending,
                        };
                        continue;
                    }
                    break;
                }
                ActiveState::PlayingBridge {
                    bridge,
                    to,
                    dest_start_frame,
                    ..
                } => {
                    if dest_start_frame <= horizon_frame {
                        let bspec = self.graph.bridge(bridge).expect("validated bridge");
                        out.push(DirectorAction::StopSegment {
                            segment: SegmentRef::Bridge(bridge),
                            at_frame: dest_start_frame,
                            tail_frames: bspec.post_exit_tail_frames,
                        });
                        out.push(DirectorAction::StartSegment {
                            segment: SegmentRef::Theme(to),
                            at_frame: dest_start_frame,
                            source_offset_frames: 0,
                            fade_in_frames: 0,
                        });
                        self.state = ActiveState::PlayingTheme {
                            theme: to,
                            pass_start_frame: dest_start_frame,
                            loop_count: 0,
                            pending: None,
                        };
                        continue;
                    }
                    break;
                }
            }
        }
    }

    fn execute_transition(
        &mut self,
        from: ThemeId,
        p: PendingTransition,
        out: &mut Vec<DirectorAction>,
    ) {
        // The theme is left: the next one is a new visit with its own Stays.
        self.stays_used = 0;
        self.held_boundary = None;
        self.held_passes = 0;
        let from_spec = self.graph.theme(from).expect("validated theme");
        match p.kind {
            TransitionKind::Crossfade { crossfade_frames } => {
                out.push(DirectorAction::StopSegment {
                    segment: SegmentRef::Theme(from),
                    at_frame: p.exit_frame,
                    tail_frames: crossfade_frames.max(from_spec.post_exit_tail_frames),
                });
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(p.to),
                    at_frame: p.exit_frame,
                    source_offset_frames: 0,
                    fade_in_frames: crossfade_frames,
                });
                self.state = ActiveState::PlayingTheme {
                    theme: p.to,
                    pass_start_frame: p.exit_frame,
                    loop_count: 0,
                    pending: None,
                };
            }
            TransitionKind::Bridge(bid) => {
                let bspec = self.graph.bridge(bid).expect("validated bridge");
                let pickup_frames = bspec.tempo_map.frame_at(bspec.pre_entry_ticks);
                let total_frames = bspec.tempo_map.frame_at(bspec.length_ticks);
                let bridge_start_frame = p.exit_frame.saturating_sub(pickup_frames);
                let dest_start_frame = bridge_start_frame + total_frames;

                out.push(DirectorAction::StopSegment {
                    segment: SegmentRef::Theme(from),
                    at_frame: p.exit_frame,
                    tail_frames: from_spec.post_exit_tail_frames,
                });
                if !p.announced {
                    out.push(DirectorAction::StartSegment {
                        segment: SegmentRef::Bridge(bid),
                        at_frame: bridge_start_frame,
                        source_offset_frames: 0,
                        fade_in_frames: 0,
                    });
                }
                self.state = ActiveState::PlayingBridge {
                    from,
                    bridge: bid,
                    to: p.to,
                    bridge_start_frame,
                    dest_start_frame,
                };
            }
        }
    }

    fn pick_autonomous_target(&mut self, theme: ThemeId, loop_count: u32) -> Option<ThemeId> {
        let spec = self.graph.theme(theme)?;
        let policy = spec.autonomous.as_ref()?;
        if policy.next.is_empty() || loop_count < policy.min_loops {
            return None;
        }
        // Deterministic xorshift64
        self.rng_state ^= self.rng_state << 13;
        self.rng_state ^= self.rng_state >> 7;
        self.rng_state ^= self.rng_state << 17;

        // If below max_loops, 50% chance to keep looping vs transition
        if loop_count < policy.max_loops && (self.rng_state & 1) == 0 {
            return None;
        }

        let total: u64 = policy.next.iter().map(|e| u64::from(e.weight)).sum();
        if total == 0 {
            return None;
        }
        let mut pick = (self.rng_state >> 1) % total;
        for edge in &policy.next {
            let w = u64::from(edge.weight);
            if pick < w {
                return Some(edge.to);
            }
            pick -= w;
        }
        Some(policy.next[0].to)
    }
}

/// The exit for a transition whose own audio starts `pickup_frames` before it: the first sync point the whole
/// pickup fits before, in this pass or in a later pass of the same theme. With immediate sync that is "now"
/// plus the pickup. With no pickup it is [`compute_exit_frame`], unchanged.
fn fitting_exit_frame(
    spec: &crate::ThemeSpec,
    pass_start_frame: Frame,
    now_frame: Frame,
    sync: SyncRule,
    pickup_frames: Frame,
) -> Frame {
    if pickup_frames == 0 {
        return compute_exit_frame(spec, pass_start_frame, now_frame, sync);
    }
    let earliest = now_frame.saturating_add(pickup_frames);
    if matches!(sync, SyncRule::Immediate) {
        return earliest;
    }
    let pass_frames = spec.tempo_map.frame_at(spec.length_ticks).max(1);
    let passes = (now_frame.saturating_sub(pass_start_frame) + pickup_frames) / pass_frames + 2;
    let mut base = pass_start_frame;
    for _ in 0..passes {
        let found = compute_exit_frame(spec, base, earliest.max(base), sync);
        if found >= earliest {
            return found;
        }
        base = base.saturating_add(pass_frames);
    }
    // Not reached: a pass that starts at or after `earliest` has a sync point at or after it.
    earliest.max(base)
}

fn compute_exit_frame(
    spec: &crate::ThemeSpec,
    pass_start_frame: Frame,
    now_frame: Frame,
    sync: SyncRule,
) -> Frame {
    let rel_frame = now_frame.saturating_sub(pass_start_frame);
    let pass_end_frame = pass_start_frame + spec.tempo_map.frame_at(spec.length_ticks);

    match sync {
        SyncRule::Immediate => now_frame,
        SyncRule::ThemeEnd => pass_end_frame,
        SyncRule::Grid(grid) => {
            let rel_tick = spec.tempo_map.tick_at_or_after(rel_frame);
            let next_tick = spec
                .tempo_map
                .next_grid(rel_tick.saturating_sub(1), grid)
                .min(spec.length_ticks);
            pass_start_frame + spec.tempo_map.frame_at(next_tick)
        }
        SyncRule::NextCue => {
            let rel_tick: Ticks = spec.tempo_map.tick_at_or_after(rel_frame);
            let cue_tick = spec
                .exit_cues
                .iter()
                .copied()
                .find(|&c| c >= rel_tick)
                .unwrap_or(spec.length_ticks);
            pass_start_frame + spec.tempo_map.frame_at(cue_tick)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use orrery_time::{Grid, MeterChange, PPQ, TempoChange, TempoMap};

    use super::*;
    use crate::{
        AutonomousEdge, AutonomousPolicy, BridgeSpec, ThemeSpec, TransitionEdge, TransitionGraph,
    };

    fn make_test_graph() -> TransitionGraph {
        let map = Arc::new(
            TempoMap::new(
                48_000,
                &[TempoChange::new(0, 120_000)],
                &[MeterChange::new(0, 4, 4)],
            )
            .unwrap(),
        );
        // 4 bars of 4/4 at 120 bpm = 16 quarter notes
        let four_bars = 16 * PPQ;
        let one_bar = 4 * PPQ;

        let theme_a = ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: four_bars,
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
        };
        let theme_b = ThemeSpec {
            id: ThemeId(2),
            tempo_map: map.clone(),
            length_ticks: four_bars,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        };
        let bridge_ab = BridgeSpec {
            id: BridgeId(10),
            tempo_map: map,
            length_ticks: one_bar,
            pre_entry_ticks: 0,
            post_exit_tail_frames: 12_000,
        };
        let edge_ab = TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            sync: None,
            kind: TransitionKind::Bridge(BridgeId(10)),
        };
        TransitionGraph::new(
            ThemeId(1),
            vec![theme_a, theme_b],
            vec![bridge_ab],
            vec![edge_ab],
            vec![],
        )
        .unwrap()
    }

    #[test]
    fn interactive_bar_quantized_bridge_transition() {
        let mut dir = Director::new(make_test_graph(), 42);
        let mut actions = Vec::new();
        // Advance first 24_000 frames (1 beat at 120 bpm = 24_000 frames)
        dir.advance_to(24_000, &mut actions);
        assert_eq!(actions.len(), 1);
        assert!(matches!(
            actions[0],
            DirectorAction::StartSegment {
                segment: SegmentRef::Theme(ThemeId(1)),
                at_frame: 0,
                fade_in_frames: 0,
                ..
            }
        ));

        // Request transition to Theme B at frame 24_000 (beat 2) -> should quantize exit to bar 2 = frame 96_000
        dir.request_transition(ThemeId(2), 24_000).unwrap();
        assert_eq!(dir.snapshot().pending_theme, Some(ThemeId(2)));

        actions.clear();
        // Advance past bridge (96_000 + 96_000 = 192_000)
        dir.advance_to(200_000, &mut actions);

        // Expect: Stop(A at 96_000), Start(Bridge 10 at 96_000), Stop(Bridge 10 at 192_000), Start(B at 192_000)
        assert_eq!(actions.len(), 4);
        assert!(matches!(
            actions[0],
            DirectorAction::StopSegment {
                segment: SegmentRef::Theme(ThemeId(1)),
                at_frame: 96_000,
                tail_frames: 24_000
            }
        ));
        assert!(matches!(
            actions[1],
            DirectorAction::StartSegment {
                segment: SegmentRef::Bridge(BridgeId(10)),
                at_frame: 96_000,
                fade_in_frames: 0,
                ..
            }
        ));
        assert!(matches!(
            actions[2],
            DirectorAction::StopSegment {
                segment: SegmentRef::Bridge(BridgeId(10)),
                at_frame: 192_000,
                tail_frames: 12_000
            }
        ));
        assert!(matches!(
            actions[3],
            DirectorAction::StartSegment {
                segment: SegmentRef::Theme(ThemeId(2)),
                at_frame: 192_000,
                fade_in_frames: 0,
                ..
            }
        ));
        assert_eq!(dir.snapshot().current_theme, ThemeId(2));
    }

    #[test]
    fn crossfade_transition_emits_matching_fade_in_frames() {
        let map = Arc::new(
            TempoMap::new(
                48_000,
                &[TempoChange::new(0, 120_000)],
                &[MeterChange::new(0, 4, 4)],
            )
            .unwrap(),
        );
        let four_bars = 16 * PPQ;
        let theme_a = ThemeSpec {
            id: ThemeId(1),
            tempo_map: map.clone(),
            length_ticks: four_bars,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        };
        let theme_b = ThemeSpec {
            id: ThemeId(2),
            tempo_map: map,
            length_ticks: four_bars,
            exit_cues: vec![],
            post_exit_tail_frames: 24_000,
            default_sync: SyncRule::Grid(Grid::Bar),
            autonomous: None,
        };
        let edge_ab = TransitionEdge {
            from: ThemeId(1),
            to: ThemeId(2),
            kind: TransitionKind::Crossfade {
                crossfade_frames: 4_096,
            },
            sync: Some(SyncRule::Immediate),
        };
        let graph = TransitionGraph::new(
            ThemeId(1),
            vec![theme_a, theme_b],
            vec![],
            vec![edge_ab],
            vec![],
        )
        .unwrap();
        let mut dir = Director::new(graph, 7);
        let mut actions = Vec::new();
        dir.advance_to(1_000, &mut actions);
        assert!(matches!(
            actions[0],
            DirectorAction::StartSegment {
                segment: SegmentRef::Theme(ThemeId(1)),
                at_frame: 0,
                fade_in_frames: 0,
                ..
            }
        ));
        actions.clear();
        dir.request_transition(ThemeId(2), 1_000).unwrap();
        dir.advance_to(2_000, &mut actions);
        assert!(actions.iter().any(|a| matches!(
            a,
            DirectorAction::StopSegment {
                segment: SegmentRef::Theme(ThemeId(1)),
                at_frame: 1_000,
                tail_frames,
            } if *tail_frames >= 4_096
        )));
        assert!(actions.iter().any(|a| matches!(
            a,
            DirectorAction::StartSegment {
                segment: SegmentRef::Theme(ThemeId(2)),
                at_frame: 1_000,
                source_offset_frames: 0,
                fade_in_frames: 4_096,
            }
        )));
    }

    #[test]
    fn autonomous_progression_fires_for_passive_listening() {
        let mut dir = Director::new(make_test_graph(), 7);
        let mut actions = Vec::new();
        // 4 bars at 120 bpm = 384_000 frames; bridge = 96_000 -> Theme B starts at 480_000
        dir.advance_to(500_000, &mut actions);
        assert_eq!(dir.snapshot().current_theme, ThemeId(2));
    }

    #[test]
    fn seeded_60_min_autonomous_soak_and_rapid_trigger_determinism() {
        // Build a 3-theme (A, B, C) cyclic graph with autonomous progression
        let map = Arc::new(
            TempoMap::new(
                48_000,
                &[TempoChange::new(0, 120_000)],
                &[MeterChange::new(0, 4, 4)],
            )
            .unwrap(),
        );
        let four_bars = 16 * PPQ;
        let make_cyclic_graph = || {
            let mut themes = Vec::new();
            for id in [1u32, 2, 3] {
                let next_a = if id == 3 { 1 } else { id + 1 };
                let next_b = if id == 1 { 3 } else { id - 1 };
                themes.push(ThemeSpec {
                    id: ThemeId(id),
                    tempo_map: map.clone(),
                    length_ticks: four_bars,
                    exit_cues: vec![],
                    post_exit_tail_frames: 12_000,
                    default_sync: SyncRule::Grid(Grid::Bar),
                    autonomous: Some(AutonomousPolicy {
                        min_loops: 1,
                        max_loops: 3,
                        next: vec![
                            AutonomousEdge {
                                to: ThemeId(next_a),
                                weight: 2,
                            },
                            AutonomousEdge {
                                to: ThemeId(next_b),
                                weight: 1,
                            },
                        ],
                    }),
                });
            }
            let mut edges = Vec::new();
            for from in [1u32, 2, 3] {
                for to in [1u32, 2, 3] {
                    if from != to {
                        edges.push(TransitionEdge {
                            from: ThemeId(from),
                            to: ThemeId(to),
                            sync: Some(SyncRule::Grid(Grid::Bar)),
                            kind: TransitionKind::Crossfade {
                                crossfade_frames: 24_000,
                            },
                        });
                    }
                }
            }
            TransitionGraph::new(ThemeId(1), themes, vec![], edges, vec![]).unwrap()
        };

        // 1. 60-minute autonomous soak (172,800,000 frames @ 48 kHz) across two step horizons
        let soak_frames = 60 * 60 * 48_000u64;
        let run_soak = |step: u64| -> (Vec<DirectorAction>, ThemeId) {
            let mut dir = Director::new(make_cyclic_graph(), 0x5EED_CAFE);
            let mut all = Vec::new();
            let mut scratch = Vec::new();
            let mut h = 0u64;
            while h < soak_frames {
                h = (h + step).min(soak_frames);
                scratch.clear();
                dir.advance_to(h, &mut scratch);
                all.append(&mut scratch);
            }
            (all, dir.snapshot().current_theme)
        };

        let (actions_a, end_a) = run_soak(48_000); // 1-second hops
        let (actions_b, end_b) = run_soak(192_000); // 4-second hops
        assert_eq!(end_a, end_b);
        assert_eq!(actions_a, actions_b);
        assert!(actions_a.len() > 100);

        // Verify all 3 themes were visited during the 60-minute autonomous soak
        let visited_1 = actions_a.iter().any(|a| {
            matches!(
                a,
                DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(ThemeId(1)),
                    ..
                }
            )
        });
        let visited_2 = actions_a.iter().any(|a| {
            matches!(
                a,
                DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(ThemeId(2)),
                    ..
                }
            )
        });
        let visited_3 = actions_a.iter().any(|a| {
            matches!(
                a,
                DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(ThemeId(3)),
                    ..
                }
            )
        });
        assert!(visited_1 && visited_2 && visited_3);

        // 2. Rapid-fire interactive trigger override before sync boundary
        let mut dir = Director::new(make_cyclic_graph(), 1);
        let mut actions = Vec::new();
        dir.advance_to(1_000, &mut actions);
        dir.request_transition(ThemeId(2), 10_000).unwrap();
        dir.request_transition(ThemeId(3), 20_000).unwrap();
        actions.clear();
        dir.advance_to(100_000, &mut actions);
        assert_eq!(dir.snapshot().current_theme, ThemeId(3));
    }
}
