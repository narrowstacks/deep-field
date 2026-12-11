//! How one look gives way to the next when the schedule switches (drawn by `transitionFragment`).
//! The Mac's TransitionStyle (DeepFieldKit/Schedule/Schedule.swift) takes its titles, help and
//! shader index from here through the catalog.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionStyle {
    Dissolve,
    Crossfade,
    Pan,
    DriftAway,
    Warp,
    BlackHole,
    Random,
}

impl TransitionStyle {
    pub const ALL: [TransitionStyle; 7] = [
        TransitionStyle::Dissolve, TransitionStyle::Crossfade, TransitionStyle::Pan, TransitionStyle::DriftAway,
        TransitionStyle::Warp, TransitionStyle::BlackHole, TransitionStyle::Random,
    ];

    /// The styles Random picks from.
    pub const CONCRETE: [TransitionStyle; 6] = [
        TransitionStyle::Dissolve, TransitionStyle::Crossfade, TransitionStyle::Pan, TransitionStyle::DriftAway,
        TransitionStyle::Warp, TransitionStyle::BlackHole,
    ];

    pub fn raw(self) -> &'static str {
        match self {
            TransitionStyle::Dissolve => "dissolve",
            TransitionStyle::Crossfade => "crossfade",
            TransitionStyle::Pan => "pan",
            TransitionStyle::DriftAway => "driftAway",
            TransitionStyle::Warp => "warp",
            TransitionStyle::BlackHole => "blackHole",
            TransitionStyle::Random => "random",
        }
    }

    pub fn from_raw(s: &str) -> Option<TransitionStyle> {
        Self::ALL.into_iter().find(|t| t.raw().eq_ignore_ascii_case(s))
    }

    pub fn title(self) -> &'static str {
        crate::text::text(&format!("transition-{}", self.raw()))
    }

    pub fn help(self) -> &'static str {
        crate::text::text(&format!("transition-{}.help", self.raw()))
    }

    /// Random becomes one of the others, picked when a transition starts.
    pub fn resolved(self) -> TransitionStyle {
        if self != TransitionStyle::Random {
            return self;
        }
        // the OS's randomness, not the clock: clock nanoseconds come in steps of 1000 on macOS and
        // 100 on Windows, so taking them modulo 6 would only ever reach some of the styles
        let mut b = [0u8; 4];
        if getrandom::getrandom(&mut b).is_err() {
            return TransitionStyle::Dissolve;
        }
        Self::CONCRETE[u32::from_le_bytes(b) as usize % Self::CONCRETE.len()]
    }

    /// Which effect `transitionFragment` draws: the place among the concrete styles.
    pub fn shader_index(self) -> f32 {
        Self::CONCRETE.iter().position(|&t| t == self).unwrap_or(0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_reaches_every_style() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..600 {
            let t = TransitionStyle::Random.resolved();
            assert_ne!(t, TransitionStyle::Random);
            seen.insert(t);
        }
        assert_eq!(seen.len(), TransitionStyle::CONCRETE.len(), "Random only picked {seen:?}");
    }
}
