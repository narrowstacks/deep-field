//! The words and named choices the settings windows show, written once for both apps: option
//! titles, scene blurbs and notes, the black hole merger's detections, and (from their own
//! modules) the eclipse air presets, welcome tweaks, transition styles and sliders. Each app lays them out
//! in its own views; the Mac reads `json()` once through the C interface.

use serde_json::{json, Map, Value};

use crate::config::*;
use crate::scenes::eclipse::EclipseAirPreset;
use crate::schedule::Mode;
use crate::sliders;
use crate::transition::TransitionStyle;
use crate::tweaks;

impl StarType {
    pub fn title(self) -> &'static str {
        match self {
            StarType::RedDwarf => "Red dwarf",
            StarType::OrangeDwarf => "Orange dwarf",
            StarType::Yellow => "Yellow (Sun-like)",
            StarType::White => "White star",
            StarType::BlueGiant => "Blue giant",
            StarType::RedGiant => "Red giant",
            StarType::WhiteDwarf => "White dwarf",
            StarType::NeutronStar => "Neutron star",
        }
    }
}

impl Frequency {
    pub fn title(self) -> &'static str {
        match self {
            Frequency::Off => "Off",
            Frequency::Rare => "Rare",
            Frequency::Normal => "Normal",
            Frequency::Often => "Often",
        }
    }
}

impl GalaxyType {
    pub fn title(self) -> &'static str {
        match self {
            GalaxyType::Spiral => "Spiral",
            GalaxyType::Barred => "Barred spiral",
            GalaxyType::Elliptical => "Elliptical",
            GalaxyType::Irregular => "Irregular",
            GalaxyType::Ring => "Ring",
        }
    }
}

impl NebulaType {
    pub fn title(self) -> &'static str {
        match self {
            NebulaType::Emission => "Emission cloud",
            NebulaType::Planetary => "Planetary nebula",
            NebulaType::Remnant => "Supernova remnant",
            NebulaType::Pillars => "Pillars",
            NebulaType::Dark => "Dark nebula",
        }
    }
}

impl RingStyle {
    pub fn title(self) -> &'static str {
        match self {
            RingStyle::Classic => "Classic",
            RingStyle::Broad => "Broad",
            RingStyle::Narrow => "Narrow ringlets",
            RingStyle::NoRings => "None",
        }
    }
}

impl ProtoDiskLook {
    pub fn title(self) -> &'static str {
        match self {
            ProtoDiskLook::Scattered => "Scattered light",
            ProtoDiskLook::Blend => "Both",
            ProtoDiskLook::Alma => "ALMA glow",
        }
    }
}

impl EclipseMotion {
    pub fn title(self) -> &'static str {
        match self {
            EclipseMotion::Cycle => "Full cycle",
            EclipseMotion::Hold => "Hold at totality",
        }
    }
}

impl EclipseWorld {
    pub fn title(self) -> &'static str {
        match self {
            EclipseWorld::Rock => "Gray rock",
            EclipseWorld::Ice => "Ice",
            EclipseWorld::Desert => "Rust desert",
            EclipseWorld::Basalt => "Volcanic basalt",
        }
    }
}

impl EclipseSkyBody {
    pub fn title(self) -> &'static str {
        match self {
            EclipseSkyBody::TealGiant => "Teal gas giant",
            EclipseSkyBody::BandedGiant => "Banded gas giant",
            EclipseSkyBody::RingedGiant => "Ringed giant",
            EclipseSkyBody::IceGiant => "Ice giant",
            EclipseSkyBody::RockyMoon => "Cratered moon",
            EclipseSkyBody::NoBody => "None",
        }
    }
}

impl BlackHoleMergerModel {
    pub fn title(self) -> &'static str {
        match self {
            BlackHoleMergerModel::Stellar => "Stellar",
            BlackHoleMergerModel::AgnDisk => "Stellar, in a quasar's disk",
            BlackHoleMergerModel::Intermediate => "Intermediate, in a cluster",
            BlackHoleMergerModel::Supermassive => "Supermassive, with a gas disk",
        }
    }
}

impl TdeDiskColors {
    pub fn title(self) -> &'static str {
        match self {
            TdeDiskColors::Palette => "Custom",
            TdeDiskColors::Fiery => "Fiery",
            TdeDiskColors::BlueWhite => "Blue-white",
        }
    }
}

impl PulsarBeams {
    pub fn title(self) -> &'static str {
        match self {
            PulsarBeams::Both => "Both poles",
            PulsarBeams::Top => "Top only",
            PulsarBeams::Bottom => "Bottom only",
            PulsarBeams::NoBeams => "None",
        }
    }
}

impl PulsarFieldStyle {
    pub fn title(self) -> &'static str {
        match self {
            PulsarFieldStyle::Lines => "Field lines",
            PulsarFieldStyle::Magnetar => "Magnetar lobes",
        }
    }
}

impl SceneKind {
    /// One line under the scene's name.
    pub fn blurb(self) -> &'static str {
        use SceneKind::*;
        match self {
            BlackHole => "A lensed accretion disk and photon ring. Planets bend as they pass behind.",
            TidalDisruption => "A star stretched by tides feeds a stream of gas into the disk.",
            Wormhole => "A wormhole showing another sky through its throat, with ours bent around the rim.",
            Binary => "Two stars in orbit, with eclipses and planets lit by both.",
            Trinary => "A close pair of stars and a distant third.",
            Galaxy => "A rotating galaxy with density-wave arms and a dark matter halo.",
            Pulsar => "A spinning neutron star with lighthouse beams and a wind nebula.",
            Nebula => "Glowing gas and dark dust.",
            GasGiant => "A giant planet close up, its bands flowing and its storms spinning.",
            ProtoplanetaryDisk => "A young star in its dusty disk, ringed with gaps that forming planets have cleared, and jets from its poles.",
            NeutronMerger => "Two neutron stars spiral together, rippling the sky with gravitational waves, and merge in a kilonova.",
            BlackHoleMerger => "Two black holes spiral together, bending the starlight behind them, and merge into one that rings like a bell.",
            DysonSwarm => "A star wrapped in rings of orbiting solar panels, its light leaking out between them.",
            RoguePlanet => "A planet adrift between the stars with no sun, seen by the starlight it blocks, its aurorae glowing.",
            Eclipse => "A total eclipse of the sun over the horizon of another world, its corona and prominences coming out as the light fades.",
            AuroraOrbit => "Aurora curtains over the night side of Earth, seen from orbit, with the real city lights of Europe, Asia and North America turning by below.",
            LiveEarth => "Earth right now, from far above a place you choose: real sunlight and seasons, city lights at night, the Moon in its true phase, and live clouds and aurora forecasts.",
            RingedPlanet => "A banded gas giant and its rings, each shadowing the other, with small moons in orbit.",
            PlanetaryNebula => "A dying star's shed shell, lit from inside by the white dwarf left behind.",
            Comet => "A coma with jets, a blue ion tail and a curved dust tail.",
            StellarSurface => "The limb of a star: granulation, spots, loops and eruptions.",
            Quasar => "An active galaxy whose central black hole fires two jets far out into space.",
        }
    }

    /// The longer story behind a scene, shown as the tooltip on its name.
    pub fn details(self) -> Option<&'static str> {
        use SceneKind::*;
        Some(match self {
            TidalDisruption => "A star strays too close and overflows toward the hole. Tides stretch it into an egg, and a stream of its gas peels off the tip, spirals in, and feeds the accretion disk. The star, stream and jets are all bent by the hole's gravity.",
            BlackHoleMerger => "Gravitational waves carry off the pair's orbital energy, so they close in faster and faster until their shadows run together. The new, larger hole rings down, shaking off its lumps in a last burst of waves. Each hole bends the light passing it, drawing the stars behind into arcs and a ring.",
            NeutronMerger => "Gravitational waves carry off the pair's orbital energy, so they close in and orbit faster and faster: the chirp. Tides stretch them just before they touch. The merger throws out neutron-rich debris that glows from radioactive heavy elements, hot blue at first, then redder as it spreads and cools.",
            Quasar => "Gas falling into the galaxy's central black hole heats up and outshines the whole galaxy, behind a ring of dust that hides part of it. Magnetic fields fling two jets out along the spin axis at nearly the speed of light. The jet coming toward us is boosted far brighter than the one heading away, and its knots can even appear to move faster than light. Where the jets slam into intergalactic gas they puff up into huge radio lobes.",
            _ => return None,
        })
    }
}

/// A binary black hole merger heard by LIGO, Virgo and KAGRA, as published (median values,
/// rounded). Applying one sets the black hole merger's mass ratio, remnant spin, precession,
/// viewing angle and size class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detection {
    pub name: &'static str,
    /// solar masses
    pub m1: f64,
    pub m2: f64,
    pub remnant: f64,
    /// the remnant's dimensionless spin
    pub spin: f64,
    /// 0 for spins along the orbit's axis, 1 for strongly tilted ones
    pub precession: f64,
    /// angle between the orbit's axis and our line of sight, degrees
    pub view: f64,
    pub model: BlackHoleMergerModel,
    pub eccentric: bool,
    pub note: &'static str,
}

impl Detection {
    pub const ALL: [Detection; 7] = {
        use BlackHoleMergerModel::*;
        [
            Detection { name: "GW150914", m1: 36.0, m2: 31.0, remnant: 63.0, spin: 0.69, precession: 0.15, view: 30.0, model: Stellar, eccentric: false,
                        note: "The first gravitational waves ever detected, on 14 September 2015." },
            Detection { name: "GW170814", m1: 31.0, m2: 25.0, remnant: 53.0, spin: 0.72, precession: 0.2, view: 50.0, model: Stellar, eccentric: false,
                        note: "The first heard by three detectors, which pinned down the waves' polarization." },
            Detection { name: "GW190412", m1: 30.0, m2: 8.0, remnant: 37.0, spin: 0.67, precession: 0.3, view: 45.0, model: Stellar, eccentric: false,
                        note: "The first clearly unequal pair. Its waves carry a higher harmonic, a third arm in the ripples." },
            Detection { name: "GW190521", m1: 85.0, m2: 66.0, remnant: 142.0, spin: 0.72, precession: 0.7, view: 50.0, model: AgnDisk, eccentric: true,
                        note: "The first intermediate-mass black hole, from holes too heavy for single stars. It may have merged on an eccentric orbit inside a quasar's disk, where a flare was seen a month later." },
            Detection { name: "GW190814", m1: 23.0, m2: 2.6, remnant: 26.0, spin: 0.28, precession: 0.05, view: 45.0, model: Stellar, eccentric: false,
                        note: "A 9 to 1 pair. The light partner is the lightest black hole or the heaviest neutron star known." },
            Detection { name: "GW231123", m1: 137.0, m2: 103.0, remnant: 225.0, spin: 0.85, precession: 0.8, view: 40.0, model: Intermediate, eccentric: false,
                        note: "The most massive merger yet, of two black holes spinning close to the limit." },
            Detection { name: "GW250114", m1: 34.0, m2: 32.0, remnant: 63.0, spin: 0.68, precession: 0.1, view: 30.0, model: Stellar, eccentric: false,
                        note: "The clearest signal yet. Its ringdown confirmed Hawking's area theorem." },
        ]
    };

    /// The detection the config shows, if it shows one.
    pub fn current(c: &WallpaperConfig) -> Option<&'static Detection> {
        Self::ALL.iter().find(|d| d.matches(c))
    }

    pub fn ratio(&self) -> f64 {
        ((self.m2 / self.m1) * 100.0).round() / 100.0
    }

    pub fn matches(&self, c: &WallpaperConfig) -> bool {
        c.bbh_mass_ratio == self.ratio() && c.bbh_spin == self.spin && c.bbh_precession == self.precession
            && c.bbh_view == self.view && c.bbh_model == self.model && c.bbh_eccentric == self.eccentric
    }

    pub fn apply(&self, c: &mut WallpaperConfig) {
        c.bbh_mass_ratio = self.ratio();
        c.bbh_spin = self.spin;
        c.bbh_precession = self.precession;
        c.bbh_view = self.view;
        c.bbh_model = self.model;
        c.bbh_eccentric = self.eccentric;
    }
}

impl EclipseAirPreset {
    /// The air preset the config shows, if it shows one.
    pub fn current(c: &WallpaperConfig) -> Option<&'static EclipseAirPreset> {
        Self::ALL.iter().find(|p| p.matches(c))
    }
}

/// A short note under the scene's own controls, where one helps.
pub fn scene_note(c: &WallpaperConfig) -> Option<String> {
    use SceneKind::*;
    let mass = |m: f64| if m < 10.0 { format!("{m:.1}") } else { format!("{m:.0}") };
    match c.scene {
        Binary | Trinary | StellarSurface | DysonSwarm => Some("Star colors follow the star type.".into()),
        Pulsar => Some("Slowed down from hundreds of turns a second so the beams don't strobe.".into()),
        BlackHoleMerger => Some(match Detection::current(c) {
            Some(d) => format!("{}: {} and {} solar masses made one of {}. {}", d.name, mass(d.m1), mass(d.m2), mass(d.remnant), d.note),
            None => "Real mergers take seconds (stellar) to years (supermassive); every size is paced to the cycle here.".into(),
        }),
        Galaxy => Some(if c.dark_matter {
            "Outer stars orbit as fast as inner ones, as observed in real galaxies.".into()
        } else {
            "Without dark matter the outer disk lags behind. Real galaxies don't do this.".into()
        }),
        _ => None,
    }
}

/// Each case's title by its saved raw value.
fn titles<T: Copy + 'static>(all: &[T], raw: fn(T) -> &'static str, title: fn(T) -> &'static str) -> Value {
    Value::Object(all.iter().map(|&t| (raw(t).to_string(), json!(title(t)))).collect())
}

/// The whole catalog, for the Mac. Option titles are keyed by enum and raw value; the lists keep
/// their order, which is the order the menus show.
pub fn json() -> Value {
    let mut options = Map::new();
    options.insert("sceneKind".into(), titles(SceneKind::ALL, SceneKind::raw, SceneKind::title));
    options.insert("starType".into(), titles(StarType::ALL, StarType::raw, StarType::title));
    options.insert("frequency".into(), titles(Frequency::ALL, Frequency::raw, Frequency::title));
    options.insert("galaxyType".into(), titles(GalaxyType::ALL, GalaxyType::raw, GalaxyType::title));
    options.insert("nebulaType".into(), titles(NebulaType::ALL, NebulaType::raw, NebulaType::title));
    options.insert("ringStyle".into(), titles(RingStyle::ALL, RingStyle::raw, RingStyle::title));
    options.insert("ditherPattern".into(), titles(DitherPattern::ALL, DitherPattern::raw, DitherPattern::title));
    options.insert("protoDiskLook".into(), titles(ProtoDiskLook::ALL, ProtoDiskLook::raw, ProtoDiskLook::title));
    options.insert("eclipseMotion".into(), titles(EclipseMotion::ALL, EclipseMotion::raw, EclipseMotion::title));
    options.insert("eclipseWorld".into(), titles(EclipseWorld::ALL, EclipseWorld::raw, EclipseWorld::title));
    options.insert("eclipseSkyBody".into(), titles(EclipseSkyBody::ALL, EclipseSkyBody::raw, EclipseSkyBody::title));
    options.insert("blackHoleMergerModel".into(),
                   titles(BlackHoleMergerModel::ALL, BlackHoleMergerModel::raw, BlackHoleMergerModel::title));
    options.insert("tdeDiskColors".into(), titles(TdeDiskColors::ALL, TdeDiskColors::raw, TdeDiskColors::title));
    options.insert("pulsarBeams".into(), titles(PulsarBeams::ALL, PulsarBeams::raw, PulsarBeams::title));
    options.insert("pulsarFieldStyle".into(), titles(PulsarFieldStyle::ALL, PulsarFieldStyle::raw, PulsarFieldStyle::title));
    options.insert("scheduleMode".into(), json!({ "rotate": Mode::Rotate.title(), "timed": Mode::Timed.title() }));
    options.insert("transitionStyle".into(), titles(&TransitionStyle::ALL, TransitionStyle::raw, TransitionStyle::title));

    let scenes: Map<String, Value> = SceneKind::ALL
        .iter()
        .map(|&s| (s.raw().to_string(), json!({ "blurb": s.blurb(), "details": s.details(), "sharedNote": s.shared_note() })))
        .collect();
    let detections: Vec<Value> = Detection::ALL
        .iter()
        .map(|d| json!({ "name": d.name }))
        .collect();
    let air: Vec<Value> = EclipseAirPreset::ALL.iter().map(|p| json!({ "name": p.name })).collect();
    let tweaks: Vec<Value> = tweaks::ALL
        .iter()
        .map(|t| json!({ "id": t.id, "title": t.title, "detail": t.detail, "skyOnly": t.sky_only }))
        .collect();
    let transitions: Vec<Value> = TransitionStyle::ALL
        .iter()
        .map(|t| json!({ "id": t.raw(), "help": t.help(), "shaderIndex": t.shader_index() }))
        .collect();
    json!({
        "options": options,
        "scenes": scenes,
        "detections": detections,
        "airPresets": air,
        "tweaks": tweaks,
        "transitions": transitions,
        "sliders": sliders::json(),
        "steppers": sliders::steppers_json(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_has_a_title() {
        let v = json();
        for (name, titles) in v["options"].as_object().unwrap() {
            for (raw, title) in titles.as_object().unwrap() {
                assert!(!title.as_str().unwrap().is_empty(), "{name}.{raw} has no title");
            }
        }
        assert_eq!(v["options"]["sceneKind"].as_object().unwrap().len(), SceneKind::ALL.len());
        assert_eq!(v["transitions"].as_array().unwrap().len(), TransitionStyle::ALL.len());
    }

    #[test]
    fn the_default_merger_is_gw150914() {
        let mut c = WallpaperConfig::default();
        assert_eq!(Detection::current(&c).map(|d| d.name), Some("GW150914"));
        Detection::ALL[4].apply(&mut c);
        assert_eq!(Detection::current(&c).map(|d| d.name), Some("GW190814"));
        c.scene = SceneKind::BlackHoleMerger;
        assert_eq!(scene_note(&c).unwrap(), "GW190814: 23 and 2.6 solar masses made one of 26. A 9 to 1 pair. The light partner is the lightest black hole or the heaviest neutron star known.");
        c.bbh_spin = 0.5;
        assert!(Detection::current(&c).is_none());
    }
}
