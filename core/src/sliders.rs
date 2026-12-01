//! Every slider the settings windows show, written once for both apps: the setting it moves, its
//! title, range, step, how its value reads, its help, and when it shows. Where it sits (which
//! section and group, between which other controls) is each app's own layout; the Mac reads
//! these through the catalog, the Windows Customize window directly.

use serde_json::{json, Value};

use crate::config::*;

/// How a slider's value reads beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    /// The value with this many decimals, then the suffix.
    Fixed(usize, &'static str),
    /// Live Earth's distance: the height above the surface in km, in thousands from 10,000.
    EarthDistance,
    /// Live Earth's planets: "true" at their real size, else the magnification.
    PlanetSize,
    /// "Off" at 0, else two decimals.
    OffOrTwoPlaces,
    /// A fraction as a percentage, one decimal.
    Percent,
    /// A fraction as a whole percentage, always signed.
    SignedPercent,
    Latitude,
    Longitude,
}

const F2: Format = Format::Fixed(2, "");
const F1: Format = Format::Fixed(1, "");
const F0: Format = Format::Fixed(0, "");
const DEG: Format = Format::Fixed(0, "\u{b0}");
const MIN1: Format = Format::Fixed(1, " min");
const MIN0: Format = Format::Fixed(0, " min");
const SEC1: Format = Format::Fixed(1, " s");
const X1: Format = Format::Fixed(1, "x");
const X2: Format = Format::Fixed(2, "x");
const KM: Format = Format::Fixed(0, " km");
const TIMES2: Format = Format::Fixed(2, "\u{d7}");

impl Format {
    pub fn text(self, v: f64) -> String {
        match self {
            Format::Fixed(places, suffix) => format!("{v:.places$}{suffix}"),
            Format::EarthDistance => {
                let km = (v - 1.0) * 6371.0;
                if km >= 10_000.0 { format!("{:.0}k km", km / 1000.0) } else { format!("{km:.0} km") }
            }
            Format::PlanetSize => if v < 1.5 { "true".into() } else { format!("{v:.0}x") },
            Format::OffOrTwoPlaces => if v == 0.0 { "Off".into() } else { format!("{v:.2}") },
            Format::Percent => format!("{:.1}%", v * 100.0),
            Format::SignedPercent => format!("{:+.0}%", v * 100.0),
            Format::Latitude => format!("{:.1}\u{b0} {}", v.abs(), if v >= 0.0 { "N" } else { "S" }),
            Format::Longitude => format!("{:.1}\u{b0} {}", v.abs(), if v >= 0.0 { "E" } else { "W" }),
        }
    }
}

/// One slider. `id` is unique; `key` is the saved setting it moves (the same as `id` unless two
/// sliders move one setting under different titles).
#[derive(Clone, Copy)]
pub struct SliderSpec {
    pub id: &'static str,
    pub key: &'static str,
    pub title: &'static str,
    pub lo: f64,
    pub hi: f64,
    /// None moves smoothly.
    pub step: Option<f64>,
    pub format: Format,
    pub help: Option<&'static str>,
    /// None always shows (where the layout puts it).
    pub shows: Option<fn(&WallpaperConfig) -> bool>,
}

const fn slider(id: &'static str, title: &'static str, lo: f64, hi: f64) -> SliderSpec {
    SliderSpec { id, key: id, title, lo, hi, step: None, format: F2, help: None, shows: None }
}

impl SliderSpec {
    const fn format(mut self, f: Format) -> Self {
        self.format = f;
        self
    }
    const fn key(mut self, key: &'static str) -> Self {
        self.key = key;
        self
    }
    const fn help(mut self, text: &'static str) -> Self {
        self.help = Some(text);
        self
    }
    const fn shows(mut self, f: fn(&WallpaperConfig) -> bool) -> Self {
        self.shows = Some(f);
        self
    }

    pub fn text(&self, v: f64) -> String {
        self.format.text(v)
    }

    pub fn is_shown(&self, c: &WallpaperConfig) -> bool {
        self.shows.is_none_or(|f| f(c))
    }
}

// the conditions several sliders share
fn beams(c: &WallpaperConfig) -> bool {
    c.pulsar_beams != PulsarBeams::NoBeams
}
fn sky_body(c: &WallpaperConfig) -> bool {
    c.eclipse_sky_body != EclipseSkyBody::NoBody
}
fn air(c: &WallpaperConfig) -> bool {
    c.eclipse_atmosphere
}
fn rings(c: &WallpaperConfig) -> bool {
    c.ringed_ring_style != RingStyle::NoRings
}
fn moons(c: &WallpaperConfig) -> bool {
    c.ringed_moon_count > 0
}
fn twinkles(c: &WallpaperConfig) -> bool {
    c.twinkles != Frequency::Off
}
fn bloom(c: &WallpaperConfig) -> bool {
    c.bloom > 0.0
}
fn earth_aurora(c: &WallpaperConfig) -> bool {
    c.earth_aurora
}

/// Every slider, in the Mac's order.
pub static SLIDERS: &[SliderSpec] = &[
    // Scene (SceneTab.swift): each scene's own, its groups, framing and camera
    slider("diskSize", "Disk size", 8.0, 18.0).format(F1),
    slider("diskSpeed", "Disk speed", 0.1, 3.0),
    slider("photonRing", "Photon ring", 0.0, 2.0),
    slider("throat", "Throat size", 1.5, 5.5).format(F1),
    slider("wormhole.photonRing", "Rim glow", 0.0, 2.0).key("photonRing"),
    slider("starSeparation", "Separation", 3.0, 10.0).format(F1),
    slider("starOrbitMinutes", "Orbit period", 0.5, 20.0).format(MIN1),
    slider("trinary.starOrbitMinutes", "Inner orbit period", 0.5, 20.0).format(MIN1).key("starOrbitMinutes"),
    slider("tdeStarSize", "Star size", 0.5, 1.6),
    slider("tdeStarDistance", "Star distance", 16.0, 28.0).format(F0),
    slider("tdeStreamBrightness", "Stream brightness", 0.0, 2.0).help("Gas peeled off the star, spiraling into the disk"),
    slider("pulsarPeriod", "Rotation period", 0.5, 12.0).format(SEC1).help("Real pulsars spin up to hundreds of times a second. This one is slowed down so the beams don't strobe."),
    slider("pulsarInclination", "Magnetic angle", 0.0, 90.0).format(DEG),
    slider("pulsarAxisTilt", "Spin axis tilt", -60.0, 60.0).format(DEG),
    slider("pulsarBeamWidth", "Beam width", 2.0, 20.0).format(DEG).shows(beams),
    slider("pulsarBeamIntensity", "Beam brightness", 0.2, 3.0).shows(beams),
    slider("pulsarBeamTrail", "Beam trail", 0.0, 3.0).shows(beams),
    slider("pulsarFieldIntensity", "Field brightness", 0.2, 3.0).shows(|c| c.pulsar_field_lines),
    slider("pulsarRingIntensity", "Ring brightness", 0.2, 3.0).shows(|c| c.pulsar_ring),
    slider("pulsarNebulaIntensity", "Nebula brightness", 0.2, 3.0).shows(|c| c.pulsar_nebula),
    slider("nebulaFlow", "Flow speed", 0.1, 4.0),
    slider("planetarySize", "Size", 0.6, 1.5),
    slider("planetaryElongation", "Elongation", 1.0, 2.2).format(F1).help("How much longer the barrel of gas is than it is wide"),
    slider("planetaryView", "Viewing angle", 0.0, 85.0).format(DEG).help("0° looks straight down the barrel and shows a round ring"),
    slider("planetaryKnots", "Knots", 0.0, 1.5).help("Dense droplets of gas around the inner rim, lit on the side facing the star"),
    slider("ringedSize", "Size", 0.7, 1.3),
    slider("ringedBands", "Bands", 0.5, 2.0).help("Lower for a few broad belts, higher for many fine ones"),
    slider("ringedTurbulence", "Turbulence", 0.0, 2.5).help("How much the bands swirl and streak where they meet"),
    slider("ringedWind", "Wind", 0.0, 3.0).help("How fast the bands drift and shear past each other"),
    slider("auroraBrightness", "Brightness", 0.0, 2.5),
    slider("auroraActivity", "Speed", 0.05, 4.0).help("How fast the curtains ripple, fold and drift"),
    slider("auroraDistance", "Distance", 22.0, 60.0).format(DEG).help("How far ahead the magnetic pole lies. Nearer brings the curtains in below you; farther puts them along the horizon"),
    slider("auroraOvalSize", "Oval size", 10.0, 30.0).format(DEG),
    slider("earthDistance", "Distance", 1.4, 12.0).format(Format::EarthDistance).help("Height above the chosen place. Geostationary satellites orbit at about 35,800 km"),
    slider("earthCenterX", "Horizontal position", -1.0, 1.0),
    slider("earthCenterY", "Vertical position", -1.0, 1.0),
    slider("earthAtmosphere", "Atmosphere", 0.0, 2.0),
    slider("earthMoonSize", "Moon size", 1.0, 6.0).format(X1).help("1x is its true size. The Moon only shows when it's behind Earth from here"),
    slider("earthStars", "Stars", 0.0, 3.0).help("The real stars, where they are in the sky at the moment shown"),
    slider("earthMilkyWay", "Milky Way", 0.0, 3.0),
    slider("earthPlanetSize", "Planet size", 1.0, 300.0).format(Format::PlanetSize).help("At true size they're points of light, as you'd see them. Larger shows their disks, phases, bands and Saturn's rings").shows(|c| c.earth_planets),
    slider("gasWind", "Wind", 0.0, 4.0).help("How fast the bands flow and the storms spin"),
    slider("gasTurbulence", "Turbulence", 0.0, 2.5),
    slider("gasStormSize", "Storm size", 0.5, 2.0),
    slider("gasDistance", "Distance", 1.2, 3.0).help("How close you are, in planet radii from its center"),
    slider("gasSun", "Sun angle", 0.0, 140.0).format(DEG),
    slider("gasTilt", "Axis tilt", -40.0, 40.0).format(DEG),
    slider("protoView", "Viewing angle", 0.0, 88.0).format(DEG).help("0° looks straight down on the disk; near 90° it's edge-on, a dark dust lane between two lit surfaces"),
    slider("protoSlant", "Slant", -60.0, 60.0).format(DEG),
    slider("protoSize", "Size", 0.6, 1.4),
    slider("protoGapWidth", "Gap width", 0.4, 2.0),
    slider("protoFlaring", "Flaring", 0.0, 2.0).help("How fast the disk thickens outward. More flaring catches more starlight on its surface"),
    slider("protoOrbitSpeed", "Orbit speed", 0.0, 4.0),
    slider("mergerCycleMinutes", "Cycle length", 2.0, 15.0).format(MIN1).help("From one merger to the next: the kilonova fades around the new remnant, a companion falls in and is captured, and their orbit speeds up until they merge"),
    slider("mergerBrightness", "Star brightness", 0.3, 2.5),
    slider("mergerGlow", "Glow", 0.4, 2.5).help("How far each star's halo spreads"),
    slider("mergerWaves", "Wave ripple", 0.0, 3.0).help("How strongly the gravitational waves bend the starlight behind them"),
    slider("mergerView", "Viewing angle", 0.0, 85.0).format(DEG).help("0° looks straight down onto the orbit"),
    slider("bbhMassRatio", "Mass ratio", 0.05, 1.0).help("The lighter hole's mass over the heavier one's. Unequal pairs are tighter, wind through more orbits and add a third arm to the waves"),
    slider("bbhSpin", "Remnant spin", 0.0, 0.98).help("Faster spin flattens one side of the shadow and makes the ringdown higher and longer"),
    slider("bbhPrecession", "Precession", 0.0, 1.0).help("Spins tilted off the orbit's axis make the orbit wobble, faster as it tightens. They also make the recoil kick much stronger"),
    slider("bbhKick", "Recoil kick", 0.0, 2.0).help("Waves beamed unevenly push the remnant away. Unequal masses and tilted spins kick hardest"),
    slider("bbhSpeed", "Speed", 0.25, 3.0).format(X2).help("How fast everything in this scene moves, the merger cycle included"),
    slider("bbhCycleMinutes", "Cycle length", 2.0, 15.0).format(MIN1).help("From one merger to the next: the remnant settles, a companion falls in and is captured, and their orbit speeds up until they merge, timed at Speed 1"),
    slider("bbhRingdown", "Ringdown slow motion", 1.0, 6.0).format(X1).help("Slows the last second of the chirp and the ringdown so the joined shadow's spin and wobble can be seen. 1 is true to the rest of the scene"),
    slider("bbhLensing", "Lensing", 0.0, 2.0).help("How strongly each hole bends the light behind it into arcs and rings"),
    slider("bbhWaves", "Wave ripple", 0.0, 3.0).help("How strongly the gravitational waves bend the starlight behind them"),
    slider("bbhView", "Viewing angle", 0.0, 85.0).format(DEG).help("0° looks straight down onto the orbit"),
    slider("dysonDensity", "Density", 0.0, 1.0).help("From a few sparse bands of panels to a swarm that nearly closes over the star"),
    slider("dysonOrbitSpeed", "Orbit speed", 0.0, 4.0),
    slider("dysonGlint", "Panel glints", 0.0, 2.5).help("How brightly panels flash as their mirrors swing through the line between the star and you"),
    slider("rogueSize", "Size", 0.5, 1.8),
    slider("rogueCenterX", "Position X", -0.8, 0.8),
    slider("rogueCenterY", "Position Y", -0.8, 0.8),
    slider("rogueSpin", "Spin", 0.0, 3.0).help("How fast the planet turns"),
    slider("rogueAurora", "Aurora", 0.0, 2.5).help("The glow round both magnetic poles, powered by the planet's own magnetic field"),
    slider("rogueRift", "Rift glow", 0.0, 2.5).help("Heat from inside the planet glowing through cracks in its ice"),
    slider("rogueMilkyWay", "Milky Way", 0.0, 2.0),
    slider("eclipseCycleMinutes", "Cycle length", 1.0, 10.0).format(MIN1).help("How long one eclipse takes, from full sun through totality and back to full sun").shows(|c| c.eclipse_motion == EclipseMotion::Cycle),
    slider("eclipseCoronaSize", "Corona size", 0.5, 2.0),
    slider("eclipseCoronaBrightness", "Corona brightness", 0.3, 2.5),
    slider("eclipseProminences", "Prominences", 0.0, 2.5).help("How many pink loops and sheets of cool gas stand round the edge of the sun, and how often small jets shoot up"),
    slider("cometTailLength", "Tail length", 0.3, 2.0),
    slider("cometActivity", "Activity", 0.2, 2.5),
    slider("starSpots", "Sunspots", 0.0, 1.5),
    slider("starRotation", "Rotation", 0.0, 4.0),
    slider("quasarJetLength", "Jet length", 0.5, 1.3),
    slider("quasarJetBrightness", "Jet brightness", 0.2, 2.5),
    slider("quasarJetAngle", "Jet direction", -60.0, 60.0).format(DEG).help("Which way the jets point across the screen"),
    slider("quasarKnotSpeed", "Knot speed", 0.0, 3.0).help("How fast the bright knots travel out along the jets"),
    slider("quasarGalaxy", "Galaxy", 0.0, 2.0).help("The host galaxy's brightness. All the way down hides it, leaving the nucleus and jets"),
    slider("galaxyPitch", "Arm pitch", 6.0, 35.0).format(DEG).shows(|c| matches!(c.galaxy_type, GalaxyType::Spiral | GalaxyType::Barred)),
    slider("galaxySize", "Size", 0.6, 1.5),
    slider("galaxyRotationMinutes", "Edge orbit period", 1.0, 30.0).format(MIN0),
    slider("starZoom", "Zoom", STAR_ZOOM_RANGE.0, STAR_ZOOM_RANGE.1),
    slider("starCenterX", "Horizontal position", -1.0, 1.0),
    slider("starLimbY", "Top of the star", -0.9, 1.0),
    slider("galaxyView", "Viewing angle", 5.0, 85.0).format(DEG),
    slider("quasarView", "Viewing angle", 20.0, 90.0).format(DEG).help("The angle between the jets and our line of sight. Smaller angles boost the approaching jet and hide the receding one; near 90° the dust ring hides the core"),
    slider("tdeView", "Viewing angle", 4.0, 35.0).format(DEG),
    slider("tilt", "Tilt", 1.0, 25.0).format(DEG),
    slider("auroraCityLights", "City lights", 0.0, 2.5),
    slider("auroraClouds", "Clouds", 0.0, 1.5),
    slider("auroraMoonlight", "Moonlight", 0.0, 1.5).help("Faint light on the clouds and seas"),
    slider("auroraAltitude", "Altitude", 250.0, 1500.0).format(KM),
    slider("auroraHorizon", "Horizon", -0.6, 0.8).help("Where the edge of Earth sits on screen"),
    slider("auroraDrift", "Ground drift", 0.0, 4.0).help("The ground sliding by below as you orbit"),
    slider("auroraSunrise", "Sunrise", 0.0, 1.5).help("Dawn glow along one end of the horizon"),
    slider("eclipsePlanetSize", "Size", 0.4, 1.8).shows(sky_body),
    slider("eclipsePlanetX", "Horizontal position", -1.0, 1.0).shows(sky_body),
    slider("eclipsePlanetY", "Height", -0.6, 0.9).shows(sky_body),
    slider("eclipseAirDensity", "Density", 0.1, 3.0).shows(air),
    slider("eclipseAirHaze", "Haze", 0.0, 2.0).help("Dust or smog: it whitens and dims the sky and spreads a glow round the sun").shows(air),
    slider("eclipseClouds", "Clouds", 0.0, 1.0).shows(air),
    slider("ringedRingWidth", "Width", 0.6, 1.6).shows(rings),
    slider("ringedRingDensity", "Density", 0.3, 1.6).help("Lower for thin, see-through rings, higher for solid ones").shows(rings),
    slider("ringedTilt", "Opening", 2.0, 40.0).format(DEG).help("How far the ring plane is tipped toward you"),
    slider("ringedRoll", "Slant", -40.0, 40.0).format(DEG),
    slider("ringedSun", "Sun angle", 0.0, 160.0).format(DEG).help("0° lights the planet from behind you; past 90° it turns into a crescent and the rings glow, backlit"),
    slider("ringedSunHeight", "Sun height", -25.0, 40.0).format(DEG).help("The sun above the ring plane. Below it, you see the rings' unlit side, glowing where they're thin, and their shadow falls across the planet"),
    slider("ringedMoonSize", "Moon size", 0.5, 2.0).shows(moons),
    slider("ringedMoonSpeed", "Orbit speed", 0.2, 4.0).shows(moons),
    // Sky
    slider("starDensity", "Star density", 0.2, 3.0),
    slider("nebula", "Nebula brightness", 0.0, 4.0),
    slider("twinkleBrightness", "Twinkle brightness", 0.2, 3.0).shows(twinkles),
    slider("twinkleSpeed", "Twinkle speed", 0.25, 3.0).format(X2).help("How fast twinkles come and go, and how fast each one flickers").shows(twinkles),
    // Image
    slider("saturation", "Saturation", 0.0, 2.5),
    slider("brightness", "Exposure", EXPOSURE_RANGE.0, EXPOSURE_RANGE.1),
    slider("contrast", "Contrast", CONTRAST_RANGE.0, CONTRAST_RANGE.1),
    slider("blackPoint", "Black point", BLACK_POINT_RANGE.0, BLACK_POINT_RANGE.1),
    slider("highlights", "Highlight rolloff", 0.0, 1.0),
    slider("vignette", "Vignette", 0.0, 1.0),
    slider("bloom", "Bloom", BLOOM_RANGE.0, BLOOM_RANGE.1).format(Format::OffOrTwoPlaces),
    slider("bloomRadius", "Bloom radius", BLOOM_RADIUS_RANGE.0, BLOOM_RADIUS_RANGE.1).format(Format::Percent).shows(bloom),
    slider("bloomThreshold", "Bloom threshold", 0.0, 1.0).shows(bloom),
    // Live Earth's groups
    slider("earthCloudAmount", "Cloud cover", 0.0, 1.5).shows(|c| c.earth_clouds),
    slider("earthAuroraBrightness", "Aurora brightness", 0.0, 3.0).shows(earth_aurora),
    slider("earthAuroraSpeed", "Aurora speed", 0.1, 2.0).help("How fast the curtains ripple and drift").shows(earth_aurora),
    slider("earthCityLights", "City lights", 0.0, 2.5),
    slider("earthMoonlight", "Moonlight", 0.0, 3.0).help("How brightly the Moon lights the night side; it follows the Moon's phase"),
    // Planets
    slider("planetSize", "Size", 0.4, 2.0),
    slider("planetOrbitMinutes", "Outer orbit period", 2.0, 120.0).format(MIN0),
    // Phone framing (MobileOptions, not the config)
    slider("framing.zoom", "Zoom", 0.6, 1.8).format(TIMES2),
    slider("framing.shift", "Subject height", -0.25, 0.25).format(Format::SignedPercent).shows(|c| !c.scene.draws_real_sky()),
    // Windows only: the place, where the Mac has a map
    slider("homeLatitude", "Latitude", -90.0, 90.0).format(Format::Latitude),
    slider("homeLongitude", "Longitude", -180.0, 180.0).format(Format::Longitude),
];

/// The slider called `id`. Panics for an unknown one: every id is written in code.
pub fn spec(id: &str) -> &'static SliderSpec {
    SLIDERS.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("no slider {id}"))
}

/// The sliders the config hides.
pub fn hidden(c: &WallpaperConfig) -> Vec<&'static str> {
    SLIDERS.iter().filter(|s| !s.is_shown(c)).map(|s| s.id).collect()
}

/// Every slider for the Mac's catalog, without its formatting and condition (asked for apart).
pub fn json() -> Value {
    Value::Array(
        SLIDERS
            .iter()
            .map(|s| {
                json!({ "id": s.id, "key": s.key, "title": s.title, "lo": s.lo, "hi": s.hi, "step": s.step,
                        "help": s.help, "conditional": s.shows.is_some() })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_ranges_hold_the_defaults() {
        let d = serde_json::to_value(WallpaperConfig::default()).unwrap();
        for (i, s) in SLIDERS.iter().enumerate() {
            assert!(SLIDERS[..i].iter().all(|o| o.id != s.id), "{} twice", s.id);
            assert!(s.lo < s.hi, "{}: empty range", s.id);
            if s.key.contains('.') {
                continue;
            }
            let v = d[s.key].as_f64().unwrap_or_else(|| panic!("{}: no saved number {}", s.id, s.key));
            assert!((s.lo..=s.hi).contains(&v), "{}: default {v} outside {}...{}", s.id, s.lo, s.hi);
        }
    }

    #[test]
    fn values_read_as_the_mac_wrote_them() {
        assert_eq!(spec("diskSize").text(12.25), "12.2");
        assert_eq!(spec("pulsarAxisTilt").text(-0.4), "-0\u{b0}");
        assert_eq!(spec("earthDistance").text(6.6), "36k km");
        assert_eq!(spec("earthDistance").text(2.5), "9556 km");
        assert_eq!(spec("earthDistance").text(12.0), "70k km");
        assert_eq!(spec("earthPlanetSize").text(1.2), "true");
        assert_eq!(spec("bloom").text(0.0), "Off");
        assert_eq!(spec("bloomRadius").text(0.035), "3.5%");
        assert_eq!(spec("framing.shift").text(0.0), "+0%");
        assert_eq!(spec("framing.zoom").text(1.0), "1.00\u{d7}");
        assert_eq!(spec("homeLatitude").text(-33.86), "33.9\u{b0} S");
    }

    /// Every slider id the Mac's `SliderRow("id", ...)` and the Windows `slider!("id", ...)` and
    /// `sliders::spec("id")` name is one here, and a slider the config can hide goes through
    /// Windows' `push_slider`, not `slider_row`, which would show it regardless.
    #[test]
    fn the_apps_name_real_sliders() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let sources = |dir: &str, ext: &str| -> Vec<(String, String)> {
            let mut out = Vec::new();
            for e in std::fs::read_dir(root.join(dir)).unwrap_or_else(|_| panic!("no {dir}")) {
                let p = e.unwrap().path();
                if p.extension().is_some_and(|x| x == ext) {
                    out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
                }
            }
            out
        };
        let ids = |text: &str, marker: &str| -> Vec<String> {
            text.match_indices(marker).map(|(i, _)| {
                let rest = &text[i + marker.len()..];
                rest[..rest.find('"').unwrap()].to_string()
            }).collect()
        };
        let mut named = std::collections::HashSet::new();
        for (path, text) in sources("Sources/DeepField/UI", "swift") {
            for id in ids(&text, "SliderRow(\"") {
                assert!(SLIDERS.iter().any(|s| s.id == id), "{path}: SliderRow(\"{id}\") isn't a slider");
                named.insert(id);
            }
        }
        for (path, text) in sources("windows/settings/src", "rs") {
            for marker in ["slider!(\"", "sliders::spec(\""] {
                for id in ids(&text, marker) {
                    assert!(SLIDERS.iter().any(|s| s.id == id), "{path}: {marker}{id}\") isn't a slider");
                    named.insert(id);
                }
            }
            for id in ids(&text, "slider_row(slider!(\"") {
                assert!(spec(&id).shows.is_none(), "{path}: {id} can be hidden, so it needs push_slider");
            }
        }
        for s in SLIDERS {
            assert!(named.contains(s.id), "no app shows the slider {}", s.id);
        }
    }

    #[test]
    fn conditions_follow_the_config() {
        let mut c = WallpaperConfig::default();
        assert!(!hidden(&c).contains(&"pulsarBeamWidth"));
        c.pulsar_beams = PulsarBeams::NoBeams;
        assert!(hidden(&c).contains(&"pulsarBeamWidth"));
        c.bloom = 0.0;
        assert!(hidden(&c).contains(&"bloomRadius") && hidden(&c).contains(&"bloomThreshold"));
    }
}
