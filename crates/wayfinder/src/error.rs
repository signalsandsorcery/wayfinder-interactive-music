use core::fmt;

/// Errors returned while building or validating a [`crate::TransitionGraph`] or driving a [`crate::Director`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WayfinderError {
    /// No themes were provided in the graph.
    EmptyGraph,
    /// A theme ID appeared more than once.
    DuplicateTheme(crate::ThemeId),
    /// A bridge ID appeared more than once.
    DuplicateBridge(crate::BridgeId),
    /// A transition or autonomous edge references an unknown theme.
    UnknownTheme(crate::ThemeId),
    /// A transition edge references an unknown bridge.
    UnknownBridge(crate::BridgeId),
    /// A theme has zero or negative musical length.
    InvalidThemeLength(crate::ThemeId),
    /// A bridge has zero or negative musical length, or its pickup exceeds its length.
    InvalidBridgeLength(crate::BridgeId),
    /// A macro ID is invalid or out of bounds.
    InvalidMacroValue {
        /// The macro identifier.
        id: crate::MacroId,
    },
    /// An autonomous edge has zero total weight across outgoing edges.
    ZeroAutonomousWeight(crate::ThemeId),
    /// The director could not take a request now. Nothing was queued: ask again later.
    NotTaken(crate::RequestRefusal),
    /// A place of a [`crate::PlaceGraph`] could never play right.
    InvalidPlace {
        /// The place.
        id: crate::ThemeId,
        /// Why, in words.
        reason: &'static str,
    },
    /// A join of a [`crate::PlaceGraph`] could never play right. [`crate::ThemeId::END`] stands for silence:
    /// the entrance comes from it and an exit goes to it.
    InvalidJoin {
        /// The place it leaves.
        from: crate::ThemeId,
        /// The place it enters.
        to: crate::ThemeId,
        /// Why, in words.
        reason: &'static str,
    },
    /// A serialized director checkpoint could not be decoded or does not match the graph.
    InvalidState(&'static str),
}

impl fmt::Display for WayfinderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WayfinderError::EmptyGraph => write!(f, "transition graph has no themes"),
            WayfinderError::DuplicateTheme(id) => write!(f, "duplicate theme id {}", id.0),
            WayfinderError::DuplicateBridge(id) => write!(f, "duplicate bridge id {}", id.0),
            WayfinderError::UnknownTheme(id) => write!(f, "unknown theme id {}", id.0),
            WayfinderError::UnknownBridge(id) => write!(f, "unknown bridge id {}", id.0),
            WayfinderError::InvalidThemeLength(id) => {
                write!(f, "theme {} must have positive tick length", id.0)
            }
            WayfinderError::InvalidBridgeLength(id) => {
                write!(f, "bridge {} has invalid length or pickup", id.0)
            }
            WayfinderError::InvalidMacroValue { id } => {
                write!(f, "macro {} value must be finite in 0.0..=1.0", id.0)
            }
            WayfinderError::ZeroAutonomousWeight(id) => {
                write!(
                    f,
                    "theme {} has autonomous edges with zero total weight",
                    id.0
                )
            }
            WayfinderError::NotTaken(why) => write!(f, "the request was not taken: {why}"),
            WayfinderError::InvalidPlace { id, reason } => write!(f, "place {}: {reason}", id.0),
            WayfinderError::InvalidJoin { from, to, reason } => {
                write!(f, "join {} to {}: {reason}", from.0, to.0)
            }
            WayfinderError::InvalidState(reason) => write!(f, "invalid director state: {reason}"),
        }
    }
}

impl core::error::Error for WayfinderError {}
