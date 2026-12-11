//! The system's reduce motion setting (Accessibility > Display > Reduce motion on a Mac, Animation
//! effects off on Windows) and what the wallpaper does about it, worked out here once for both
//! apps: each app reads the system's setting and hands it in, `effective` decides, and the app
//! applies the answer where it already keeps its clock, its pause and its transitions.

use crate::config::{Frequency, ReduceMotion, WallpaperConfig};
use crate::transition::TransitionStyle;

/// Scene seconds per real second while calmed. At a quarter speed the large moving areas (a
/// disk's flow, a galaxy's turn, drifting storms) read as a slow drift rather than motion, yet
/// the scene still visibly lives, which a still can't show.
pub const CALM_RATE: f64 = 0.25;

/// The event settings Calm leaves on: the sky's comets only drift slowly across it, with no flash.
const KEPT_EVENTS: [&str; 1] = ["comets"];

/// What the wallpaper does now about reduced motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Sudden brightenings (supernovae, flares, lightning, outbursts), twinkles and the sky's
    /// blinking pulsars are off (`calmed`), and schedule transitions dissolve.
    pub calm: bool,
    /// Hold one frame, as a paused wallpaper does (which also saves the power of drawing).
    pub still: bool,
    /// Scene seconds per real second (`MotionClock`).
    pub rate: f64,
}

impl Default for Motion {
    fn default() -> Self {
        Motion::FULL
    }
}

impl Motion {
    /// Reduced motion off, or ignored.
    pub const FULL: Motion = Motion { calm: false, still: false, rate: 1.0 };

    /// The adjustments for config `c` while the system's reduce motion setting is
    /// `system_reduce_motion`. A still is calmed too, so the frame it holds (and any change shown
    /// on it) has no flash caught mid-burst.
    pub fn effective(c: &WallpaperConfig, system_reduce_motion: bool) -> Motion {
        if !system_reduce_motion {
            return Motion::FULL;
        }
        match c.reduce_motion {
            ReduceMotion::Ignore => Motion::FULL,
            ReduceMotion::Calm => Motion { calm: true, still: false, rate: CALM_RATE },
            ReduceMotion::Still => Motion { calm: true, still: true, rate: CALM_RATE },
        }
    }

    /// Whether anything is changed, for the Customize window's note.
    pub fn in_effect(self) -> bool {
        self != Motion::FULL
    }

    /// The style a schedule transition plays: calmed, one that moves the picture (a pan, a warp,
    /// a fall into a black hole) becomes a dissolve, which only swaps cells in place. Random is
    /// resolved first, so it can't pick a moving one.
    pub fn transition_style(self, style: TransitionStyle) -> TransitionStyle {
        let style = style.resolved();
        if !self.calm {
            return style;
        }
        match style {
            TransitionStyle::Dissolve | TransitionStyle::Crossfade => style,
            _ => TransitionStyle::Dissolve,
        }
    }

    /// A transition of `seconds` real seconds on the slowed scene clock, so a calmed one still
    /// takes the time the schedule asks for.
    pub fn transition_seconds(self, seconds: f64) -> f64 {
        seconds * self.rate
    }
}

/// `c` with the events that brighten suddenly, the twinkles and the blinking pulsars off. Every
/// event frequency but the sky's comets goes off: each scene's events are brightenings (flares,
/// outbursts, ejections, lightning), and its own switch turns all of them off together.
pub fn calmed(c: &WallpaperConfig) -> WallpaperConfig {
    let mut c = c.clone();
    for (name, f) in c.fields_of::<Frequency>() {
        if !KEPT_EVENTS.contains(&name) {
            *f = Frequency::Off;
        }
    }
    c.pulsars = false;
    c
}

/// The scene's clock as a function of real seconds, at a rate that can change without a jump:
/// the scene carries on from where it is at the new rate. Until the rate first changes it reads
/// the real seconds exactly, so a wallpaper that never calms draws what it always did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionClock {
    real: f64,
    scene: f64,
    rate: f64,
}

impl Default for MotionClock {
    fn default() -> Self {
        MotionClock { real: 0.0, scene: 0.0, rate: 1.0 }
    }
}

impl MotionClock {
    /// The scene's seconds at `real` seconds (no earlier than the last rate change).
    pub fn at(&self, real: f64) -> f64 {
        self.scene + (real - self.real) * self.rate
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Runs at `rate` from `real` seconds on.
    pub fn set_rate(&mut self, real: f64, rate: f64) {
        if rate != self.rate && rate.is_finite() && rate >= 0.0 {
            self.scene = self.at(real);
            self.real = real;
            self.rate = rate;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SceneKind;

    fn with(mode: ReduceMotion) -> WallpaperConfig {
        WallpaperConfig { reduce_motion: mode, ..WallpaperConfig::default() }
    }

    #[test]
    fn nothing_changes_while_the_system_setting_is_off_or_ignored() {
        for mode in ReduceMotion::ALL {
            assert_eq!(Motion::effective(&with(*mode), false), Motion::FULL);
        }
        assert_eq!(Motion::effective(&with(ReduceMotion::Ignore), true), Motion::FULL);
        assert!(!Motion::FULL.in_effect());
        assert_eq!(WallpaperConfig::default().reduce_motion, ReduceMotion::Calm);
    }

    #[test]
    fn calm_slows_and_still_holds() {
        let calm = Motion::effective(&with(ReduceMotion::Calm), true);
        assert_eq!(calm, Motion { calm: true, still: false, rate: CALM_RATE });
        let still = Motion::effective(&with(ReduceMotion::Still), true);
        assert!(still.still && still.calm && still.in_effect());
    }

    #[test]
    fn calmed_turns_off_flashes_and_twinkles_but_keeps_the_comets_and_the_look() {
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::StellarSurface);
        let calm = calmed(&c);
        assert_eq!(calm.twinkles, Frequency::Off);
        assert_eq!(calm.supernovae, Frequency::Off);
        assert_eq!(calm.star_flares, Frequency::Off);
        assert_eq!(calm.gas_lightning, Frequency::Off);
        assert_eq!(calm.aurora_lightning, Frequency::Off);
        assert_eq!(calm.quasar_events, Frequency::Off);
        assert_eq!(calm.wormhole_events, Frequency::Off);
        assert!(!calm.pulsars);
        assert_eq!(calm.comets, c.comets);
        // nothing but the event settings changes
        let (a, b) = (serde_json::to_value(&c).unwrap(), serde_json::to_value(&calm).unwrap());
        for (key, v) in a.as_object().unwrap() {
            let event = key == "pulsars" || key.ends_with("Events") || key.ends_with("Lightning")
                || ["twinkles", "supernovae", "starFlares"].contains(&key.as_str());
            assert!(event || b[key.as_str()] == *v, "{key} changed");
        }
    }

    #[test]
    fn calm_transitions_dissolve_in_the_time_asked() {
        let calm = Motion::effective(&with(ReduceMotion::Calm), true);
        for style in TransitionStyle::ALL {
            let s = calm.transition_style(style);
            assert!(matches!(s, TransitionStyle::Dissolve | TransitionStyle::Crossfade), "{style:?} became {s:?}");
        }
        assert_eq!(calm.transition_style(TransitionStyle::Crossfade), TransitionStyle::Crossfade);
        assert_eq!(Motion::FULL.transition_style(TransitionStyle::Warp), TransitionStyle::Warp);
        assert_ne!(Motion::FULL.transition_style(TransitionStyle::Random), TransitionStyle::Random);
        // 8 s of real time pass in 2 s of the quarter-speed clock
        assert_eq!(calm.transition_seconds(8.0), 2.0);
        assert_eq!(Motion::FULL.transition_seconds(8.0), 8.0);
    }

    #[test]
    fn the_clock_reads_real_time_until_slowed_and_never_jumps() {
        let mut k = MotionClock::default();
        for t in [0.0, 1.5, 12345.678, 9.7e7] {
            assert_eq!(k.at(t), t);
        }
        k.set_rate(100.0, CALM_RATE);
        assert_eq!(k.at(100.0), 100.0);
        assert_eq!(k.at(108.0), 102.0);
        k.set_rate(108.0, 1.0);
        assert_eq!(k.at(108.0), 102.0);
        assert_eq!(k.at(110.0), 104.0);
        // setting the same rate again changes nothing; nonsense rates are refused
        let before = k;
        k.set_rate(200.0, 1.0);
        k.set_rate(200.0, f64::NAN);
        k.set_rate(200.0, -1.0);
        assert_eq!(k, before);
    }
}
