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
}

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
}

/// Deterministic interactive & autonomous music director.
pub struct Director {
    graph: TransitionGraph,
    state: ActiveState,
    started: bool,
    rng_state: u64,
    pending_actions: Vec<DirectorAction>,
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
        }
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
            },
            ActiveState::PlayingBridge { bridge, to, .. } => DirectorSnapshot {
                active: SegmentRef::Bridge(bridge),
                current_theme: to,
                pending_theme: None,
                loop_count: 0,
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
            let spec = self.graph.theme(theme).expect("validated theme");
            let edge = self.graph.edge(theme, target);
            let sync = edge.and_then(|e| e.sync).unwrap_or(spec.default_sync);
            let kind = edge
                .map(|e| e.kind)
                .unwrap_or(TransitionKind::Crossfade { crossfade_frames: 2_048 });

            let exit_frame = compute_exit_frame(spec, pass_start_frame, now_frame, sync);
            *pending = Some(PendingTransition {
                to: target,
                exit_frame,
                kind,
            });
        }
        Ok(())
    }

    /// Advances the director up to `horizon_frame` and appends any scheduled [`DirectorAction`]s to `out`.
    pub fn advance_to(&mut self, horizon_frame: Frame, out: &mut Vec<DirectorAction>) {
        out.append(&mut self.pending_actions);

        if !self.started {
            self.started = true;
            if let ActiveState::PlayingTheme { theme, .. } = self.state {
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Theme(theme),
                    at_frame: 0,
                    source_offset_frames: 0,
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
                        if pending.is_none()
                            && let Some(target) = self.pick_autonomous_target(theme, next_loop_count)
                        {
                            let edge = self.graph.edge(theme, target);
                            let kind = edge.map(|e| e.kind).unwrap_or(
                                TransitionKind::Crossfade { crossfade_frames: 2_048 },
                            );
                            self.execute_transition(
                                theme,
                                PendingTransition {
                                    to: target,
                                    exit_frame: pass_end_frame,
                                    kind,
                                },
                                out,
                            );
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
                out.push(DirectorAction::StartSegment {
                    segment: SegmentRef::Bridge(bid),
                    at_frame: bridge_start_frame,
                    source_offset_frames: 0,
                });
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

    use orrery_time::{Grid, MeterChange, TempoChange, TempoMap, PPQ};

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
                ..
            }
        ));
        assert_eq!(dir.snapshot().current_theme, ThemeId(2));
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
