use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use orrery_time::{Frame, Grid, TempoMap, Ticks};

use crate::WayfinderError;

/// Identifies a musical theme (e.g. A, B, C).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThemeId(pub u32);

impl ThemeId {
    /// The end of the song as a destination: [`crate::JoinDirector::finish`] requests it. Never a theme or a place.
    pub const END: ThemeId = ThemeId(u32::MAX);
}

/// Identifies a generated or composed transition bridge (e.g. `A -> B`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BridgeId(pub u32);

/// Identifies a continuous macro parameter (RTPC, e.g. `intensity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MacroId(pub u32);

/// Identifies which audio/MIDI segment is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SegmentRef {
    /// A looping or finite theme.
    Theme(ThemeId),
    /// A transition bridge between two themes.
    Bridge(BridgeId),
}

/// When a pending transition is allowed to exit the current theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SyncRule {
    /// Cut or crossfade at the next block boundary (sample-accurate immediate).
    Immediate,
    /// Quantize exit to an Orrery grid (`Beat`, `Bar`, `Bars(n)`).
    Grid(Grid),
    /// Exit only at the end of the theme's loop/phrase length.
    ThemeEnd,
    /// Exit at the next explicit cue tick strictly after the trigger (falls back to `ThemeEnd`).
    NextCue,
}

/// How audio moves from source theme to destination theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransitionKind {
    /// Play a dedicated transition bridge segment before entering the destination theme on its downbeat.
    Bridge(BridgeId),
    /// Crossfade directly over `crossfade_frames` without a bridge segment.
    Crossfade {
        /// Duration of the equal-power or linear crossfade in output frames.
        crossfade_frames: Frame,
    },
}

/// Weighted outgoing edge for autonomous progression (passive listening).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutonomousEdge {
    /// Destination theme.
    pub to: ThemeId,
    /// Relative probability weight (must be > 0 for at least one edge when policy is active).
    pub weight: u32,
}

/// Autonomous progression policy for a theme when no user/game trigger arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutonomousPolicy {
    /// Minimum whole theme loops before an autonomous transition can fire.
    pub min_loops: u32,
    /// Maximum whole theme loops before an autonomous transition is forced (if edges exist).
    pub max_loops: u32,
    /// Weighted candidate destination themes.
    pub next: Vec<AutonomousEdge>,
}

/// A musical theme in the nonlinear graph.
#[derive(Clone, Debug)]
pub struct ThemeSpec {
    /// Unique theme identifier.
    pub id: ThemeId,
    /// Tempo and meter map for this theme.
    pub tempo_map: Arc<TempoMap>,
    /// Musical length of one full pass/loop of the theme, in ticks.
    pub length_ticks: Ticks,
    /// Optional explicit exit cue ticks inside `0..length_ticks` (sorted).
    pub exit_cues: Vec<Ticks>,
    /// Post-exit decay tail (reverb/cymbal decay) allowed to ring out after exit, in frames.
    pub post_exit_tail_frames: Frame,
    /// Default sync rule when transitioning out of this theme.
    pub default_sync: SyncRule,
    /// Optional autonomous progression policy for passive listening.
    pub autonomous: Option<AutonomousPolicy>,
}

/// A transition bridge segment connecting two themes.
#[derive(Clone, Debug)]
pub struct BridgeSpec {
    /// Unique bridge identifier.
    pub id: BridgeId,
    /// Tempo and meter map for the bridge.
    pub tempo_map: Arc<TempoMap>,
    /// Total musical length of the bridge in ticks (from pickup start to destination downbeat).
    pub length_ticks: Ticks,
    /// Pre-entry pickup ticks before the sync exit point (e.g., a 1-beat riser starting before the bar line).
    pub pre_entry_ticks: Ticks,
    /// Post-exit tail frames ringing out over the start of the destination theme.
    pub post_exit_tail_frames: Frame,
}

/// Directed edge in the $N \times N$ transition matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransitionEdge {
    /// Source theme.
    pub from: ThemeId,
    /// Destination theme.
    pub to: ThemeId,
    /// Override sync rule for this specific pair (`None` uses source theme's `default_sync`).
    pub sync: Option<SyncRule>,
    /// Transition mechanism (dedicated bridge or crossfade).
    pub kind: TransitionKind,
}

/// Maps a continuous macro parameter to a target stem/bus gain or DSP parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacroTarget {
    /// Macro parameter ID.
    pub macro_id: MacroId,
    /// Target stem/node identifier (app-defined).
    pub target_node: u32,
    /// Target parameter index on that node.
    pub param_index: u32,
    /// Output value when macro is `0.0`.
    pub min_value: f32,
    /// Output value when macro is `1.0`.
    pub max_value: f32,
}

/// Validated nonlinear music graph: themes, bridges, $N \times N$ transitions, and macros.
#[derive(Clone, Debug)]
pub struct TransitionGraph {
    initial: ThemeId,
    themes: BTreeMap<ThemeId, ThemeSpec>,
    bridges: BTreeMap<BridgeId, BridgeSpec>,
    edges: BTreeMap<(ThemeId, ThemeId), TransitionEdge>,
    macros: Vec<MacroTarget>,
}

impl TransitionGraph {
    /// Builds and validates a transition graph.
    pub fn new(
        initial: ThemeId,
        themes: Vec<ThemeSpec>,
        bridges: Vec<BridgeSpec>,
        edges: Vec<TransitionEdge>,
        macros: Vec<MacroTarget>,
    ) -> Result<Self, WayfinderError> {
        if themes.is_empty() {
            return Err(WayfinderError::EmptyGraph);
        }

        let mut theme_map = BTreeMap::new();
        for mut t in themes {
            if t.length_ticks <= 0 {
                return Err(WayfinderError::InvalidThemeLength(t.id));
            }
            t.exit_cues.sort_unstable();
            t.exit_cues.dedup();
            if theme_map.insert(t.id, t.clone()).is_some() {
                return Err(WayfinderError::DuplicateTheme(t.id));
            }
        }

        if !theme_map.contains_key(&initial) {
            return Err(WayfinderError::UnknownTheme(initial));
        }

        let mut bridge_map = BTreeMap::new();
        for b in bridges {
            let bid = b.id;
            if b.length_ticks <= 0 || b.pre_entry_ticks < 0 || b.pre_entry_ticks > b.length_ticks {
                return Err(WayfinderError::InvalidBridgeLength(bid));
            }
            if bridge_map.insert(bid, b).is_some() {
                return Err(WayfinderError::DuplicateBridge(bid));
            }
        }

        for t in theme_map.values() {
            if let Some(auto) = &t.autonomous
                && !auto.next.is_empty()
            {
                let sum: u64 = auto.next.iter().map(|e| u64::from(e.weight)).sum();
                if sum == 0 {
                    return Err(WayfinderError::ZeroAutonomousWeight(t.id));
                }
                for e in &auto.next {
                    if !theme_map.contains_key(&e.to) {
                        return Err(WayfinderError::UnknownTheme(e.to));
                    }
                }
            }
        }

        let mut edge_map = BTreeMap::new();
        for e in edges {
            if !theme_map.contains_key(&e.from) {
                return Err(WayfinderError::UnknownTheme(e.from));
            }
            if !theme_map.contains_key(&e.to) {
                return Err(WayfinderError::UnknownTheme(e.to));
            }
            if let TransitionKind::Bridge(bid) = e.kind
                && !bridge_map.contains_key(&bid)
            {
                return Err(WayfinderError::UnknownBridge(bid));
            }
            edge_map.insert((e.from, e.to), e);
        }

        Ok(Self {
            initial,
            themes: theme_map,
            bridges: bridge_map,
            edges: edge_map,
            macros,
        })
    }

    /// Initial theme ID.
    pub fn initial_theme(&self) -> ThemeId {
        self.initial
    }

    /// Looks up a theme.
    pub fn theme(&self, id: ThemeId) -> Option<&ThemeSpec> {
        self.themes.get(&id)
    }

    /// Looks up a bridge.
    pub fn bridge(&self, id: BridgeId) -> Option<&BridgeSpec> {
        self.bridges.get(&id)
    }

    /// Looks up a directed transition edge.
    pub fn edge(&self, from: ThemeId, to: ThemeId) -> Option<&TransitionEdge> {
        self.edges.get(&(from, to))
    }

    /// Returns all destination theme IDs and bridge IDs reachable in 1 hop from `from`.
    ///
    /// Used by `Scriptorium` (`scriptorium-cache`) to pin "hot-head" buffers in L1 RAM.
    pub fn reachable_from(&self, from: ThemeId) -> Vec<SegmentRef> {
        let mut out = Vec::new();
        for ((src, dst), edge) in &self.edges {
            if *src == from {
                if let TransitionKind::Bridge(bid) = edge.kind {
                    out.push(SegmentRef::Bridge(bid));
                }
                out.push(SegmentRef::Theme(*dst));
            }
        }
        out
    }

    /// Returns macro targets.
    pub fn macros(&self) -> &[MacroTarget] {
        &self.macros
    }
}
