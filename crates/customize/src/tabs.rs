//! The inspector's sections: Scene (SceneTab.swift with SceneColors and PlanetsGroup), Sky
//! (SkyTab.swift), Image (ImageTab.swift) and System (the parts of SystemTab.swift that apply
//! on Windows, plus start at login and the settings folder).

use std::rc::Rc;
use std::time::{Duration, Instant};

use deepfield::config::*;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::Settings;
use crate::controls::*;
use crate::model::*;
use crate::slider;
use crate::platform;
use crate::theme;

type Rows = Vec<AnyElement>;

/// A Swatch for a color preset.
fn preset_swatches(c: &WallpaperConfig) -> Vec<Swatch> {
    color_presets(c.scene)
        .into_iter()
        .map(|p| {
            let selected = p.matches(c);
            let colors = p.swatches();
            let name = p.name;
            let p = Rc::new(p);
            Swatch { name, colors, selected, apply: Rc::new(move |c: &mut WallpaperConfig| p.apply(c)) }
        })
        .collect()
}

fn palette_swatches(c: &WallpaperConfig) -> Vec<Swatch> {
    palette_presets(&c.palette)
        .into_iter()
        .map(|(name, palette, colors)| Swatch {
            name,
            colors,
            selected: c.palette == palette,
            apply: Rc::new(move |c: &mut WallpaperConfig| c.palette = palette),
        })
        .collect()
}

macro_rules! color {
    ($s:ident, $w:ident, $cx:ident, $title:expr, $($field:ident).+) => {
        $s.color_row(concat!($(stringify!($field), "."),+), $title, $s.config().$($field).+,
                     |c, v| c.$($field).+ = v, $w, $cx)
    };
}

macro_rules! toggle {
    ($s:ident, $cx:ident, $title:expr, $field:ident) => {
        $s.toggle_row(stringify!($field), $title, $s.config().$field, |c, v| c.$field = v, None, $cx)
    };
    ($s:ident, $cx:ident, $title:expr, $field:ident, $help:expr) => {
        $s.toggle_row(stringify!($field), $title, $s.config().$field, |c, v| c.$field = v, Some($help), $cx)
    };
}

macro_rules! pick {
    ($s:ident, $cx:ident, $title:expr, $field:ident, $ty:ident, $name:expr) => {
        $s.picker_row(stringify!($field), $title, $s.config().$field, $ty::ALL, $name, |c, v| c.$field = v, None, $cx)
    };
    ($s:ident, $cx:ident, $title:expr, $field:ident, $ty:ident, $name:expr, $help:expr) => {
        $s.picker_row(stringify!($field), $title, $s.config().$field, $ty::ALL, $name, |c, v| c.$field = v, Some($help), $cx)
    };
}

macro_rules! freq {
    ($s:ident, $cx:ident, $title:expr, $field:ident) => {
        $s.frequency_row(stringify!($field), $title, $s.config().$field, |c, v| c.$field = v, None, $cx)
    };
    ($s:ident, $cx:ident, $title:expr, $field:ident, $help:expr) => {
        $s.frequency_row(stringify!($field), $title, $s.config().$field, |c, v| c.$field = v, Some($help), $cx)
    };
}

fn star_picker(s: &mut Settings, key: &'static str, title: &'static str, value: StarType,
               set: fn(&mut WallpaperConfig, StarType), cx: &mut Context<Settings>) -> AnyElement {
    s.picker_row(key, title, value, StarType::ALL, StarType::title, set, None, cx)
}

// MARK: Scene

pub fn scene_tab(s: &mut Settings, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    let c = s.config().clone();
    let scene = c.scene;
    let mut groups: Vec<AnyElement> = Vec::new();

    // the scene itself heads its first group
    let customized = is_customized(&c, scene);
    let reset_help = match scene.shared_note() {
        Some(note) => format!("Puts this scene's settings and colors back to their defaults. {note}"),
        None => "Puts this scene's settings and colors back to their defaults".to_string(),
    };
    let header = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .pb(px(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(heading("scene-title", scene.title(), 1).text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD))
                .child(
                    Button::new("reset-scene")
                        .label("Reset")
                        // which scene it resets, as SceneTab.swift says it, the shown word first
                        .accessibility_label(format!("Reset {}", scene.title()))
                        .xsmall()
                        .disabled(!customized)
                        .tooltip(reset_help)
                        .on_click(cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
                            this.edit(cx, |c| *c = resetting_scene(c, scene));
                        })),
                ),
        )
        .child(div().text_size(px(12.5)).text_color(theme::secondary()).child(readable(scene.blurb())));
    let mut first = Group::new(Some(header.into_any_element())).rows(scene_rows(s, &c, w, cx));
    if let Some(note) = scene_note(&c) {
        first = first.footer(note);
    }
    groups.push(first.into_element());

    for g in extra_groups(s, &c, w, cx) {
        groups.push(g.into_element());
    }

    if has_colors(&c) {
        groups.push(Group::titled("Colors").rows(color_rows(s, &c, w, cx)).into_element());
    }
    if let Some(g) = events_group(s, &c, cx) {
        groups.push(g.into_element());
    }
    if scene.has_planets() {
        let collapsed = s.planets_collapsed;
        let mut g = Group::new(Some(collapsible("Planets", collapsed, |s| &mut s.planets_collapsed, cx)));
        if !collapsed {
            g = g.rows(planet_rows(s, &c, w, cx)).footer(
                "Around the black hole and wormhole, planets bend as they pass behind. Rings show only in those two scenes.",
            );
        }
        groups.push(g.into_element());
    }
    // a scene that draws the real sky: its camera only goes where its own place and distance put it
    if !scene.draws_real_sky() {
        let collapsed = s.camera_collapsed;
        let mut cam = Group::new(Some(collapsible("Camera", collapsed, |s| &mut s.camera_collapsed, cx)));
        if !collapsed {
            cam = cam.row(camera_row(s, scene, w, cx));
        }
        groups.push(cam.into_element());
    }
    groups
}

/// A group header that folds its group away: a button named for the group that says whether
/// it's expanded (Theme.swift's collapsible header).
fn collapsible(title: &'static str, collapsed: bool, flag: fn(&mut Settings) -> &mut bool,
               cx: &mut Context<Settings>) -> AnyElement {
    // Windows opens and closes an expandable button with Expand and Collapse, not a click
    let view = cx.entity().downgrade();
    let set = move |fold: bool| {
        let view = view.clone();
        move |_: Option<&gpui_kit::accesskit::ActionData>, _: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |this, cx| {
                *flag(this) = fold;
                cx.notify();
            });
        }
    };
    let toggle = cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
        let f = flag(this);
        *f = !*f;
        cx.notify();
    });
    let (expand, collapse) = (set(false), set(true));
    // a Tab stop that Space and Enter fold, as GPUI clicks a focused element on those keys
    WithWindow::new(move |window, cx| {
        let handle = tab_stop(format!("fold-{title}"), window, cx);
        let header = div()
            .id(SharedString::from(format!("fold-{title}")))
            .role(Role::Button)
            .aria_label(title)
            .aria_expanded(!collapsed)
            .on_a11y_action(AccessibleAction::Expand, expand)
            .on_a11y_action(AccessibleAction::Collapse, collapse)
            .track_focus(&handle)
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .child(
                div()
                    .w(px(10.0))
                    .text_size(px(9.0))
                    .text_color(theme::secondary())
                    .child(if collapsed { "\u{25b6}" } else { "\u{25bc}" }),
            )
            .child(caps_header(title))
            .on_click(toggle);
        focus_ring(header, &handle, 3.0, 0.0, 2.0, window).into_any_element()
    })
    .into_any_element()
}

fn scene_rows(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    use SceneKind::*;
    match c.scene {
        BlackHole => vec![
            s.slider_row(slider!("diskSize", disk_size), w, cx),
            s.slider_row(slider!("diskSpeed", disk_speed), w, cx),
            s.slider_row(slider!("photonRing", photon_ring), w, cx),
        ],
        Wormhole => vec![
            s.slider_row(slider!("throat", throat), w, cx),
            s.slider_row(slider!("wormhole.photonRing", photon_ring), w, cx),
        ],
        Binary => vec![
            star_picker(s, "binaryA", "Star A", c.binary_stars[0], |c, v| c.binary_stars[0] = v, cx),
            star_picker(s, "binaryB", "Star B", c.binary_stars[1], |c, v| c.binary_stars[1] = v, cx),
            s.slider_row(slider!("starSeparation", star_separation), w, cx),
            s.slider_row(slider!("starOrbitMinutes", star_orbit_minutes), w, cx),
        ],
        Trinary => vec![
            star_picker(s, "trinaryA", "Inner star A", c.trinary_stars[0], |c, v| c.trinary_stars[0] = v, cx),
            star_picker(s, "trinaryB", "Inner star B", c.trinary_stars[1], |c, v| c.trinary_stars[1] = v, cx),
            star_picker(s, "trinaryC", "Outer star", c.trinary_stars[2], |c, v| c.trinary_stars[2] = v, cx),
            s.slider_row(slider!("starSeparation", star_separation), w, cx),
            s.slider_row(slider!("trinary.starOrbitMinutes", star_orbit_minutes), w, cx),
        ],
        TidalDisruption => vec![
            star_picker(s, "tdeStar", "Star", c.tde_star, |c, v| c.tde_star = v, cx),
            s.slider_row(slider!("tdeStarSize", tde_star_size), w, cx),
            s.slider_row(slider!("tdeStarDistance", tde_star_distance), w, cx),
            s.slider_row(slider!("tdeStreamBrightness", tde_stream_brightness), w, cx),
            s.slider_row(slider!("diskSpeed", disk_speed), w, cx),
            toggle!(s, cx, "Jets", tde_jets),
        ],
        Pulsar => {
            let mut r = vec![
                s.slider_row(slider!("pulsarPeriod", pulsar_period), w, cx),
                s.slider_row(slider!("pulsarInclination", pulsar_inclination), w, cx),
                s.slider_row(slider!("pulsarAxisTilt", pulsar_axis_tilt), w, cx),
                pick!(s, cx, "Beams", pulsar_beams, PulsarBeams, PulsarBeams::title),
            ];
            s.push_slider(&mut r, slider!("pulsarBeamWidth", pulsar_beam_width), w, cx);
            s.push_slider(&mut r, slider!("pulsarBeamIntensity", pulsar_beam_intensity), w, cx);
            s.push_slider(&mut r, slider!("pulsarBeamTrail", pulsar_beam_trail), w, cx);
            r.push(toggle!(s, cx, "Magnetic field", pulsar_field_lines));
            if control_shows(c, "pulsarFieldStyle") {
                r.push(pick!(s, cx, "Field style", pulsar_field_style, PulsarFieldStyle, PulsarFieldStyle::title));
            }
            s.push_slider(&mut r, slider!("pulsarFieldIntensity", pulsar_field_intensity), w, cx);
            r.push(toggle!(s, cx, "Dust ring", pulsar_ring));
            s.push_slider(&mut r, slider!("pulsarRingIntensity", pulsar_ring_intensity), w, cx);
            r.push(toggle!(s, cx, "Wind nebula", pulsar_nebula, "The torus and jets around the pulsar"));
            s.push_slider(&mut r, slider!("pulsarNebulaIntensity", pulsar_nebula_intensity), w, cx);
            r
        }
        Nebula => vec![s.slider_row(slider!("nebulaFlow", nebula_flow), w, cx)],
        PlanetaryNebula => vec![
            s.slider_row(slider!("planetarySize", planetary_size), w, cx),
            s.slider_row(slider!("planetaryElongation", planetary_elongation), w, cx),
            s.slider_row(slider!("planetaryView", planetary_view), w, cx),
            s.slider_row(slider!("planetaryKnots", planetary_knots), w, cx),
            toggle!(s, cx, "Halo", planetary_halo, "Faint older shells from earlier puffs, drifting outward"),
        ],
        RingedPlanet => vec![
            s.slider_row(slider!("ringedSize", ringed_size), w, cx),
            s.slider_row(slider!("ringedBands", ringed_bands), w, cx),
            s.slider_row(slider!("ringedTurbulence", ringed_turbulence), w, cx),
            s.slider_row(slider!("ringedWind", ringed_wind), w, cx),
        ],
        AuroraOrbit => vec![
            s.slider_row(slider!("auroraBrightness", aurora_brightness), w, cx),
            s.slider_row(slider!("auroraActivity", aurora_activity), w, cx),
            s.slider_row(slider!("auroraDistance", aurora_distance), w, cx),
            s.slider_row(slider!("auroraOvalSize", aurora_oval_size), w, cx),
        ],
        LiveEarth => {
            let mut r = vec![
                s.slider_row(slider!("earthDistance", earth_distance), w, cx),
                s.slider_row(slider!("earthCenterX", earth_center_x), w, cx),
                s.slider_row(slider!("earthCenterY", earth_center_y), w, cx),
                s.slider_row(slider!("earthAtmosphere", earth_atmosphere), w, cx),
                s.slider_row(slider!("earthMoonSize", earth_moon_size), w, cx),
                s.slider_row(slider!("earthStars", earth_stars), w, cx),
                s.slider_row(slider!("earthMilkyWay", earth_milky_way), w, cx),
                toggle!(s, cx, "Planets", earth_planets, "Mercury to Neptune where they really are, at their real brightness"),
            ];
            s.push_slider(&mut r, slider!("earthPlanetSize", earth_planet_size), w, cx);
            if control_shows(c, "earthPlanetLabels") {
                r.push(toggle!(s, cx, "Label planets", earth_planet_labels));
            }
            r.push(toggle!(s, cx, "Hide the sun at night", earth_hide_sun_at_night,
                "While it's night at the chosen place the sun sits behind Earth; this hides its disk and glare but keeps its light"));
            r.push(toggle!(s, cx, "Mark the place", earth_marker));
            r
        }
        GasGiant => vec![
            s.slider_row(slider!("gasWind", gas_wind), w, cx),
            s.slider_row(slider!("gasTurbulence", gas_turbulence), w, cx),
            s.slider_row(slider!("gasStormSize", gas_storm_size), w, cx),
            s.slider_row(slider!("gasDistance", gas_distance), w, cx),
            s.slider_row(slider!("gasSun", gas_sun), w, cx),
            s.slider_row(slider!("gasTilt", gas_tilt), w, cx),
            toggle!(s, cx, "Moon", gas_moon),
            freq!(s, cx, "Lightning", gas_lightning),
        ],
        ProtoplanetaryDisk => vec![
            pick!(s, cx, "Look", proto_look, ProtoDiskLook, ProtoDiskLook::title,
                "Scattered light shows the disk's surface lit by the star; the ALMA glow shows the dust's own warmth at millimeter wavelengths, rings and gaps seen right through"),
            s.slider_row(slider!("protoView", proto_view), w, cx),
            s.slider_row(slider!("protoSlant", proto_slant), w, cx),
            s.slider_row(slider!("protoSize", proto_size), w, cx),
            s.stepper_row("protoGaps", format!("Gaps: {}", c.proto_gaps), c.proto_gaps, |c, v| c.proto_gaps = v,
                Some("Each gap is cleared by a forming planet orbiting inside it"), cx),
            s.slider_row(slider!("protoGapWidth", proto_gap_width), w, cx),
            s.slider_row(slider!("protoFlaring", proto_flaring), w, cx),
            s.slider_row(slider!("protoOrbitSpeed", proto_orbit_speed), w, cx),
            toggle!(s, cx, "Jets", proto_jets, "Thin jets from the star's poles, with knots of shocked gas moving outward"),
        ],
        NeutronMerger => vec![
            s.slider_row(slider!("mergerCycleMinutes", merger_cycle_minutes), w, cx),
            s.slider_row(slider!("mergerBrightness", merger_brightness), w, cx),
            s.slider_row(slider!("mergerGlow", merger_glow), w, cx),
            s.slider_row(slider!("mergerWaves", merger_waves), w, cx),
            s.slider_row(slider!("mergerView", merger_view), w, cx),
            toggle!(s, cx, "Jet", merger_jet, "A short jet punching out along the orbit's axis just after the merger"),
        ],
        BlackHoleMerger => {
            let current = Detection::ALL.iter().find(|d| d.matches(c)).map(|d| d.name).unwrap_or("Custom");
            let mut options: Vec<(String, bool)> = Detection::ALL.iter().map(|d| (d.name.to_string(), d.name == current)).collect();
            options.push(("Custom".into(), current == "Custom"));
            let detection = s.menu_button("bbhDetection", "Detection", current.into(), options, |c, i| {
                if let Some(d) = Detection::ALL.get(i) {
                    d.apply(c);
                }
            }, cx);
            vec![
                row("Detection", Some("Load the masses, spins and viewing angle of a merger LIGO, Virgo and KAGRA heard"), detection),
                pick!(s, cx, "Black holes", bbh_model, BlackHoleMergerModel, BlackHoleMergerModel::title,
                    "Stellar pairs merge in empty space, or in a quasar's gas disk where the kicked remnant sets off a flare. Intermediate ones sit in a dense star cluster. Supermassive ones, brought together by colliding galaxies, clear a hole in their gas disk and feed on streams from its edge"),
                s.slider_row(slider!("bbhMassRatio", bbh_mass_ratio), w, cx),
                s.slider_row(slider!("bbhSpin", bbh_spin), w, cx),
                s.slider_row(slider!("bbhPrecession", bbh_precession), w, cx),
                s.slider_row(slider!("bbhKick", bbh_kick), w, cx),
                toggle!(s, cx, "Eccentric orbit", bbh_eccentric,
                    "The pair stays eccentric to the end: the companion dives in, whirls round and swings back out, sending a burst of waves at each close pass"),
                toggle!(s, cx, "Hierarchical chain", bbh_chain,
                    "Each remnant becomes the heavy partner of the next merger, three times over, so it grows and each new companion is relatively smaller"),
                s.slider_row(slider!("bbhSpeed", bbh_speed), w, cx),
                s.slider_row(slider!("bbhCycleMinutes", bbh_cycle_minutes), w, cx),
                s.slider_row(slider!("bbhRingdown", bbh_ringdown), w, cx),
                s.slider_row(slider!("bbhLensing", bbh_lensing), w, cx),
                toggle!(s, cx, "Background galaxy", bbh_galaxy,
                    "A distant galaxy almost straight behind the pair, bent into a ring that breaks into arcs as they move"),
                toggle!(s, cx, "Strain trace", bbh_trace,
                    "The waves as a detector records them, drawn along the bottom: a rising chirp, the merger, the ringdown"),
                s.slider_row(slider!("bbhWaves", bbh_waves), w, cx),
                s.slider_row(slider!("bbhView", bbh_view), w, cx),
            ]
        }
        DysonSwarm => vec![
            star_picker(s, "dysonStar", "Star", c.dyson_star, |c, v| c.dyson_star = v, cx),
            s.slider_row(slider!("dysonDensity", dyson_density), w, cx),
            s.stepper_row("dysonRings", format!("Rings: {}", c.dyson_rings), c.dyson_rings, |c, v| c.dyson_rings = v, None, cx),
            s.slider_row(slider!("dysonOrbitSpeed", dyson_orbit_speed), w, cx),
            s.slider_row(slider!("dysonGlint", dyson_glint), w, cx),
        ],
        RoguePlanet => vec![
            s.slider_row(slider!("rogueSize", rogue_size), w, cx),
            s.slider_row(slider!("rogueCenterX", rogue_center_x), w, cx),
            s.slider_row(slider!("rogueCenterY", rogue_center_y), w, cx),
            s.slider_row(slider!("rogueSpin", rogue_spin), w, cx),
            s.slider_row(slider!("rogueAurora", rogue_aurora), w, cx),
            s.slider_row(slider!("rogueRift", rogue_rift), w, cx),
            s.slider_row(slider!("rogueMilkyWay", rogue_milky_way), w, cx),
            toggle!(s, cx, "Moon", rogue_moon),
        ],
        Eclipse => {
            let mut r = vec![pick!(s, cx, "Motion", eclipse_motion, EclipseMotion, EclipseMotion::title,
                "Hold at totality parks the moon over the sun, so the corona, prominences and eruptions are always out")];
            s.push_slider(&mut r, slider!("eclipseCycleMinutes", eclipse_cycle_minutes), w, cx);
            r.push(s.slider_row(slider!("eclipseCoronaSize", eclipse_corona_size), w, cx));
            r.push(s.slider_row(slider!("eclipseCoronaBrightness", eclipse_corona_brightness), w, cx));
            r.push(s.slider_row(slider!("eclipseProminences", eclipse_prominences), w, cx));
            r
        }
        Comet => vec![
            s.slider_row(slider!("cometTailLength", comet_tail_length), w, cx),
            s.slider_row(slider!("cometActivity", comet_activity), w, cx),
        ],
        StellarSurface => vec![
            star_picker(s, "closeStar", "Star", c.close_star, |c, v| c.close_star = v, cx),
            s.slider_row(slider!("starSpots", star_spots), w, cx),
            s.slider_row(slider!("starRotation", star_rotation), w, cx),
        ],
        Quasar => vec![
            s.slider_row(slider!("quasarJetLength", quasar_jet_length), w, cx),
            s.slider_row(slider!("quasarJetBrightness", quasar_jet_brightness), w, cx),
            s.slider_row(slider!("quasarJetAngle", quasar_jet_angle), w, cx),
            s.slider_row(slider!("quasarKnotSpeed", quasar_knot_speed), w, cx),
            s.slider_row(slider!("quasarGalaxy", quasar_galaxy), w, cx),
        ],
        Galaxy => {
            let mut r = vec![pick!(s, cx, "Type", galaxy_type, GalaxyType, GalaxyType::title)];
            if control_shows(c, "galaxyArms") {
                r.push(s.stepper_row("galaxyArms", format!("Spiral arms: {}", c.galaxy_arms), c.galaxy_arms,
                    |c, v| c.galaxy_arms = v, None, cx));
            }
            s.push_slider(&mut r, slider!("galaxyPitch", galaxy_pitch), w, cx);
            r.push(s.slider_row(slider!("galaxySize", galaxy_size), w, cx));
            r.push(s.slider_row(slider!("galaxyRotationMinutes", galaxy_rotation_minutes), w, cx));
            r.push(if c.dark_matter {
                toggle!(s, cx, "Dark matter halo", dark_matter,
                    "A flat rotation curve: stars at the edge orbit as fast as those near the middle, as observed in real galaxies. The unseen halo supplies the extra gravity.")
            } else {
                toggle!(s, cx, "Dark matter halo", dark_matter,
                    "Visible mass only: orbital speed falls off like v \u{221d} 1/\u{221a}r, so the outer disk lags far behind. Real galaxies don't do this.")
            });
            r
        }
    }
}

/// The scenes with groups of their own below the first: rings and moons, Earth and view, ground
/// and air, framing.
fn extra_groups(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Vec<Group> {
    use SceneKind::*;
    match c.scene {
        RingedPlanet => {
            let mut rings = vec![pick!(s, cx, "Style", ringed_ring_style, RingStyle, RingStyle::title)];
            s.push_slider(&mut rings, slider!("ringedRingWidth", ringed_ring_width), w, cx);
            s.push_slider(&mut rings, slider!("ringedRingDensity", ringed_ring_density), w, cx);
            if control_shows(c, "ringedSpokes") {
                rings.push(toggle!(s, cx, "Spokes", ringed_spokes,
                    "Faint wisps of dust over the dense ring, turning with the planet's magnetic field"));
            }
            rings.push(s.slider_row(slider!("ringedTilt", ringed_tilt), w, cx));
            rings.push(s.slider_row(slider!("ringedRoll", ringed_roll), w, cx));
            let lighting = vec![
                s.slider_row(slider!("ringedSun", ringed_sun), w, cx),
                s.slider_row(slider!("ringedSunHeight", ringed_sun_height), w, cx),
            ];
            let mut moons = vec![s.stepper_row("ringedMoonCount", format!("Moons: {}", c.ringed_moon_count), c.ringed_moon_count,
                |c, v| c.ringed_moon_count = v, None, cx)];
            s.push_slider(&mut moons, slider!("ringedMoonSize", ringed_moon_size), w, cx);
            s.push_slider(&mut moons, slider!("ringedMoonSpeed", ringed_moon_speed), w, cx);
            vec![Group::titled("Rings").rows(rings), Group::titled("Lighting").rows(lighting), Group::titled("Moons").rows(moons)]
        }
        AuroraOrbit => vec![
            Group::titled("Earth").rows(vec![
                s.slider_row(slider!("auroraCityLights", aurora_city_lights), w, cx),
                s.slider_row(slider!("auroraClouds", aurora_clouds), w, cx),
                s.slider_row(slider!("auroraMoonlight", aurora_moonlight), w, cx),
                freq!(s, cx, "Lightning", aurora_lightning),
            ]),
            Group::titled("View").rows(vec![
                s.slider_row(slider!("auroraAltitude", aurora_altitude), w, cx),
                s.slider_row(slider!("auroraHorizon", aurora_horizon), w, cx),
                s.slider_row(slider!("auroraDrift", aurora_drift), w, cx),
                s.slider_row(slider!("auroraSunrise", aurora_sunrise), w, cx),
            ]),
        ],
        LiveEarth => {
            let mut live = vec![toggle!(s, cx, "Live clouds", earth_clouds)];
            s.push_slider(&mut live, slider!("earthCloudAmount", earth_cloud_amount), w, cx);
            live.push(toggle!(s, cx, "Aurora forecast", earth_aurora));
            s.push_slider(&mut live, slider!("earthAuroraBrightness", earth_aurora_brightness), w, cx);
            s.push_slider(&mut live, slider!("earthAuroraSpeed", earth_aurora_speed), w, cx);
            // LiveEarthSections.swift's Place: this PC's location, kept up to date by the
            // wallpaper, or a place set by hand
            let mut place = vec![toggle!(s, cx, "Use this PC's location", home_from_device)];
            let location = s.location_state.clone();
            let running = s.wallpaper_running;
            if c.home_from_device {
                let updating = location.updating && running;
                let mut coords = format!("{}, {}", deepfield::sliders::Format::Latitude.text(c.home_latitude),
                    deepfield::sliders::Format::Longitude.text(c.home_longitude));
                if updating {
                    coords.push_str("  Updating...");
                }
                let update = Button::new("location-update")
                    .label("Update")
                    .small()
                    .disabled(updating || !running)
                    .tooltip("Ask Windows for this PC's location again")
                    .accessibility_label("Update location")
                    .on_click(|_, _, _| {
                        let _ = std::fs::write(platform::location_request_path(), "");
                    });
                let control = div().flex().items_center().gap(px(12.0))
                    .child(div().text_color(theme::secondary()).child(crate::controls::readable(coords)))
                    .child(update);
                place.push(row("Location", None, control));
            } else {
                place.push(s.slider_row(slider!("homeLatitude", home_latitude), w, cx));
                place.push(s.slider_row(slider!("homeLongitude", home_longitude), w, cx));
            }
            let footer = match (&location.problem, c.home_from_device, running) {
                (_, true, false) => "Deep Field isn't running; it finds this PC's location once it starts.".to_string(),
                (Some(problem), true, true) => problem.clone(),
                _ => "This place stays in the middle of Earth's disk, with north up.".to_string(),
            };
            // LiveEarthSections.swift's Time: the real clock, or one moment held
            let mut time = vec![s.toggle_row("earthFreezeTime", "Freeze time", c.earth_freeze_time, |c, on| {
                // only the switch freezes at now: a preset or an outside change keeps its moment
                if on && !c.earth_freeze_time {
                    c.earth_frozen_time = deepfield::scenes::live_earth::now().round();
                }
                c.earth_freeze_time = on;
            }, None, cx)];
            if control_shows(c, "earthFrozenTime") {
                time.push(s.moment_row(c.earth_frozen_time, w, cx));
            }
            vec![
                Group::titled("Place").rows(place).footer(footer),
                Group::titled("Time").rows(time).footer(deepfield::catalog::live_earth_sky_note(c, deepfield::scenes::live_earth::now())),
                Group::titled("Live data").rows(live)
                    .footer("Clouds from geostationary weather satellites; aurora from NOAA's OVATION forecast."),
                Group::titled("Night side").rows(vec![
                    s.slider_row(slider!("earthCityLights", earth_city_lights), w, cx),
                    s.slider_row(slider!("earthMoonlight", earth_moonlight), w, cx),
                ]),
            ]
        }
        Eclipse => {
            let mut ground = vec![toggle!(s, cx, "Landscape", eclipse_landscape)];
            if control_shows(c, "eclipseWorld") {
                ground.push(pick!(s, cx, "Surface", eclipse_world, EclipseWorld, EclipseWorld::title));
            }
            let mut sky = vec![pick!(s, cx, "Body", eclipse_sky_body, EclipseSkyBody, EclipseSkyBody::title)];
            s.push_slider(&mut sky, slider!("eclipsePlanetSize", eclipse_planet_size), w, cx);
            s.push_slider(&mut sky, slider!("eclipsePlanetX", eclipse_planet_x), w, cx);
            s.push_slider(&mut sky, slider!("eclipsePlanetY", eclipse_planet_y), w, cx);
            let mut air = vec![toggle!(s, cx, "Atmosphere", eclipse_atmosphere,
                "Off is an airless world with a black sky. With air the sky darkens as the sun goes, and at totality a sunset glow rings the horizon")];
            if control_shows(c, "eclipseAir") {
                let current = EclipseAirPreset::ALL.iter().find(|p| p.matches(c)).map(|p| p.name()).unwrap_or("Custom");
                let mut options: Vec<(String, bool)> = EclipseAirPreset::ALL.iter().map(|p| (p.name().to_string(), p.name() == current)).collect();
                options.push(("Custom".into(), current == "Custom"));
                let menu = s.menu_button("eclipseAir", "Composition", current.into(), options, |c, i| {
                    if let Some(p) = EclipseAirPreset::ALL.get(i) {
                        p.apply(c);
                    }
                }, cx);
                air.push(row("Composition", None, menu));
                air.push(color!(s, w, cx, "Sky color", eclipse_air_color));
            }
            s.push_slider(&mut air, slider!("eclipseAirDensity", eclipse_air_density), w, cx);
            s.push_slider(&mut air, slider!("eclipseAirHaze", eclipse_air_haze), w, cx);
            s.push_slider(&mut air, slider!("eclipseClouds", eclipse_clouds), w, cx);
            vec![Group::titled("Ground").rows(ground), Group::titled("In the sky").rows(sky), Group::titled("Air").rows(air)]
        }
        StellarSurface => {
            fn frame(zoom: f64, x: f64, top: f64) -> Rc<dyn Fn(&mut Settings, &mut Context<Settings>)> {
                Rc::new(move |s: &mut Settings, cx: &mut Context<Settings>| {
                    s.edit(cx, |c| {
                        c.star_zoom = zoom;
                        c.star_center_x = x;
                        c.star_limb_y = top;
                    })
                })
            }
            vec![Group::titled("Framing").rows(vec![
                s.slider_row(slider!("starZoom", star_zoom), w, cx),
                s.slider_row(slider!("starCenterX", star_center_x), w, cx),
                s.slider_row(slider!("starLimbY", star_limb_y), w, cx),
                s.buttons_row("Framing", vec![
                    ("Whole Star", frame(0.45, 0.0, 0.8)),
                    ("Limb", frame(1.0, -0.15, 0.12)),
                    ("Close-Up", frame(3.0, -0.1, -0.2)),
                ], cx),
            ])]
        }
        _ => vec![],
    }
}

/// Only the colors the selected scene draws with; each is what that part shows where it's
/// typically lit (a pick, turned into shader light by the renderer).
fn color_rows(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    use SceneKind::*;
    // the conditions on these rows are the core's (`catalog::control_shows`)
    let shows = |key: &str| control_shows(c, key);
    let mut r = Vec::new();
    if uses_palette(c) {
        let items = palette_swatches(c);
        r.push(s.swatch_grid("palette", items, cx));
    } else {
        let items = preset_swatches(c);
        if !items.is_empty() {
            r.push(s.swatch_grid("scene", items, cx));
        }
    }
    let disk = |s: &mut Settings, w: &mut Window, cx: &mut Context<Settings>| -> Rows {
        vec![
            color!(s, w, cx, "Receding side", palette.receding),
            color!(s, w, cx, "Approaching side", palette.approaching),
            color!(s, w, cx, "Hot core", palette.core),
        ]
    };
    match c.scene {
        BlackHole => {
            r.extend(disk(s, w, cx));
            r.push(color!(s, w, cx, "Photon ring", palette.ring));
        }
        TidalDisruption => {
            r.push(pick!(s, cx, "Disk colors", tde_disk_colors, TdeDiskColors, TdeDiskColors::title));
            if shows("palette.core") {
                r.extend(disk(s, w, cx));
            }
            r.push(color!(s, w, cx, "Photon ring", palette.ring));
            if shows("tdeJetColor") {
                r.push(color!(s, w, cx, "Jet color", tde_jet_color));
            }
        }
        Wormhole => {
            r.push(color!(s, w, cx, "Rim", palette.ring));
            r.push(color!(s, w, cx, "Other universe glow", palette.far_a));
            r.push(color!(s, w, cx, "Other universe wisps", palette.far_b));
        }
        Galaxy => {
            r.push(color!(s, w, cx, "Old stars", palette.galaxy_core));
            r.push(color!(s, w, cx, "Young stars", palette.galaxy_arms));
            r.push(color!(s, w, cx, "Star-forming nebulae", palette.galaxy_nebula));
            r.push(color!(s, w, cx, "Dust", palette.galaxy_dust));
        }
        Pulsar => {
            if shows("pulsarBeamColor") {
                r.push(color!(s, w, cx, "Beams", pulsar_beam_color));
            }
            if shows("pulsarFieldColor") {
                r.push(color!(s, w, cx, "Magnetic field", pulsar_field_color));
            }
            if shows("pulsarRingColor") {
                r.push(color!(s, w, cx, "Dust ring", pulsar_ring_color));
            }
            if shows("pulsarNebulaColor") {
                r.push(color!(s, w, cx, "Wind nebula", pulsar_nebula_color));
            }
        }
        GasGiant => {
            r.push(color!(s, w, cx, "Light zones", gas_zone));
            r.push(color!(s, w, cx, "Dark belts", gas_belt));
            r.push(color!(s, w, cx, "Great spot", gas_storm));
        }
        ProtoplanetaryDisk => {
            r.push(color!(s, w, cx, "Dust rings", proto_dust_color));
            r.push(color!(s, w, cx, "Lit surface", proto_gas_color));
            r.push(color!(s, w, cx, "Star", proto_star_color));
            if shows("protoJetColor") {
                r.push(color!(s, w, cx, "Jets", proto_jet_color));
            }
        }
        BlackHoleMerger => {
            r.push(color!(s, w, cx, "Photon rings", bbh_ring_color));
            if shows("bbhHot") {
                let gas = c.bbh_model != BlackHoleMergerModel::Intermediate;
                r.push(color!(s, w, cx, if gas { "Gas, hot" } else { "Blue stars" }, bbh_hot));
                r.push(color!(s, w, cx, if gas { "Gas, cool" } else { "Red giants" }, bbh_cool));
            }
        }
        NeutronMerger => {
            r.push(color!(s, w, cx, "Stars", merger_star_color));
            r.push(color!(s, w, cx, "Kilonova, hot", merger_hot));
            r.push(color!(s, w, cx, "Kilonova, cooled", merger_cool));
        }
        DysonSwarm => {
            r.push(color!(s, w, cx, "Panels", dyson_panel_a));
            r.push(color!(s, w, cx, "Panels, second finish", dyson_panel_b));
            r.push(color!(s, w, cx, "Waste heat", dyson_heat));
        }
        RoguePlanet => {
            r.push(color!(s, w, cx, "Aurora (low)", rogue_aurora_low));
            r.push(color!(s, w, cx, "Aurora tops", rogue_aurora_high));
            r.push(color!(s, w, cx, "Rift glow", rogue_rift_color));
        }
        Eclipse => {
            r.push(color!(s, w, cx, "Corona", eclipse_corona_color));
            r.push(color!(s, w, cx, "Prominences", eclipse_prominence_color));
            if shows("eclipseGroundColor") {
                r.push(color!(s, w, cx, "Ground", eclipse_ground_color));
            }
            if shows("eclipsePlanetColor") {
                r.push(color!(s, w, cx, "Sky body", eclipse_planet_color));
            }
        }
        AuroraOrbit => {
            r.push(color!(s, w, cx, "Aurora (oxygen, low)", aurora_green));
            r.push(color!(s, w, cx, "Aurora tops (oxygen, high)", aurora_red));
            r.push(color!(s, w, cx, "Lower fringe (nitrogen)", aurora_fringe));
            r.push(color!(s, w, cx, "City lights", aurora_city_color));
        }
        RingedPlanet => {
            r.push(color!(s, w, cx, "Light bands", ringed_band_light));
            r.push(color!(s, w, cx, "Dark bands", ringed_band_dark));
            if shows("ringedRingColor") {
                r.push(color!(s, w, cx, "Rings", ringed_ring_color));
            }
        }
        PlanetaryNebula => {
            r.push(color!(s, w, cx, "Inner glow (oxygen)", planetary_inner_color));
            r.push(color!(s, w, cx, "Rim (hydrogen)", planetary_rim_color));
            if shows("planetaryHaloColor") {
                r.push(color!(s, w, cx, "Halo", planetary_halo_color));
            }
        }
        Comet => {
            r.push(color!(s, w, cx, "Ion tail", comet_ion_color));
            r.push(color!(s, w, cx, "Dust tail", comet_dust_color));
        }
        Nebula => {
            r.push(color!(s, w, cx, "Hydrogen (H\u{3b1})", nebula_ha));
            r.push(color!(s, w, cx, "Oxygen (OIII)", nebula_oiii));
            r.push(color!(s, w, cx, "Sulfur (SII)", nebula_sii));
        }
        Quasar => {
            r.push(color!(s, w, cx, "Jets", quasar_jet_color));
            r.push(color!(s, w, cx, "Radio lobes", quasar_lobe_color));
        }
        Binary | Trinary | StellarSurface | LiveEarth => {}
    }
    r
}

/// The scene's own occasional events: how often they happen, and Show Me buttons that start one
/// in the running wallpaper (through demo.json).
fn events_group(s: &mut Settings, c: &WallpaperConfig, cx: &mut Context<Settings>) -> Option<Group> {
    use deepfield::events::*;
    use SceneKind::*;
    let g = Group::titled("Events");
    let cycle = "The merger ends every cycle; set how often with Cycle length.";
    Some(match c.scene {
        Comet => g.row(freq!(s, cx, "Outbursts and tail breaks", comet_events))
            .row(s.demo_grid(&[("Outburst", COMET_OUTBURST), ("Tail Disconnection", TAIL_DISCONNECT)], cx)),
        StellarSurface => g.row(freq!(s, cx, "Flares and eruptions", star_flares)).row(s.demo_grid(&[
            ("Flare", STELLAR_FLARE), ("Surge", SURGE), ("Prominence Eruption", PROMINENCE_ERUPTION),
            ("Coronal Mass Ejection", CORONAL_EJECTION),
        ], cx)),
        GasGiant => g.row(freq!(s, cx, "Comet impacts", gas_events)).row(s.demo_grid(&[("Comet Impact", COMET_IMPACT)], cx)),
        ProtoplanetaryDisk => g.row(freq!(s, cx, "Accretion outbursts", proto_events))
            .row(s.demo_grid(&[("Outburst", ACCRETION_OUTBURST)], cx)),
        BlackHoleMerger => g.row(s.demo_grid(&[("Merger", BLACK_HOLE_MERGER)], cx)).footer(cycle),
        NeutronMerger => g.row(s.demo_grid(&[("Merger", NEUTRON_MERGER)], cx)).footer(cycle),
        DysonSwarm => g.row(freq!(s, cx, "Reorientation waves", dyson_events))
            .row(s.demo_grid(&[("Reorientation Wave", SWARM_WAVE)], cx)),
        RoguePlanet => g.row(freq!(s, cx, "Star glints", rogue_events,
            "A bright star passing behind the planet, its light bent round the limb by the thin atmosphere"))
            .row(s.demo_grid(&[("Star Glint", STAR_GLINT)], cx)),
        Eclipse => g.row(freq!(s, cx, "Eruptions", eclipse_events)).row(s.demo_grid(&[("Eruption", ECLIPSE_ERUPTION)], cx))
            .footer(if c.eclipse_motion == EclipseMotion::Cycle {
                "Eruptions wait for totality, when the corona is out."
            } else {
                "Held at totality, eruptions come every few minutes, with small jets in between."
            }),
        AuroraOrbit => g.row(freq!(s, cx, "Substorms", aurora_events)).row(s.demo_grid(&[("Substorm", SUBSTORM)], cx)),
        RingedPlanet => g.row(freq!(s, cx, "Great white storms", ringed_events))
            .row(s.demo_grid(&[("White Storm", WHITE_STORM)], cx)),
        PlanetaryNebula => g.row(freq!(s, cx, "Shell ejections", planetary_events))
            .row(s.demo_grid(&[("Shell Ejection", SHELL_EJECTION)], cx)),
        Quasar => g.row(freq!(s, cx, "Flares", quasar_events)).row(s.demo_grid(&[("Flare", QUASAR_FLARE)], cx)),
        Wormhole => g.row(freq!(s, cx, "Wormhole events", wormhole_events)).row(s.demo_grid(&[
            ("Infall", INFALL), ("Emergence", EMERGENCE), ("Rim Flare", THROAT_FLARE), ("Far-Side Supernova", FAR_SUPERNOVA),
        ], cx)),
        _ => return None,
    })
}

fn planet_rows(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    vec![
        s.stepper_row("planetCount", format!("Planets: {}", c.planet_count), c.planet_count, |c, v| c.planet_count = v, None, cx),
        s.slider_row(slider!("planetSize", planet_size), w, cx),
        s.slider_row(slider!("planetOrbitMinutes", planet_orbit_minutes), w, cx),
        s.buttons_row("Arrangement", vec![(
            "Shuffle",
            Rc::new(|s: &mut Settings, cx: &mut Context<Settings>| s.edit(cx, |c| c.planet_seed += 1)),
        )], cx),
        toggle!(s, cx, "Rings on some giants", planet_rings),
    ]
}

fn camera_row(s: &mut Settings, scene: SceneKind, w: &mut Window, cx: &mut Context<Settings>) -> AnyElement {
    match scene {
        SceneKind::Galaxy => s.slider_row(slider!("galaxyView", galaxy_view), w, cx),
        SceneKind::Quasar => s.slider_row(slider!("quasarView", quasar_view), w, cx),
        SceneKind::TidalDisruption => s.slider_row(slider!("tdeView", tde_view), w, cx),
        _ => s.slider_row(slider!("tilt", tilt), w, cx),
    }
}

// MARK: Sky

pub fn sky_tab(s: &mut Settings, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    let c = s.config().clone();
    if c.scene.draws_real_sky() {
        let note = format!(
            "{} draws the real sky, so the shared sky settings and events don't apply to it. Its own Stars and Milky Way are under Scene.",
            c.scene.title()
        );
        let text = div().text_size(px(12.5)).text_color(theme::secondary()).child(readable(note));
        return vec![Group::new(None).row(text.into_any_element()).into_element()];
    }
    let mut seed_buttons: Vec<(&'static str, Rc<dyn Fn(&mut Settings, &mut Context<Settings>)>)> = vec![(
        "Randomize",
        Rc::new(|s: &mut Settings, cx: &mut Context<Settings>| {
            let n = random_seed(999_999);
            s.edit(cx, |c| c.sky_seed = n)
        }),
    )];
    if c.sky_seed != 0 {
        seed_buttons.push(("Original", Rc::new(|s: &mut Settings, cx: &mut Context<Settings>| s.edit(cx, |c| c.sky_seed = 0))));
    }
    let seed_label = if c.sky_seed == 0 { "Star field: original".to_string() } else { format!("Star field: {}", c.sky_seed) };
    let background = Group::titled("Background").rows(vec![
        s.slider_row(slider!("starDensity", star_density), w, cx),
        s.slider_row(slider!("nebula", nebula), w, cx),
        toggle!(s, cx, "Distant galaxies", galaxies),
        toggle!(s, cx, "Milky Way band", milky_way, "A band of dense stars and dust across the sky"),
        s.buttons_row(seed_label, seed_buttons, cx),
    ]);
    let colors = Group::titled("Colors").rows(vec![
        color!(s, w, cx, "Nebula", palette.nebula_a),
        color!(s, w, cx, "Nebula wisps", palette.nebula_b),
        color!(s, w, cx, "Galaxies", palette.galaxy),
        color!(s, w, cx, "Warm stars", palette.star_warm),
        color!(s, w, cx, "Cool stars", palette.star_cool),
    ]);
    let mut events = vec![freq!(s, cx, "Twinkling stars", twinkles)];
    s.push_slider(&mut events, slider!("twinkleBrightness", twinkle_brightness), w, cx);
    s.push_slider(&mut events, slider!("twinkleSpeed", twinkle_speed), w, cx);
    events.push(toggle!(s, cx, "Blinking stars", pulsars, "A few stars blink on a steady beat, like distant pulsars"));
    events.push(s.frequency_demo_row("supernovae", "Supernovae", c.supernovae, |c, v| c.supernovae = v,
                                     deepfield::events::SUPERNOVA, "Supernova", cx));
    events.push(s.frequency_demo_row("comets", "Comets", c.comets, |c, v| c.comets = v, deepfield::events::COMET, "Comet", cx));
    let events = Group::titled("Events").rows(events).footer(
        "At Normal, a supernova goes off about every 6 minutes and a comet passes about every 9. Each plays out over two to three minutes.",
    );
    vec![background.into_element(), colors.into_element(), events.into_element()]
}

fn random_seed(max: u64) -> i64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) as u64;
    // splitmix64, so seeds picked a moment apart still differ widely
    let mut z = t.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (1 + z % max) as i64
}

// MARK: Image

pub fn image_tab(s: &mut Settings, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    let c = s.config().clone();
    let scene = c.scene;
    let own = c.has_own_image(scene);
    let separate = s.toggle_row(
        "ownImage",
        format!("Separate settings for {}", scene.title()),
        own,
        |c, on| c.set_has_own_image(on),
        Some("Give this scene its own tone, glow and pixel look. Turning it off goes back to the shared settings."),
        cx,
    );
    let sep = Group::new(None).row(separate).footer(if own {
        format!("These settings apply only to {}. Other scenes keep the shared ones.", scene.title())
    } else {
        "These settings are shared by every scene that doesn't have its own.".to_string()
    });

    let tone_header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(group_header("Tone"))
        .child(
            Button::new("reset-image")
                .label("Reset")
                .accessibility_label("Reset tone and glow")
                .xsmall()
                .tooltip("Puts tone and glow back to their defaults")
                .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| this.edit(cx, |c| c.reset_image()))),
        );
    let tone = Group::new(Some(tone_header.into_any_element()))
        .rows(vec![
            s.slider_row(slider!("saturation", saturation), w, cx),
            s.slider_row(slider!("brightness", brightness), w, cx),
            s.slider_row(slider!("contrast", contrast), w, cx),
            s.slider_row(slider!("blackPoint", black_point), w, cx),
            s.slider_row(slider!("highlights", highlights), w, cx),
            s.slider_row(slider!("vignette", vignette), w, cx),
        ])
        .footer("Applied before the dither, so the result stays pixel-dithered.");

    let mut glow = vec![s.slider_row(slider!("bloom", bloom), w, cx)];
    s.push_slider(&mut glow, slider!("bloomRadius", bloom_radius), w, cx);
    s.push_slider(&mut glow, slider!("bloomThreshold", bloom_threshold), w, cx);
    let glow = Group::titled("Glow").rows(glow).footer("Adds a glow around bright light. Off uses no extra power.");

    const SIZES: [i64; 6] = PIXEL_SIZES;
    let pixel = s.segmented_row(
        "pixelSize",
        "Pixel size",
        SIZES.iter().map(|n| (format!("{n} px"), *n == c.pixel_size)).collect(),
        |c, i| c.pixel_size = SIZES[i],
        cx,
    );
    // 32 and 64 match the welcome guide's Smooth look; the current value is always listed, so a
    // level set elsewhere stays selectable
    let mut levels: Vec<i64> = vec![2, 3, 4, 5, 6, 8, 16, 32, 64];
    if !levels.contains(&c.levels) {
        levels.push(c.levels);
        levels.sort();
    }
    let lv = levels.clone();
    let levels_row = s.segmented_row(
        "levels",
        "Color levels per channel",
        levels.iter().map(|n| (n.to_string(), *n == c.levels)).collect(),
        move |c, i| c.levels = lv[i],
        cx,
    );
    let dither = pick!(s, cx, "Dither pattern", dither, DitherPattern, DitherPattern::title);
    let pixels = Group::titled("Pixels").rows(vec![pixel, levels_row, dither]);
    vec![sep.into_element(), tone.into_element(), glow.into_element(), pixels.into_element()]
}

// MARK: System

pub fn system_tab(s: &mut Settings, _w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    let c = s.config().clone();
    let rates = platform::frame_rate_choices(&s.display_rates, c.fps);
    let items: Vec<(String, bool)> = rates.iter().map(|n| (format!("{n} fps"), *n == c.fps)).collect();
    let picked = rates.clone();
    // the row has room for the usual rates' segments and no more
    let fps = if rates.len() > STANDARD_FPS.len() {
        let menu = s.menu_button("fps", "Frame rate", format!("{} fps", c.fps), items, move |c, i| c.fps = picked[i], cx);
        row("Frame rate", None, menu)
    } else {
        s.segmented_row("fps", "Frame rate", items, move |c, i| c.fps = picked[i], cx)
    };
    let performance = Group::titled("Performance").row(fps).footer(
        "Rendering pauses while a full-screen app has the focus. With battery saver on it drops to 12 fps. Higher rates use more power.",
    );

    let motion = reduce_motion_group(s, &c, cx);
    let lock_screen = lock_screen_group(s, &c, cx);

    // the tray menu's Show on Desktop, here too since Windows often hides the tray icon
    let desktop_switch = gpui_kit::component::switch::Switch::new("on-desktop")
        .accessibility_label("Show on Desktop")
        .checked(s.on_desktop)
        .color(theme::accent())
        .on_click(cx.listener(|this: &mut Settings, on: &bool, _, cx| this.switch_on_desktop(*on, cx)));
    let desktop = Group::titled("Desktop")
        .row(row("Show on Desktop", None, desktop_switch))
        .footer("Off puts your own desktop picture back. The tray icon's menu has this switch too.");

    let login = s.login_item;
    let login_switch = gpui_kit::component::switch::Switch::new("login-item")
        .accessibility_label("Start Deep Field when you sign in")
        .checked(login)
        .color(theme::accent())
        .on_click(cx.listener(|this: &mut Settings, on: &bool, _, cx| {
            match platform::set_login_item(*on) {
                Ok(()) => this.login_item = *on,
                Err(e) => this.flash(format!("Couldn't change the startup setting: {e}")),
            }
            this.login_item = platform::login_item().is_some();
            cx.notify();
        }));
    let startup = Group::titled("Startup")
        .row(row("Start Deep Field when you sign in", None, login_switch))
        .footer("Adds Deep Field to the apps Windows starts when you sign in (Settings > Apps > Startup lists it too).");

    let path = s.store.path().clone();
    let folder = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let open_folder = Button::new("open-folder").label("Open Folder").small().on_click(move |_, _, _| platform::open(&folder));
    let p2 = path.clone();
    let open_file = Button::new("open-file").label("Edit File").small().on_click(move |_, _, _| {
        platform::edit_text(&p2);
    });
    let files = Group::titled("Settings file")
        .row(row("config.json", None, div().flex().gap(px(6.0)).child(open_folder).child(open_file)))
        .footer(format!(
            "{}. The wallpaper picks up changes to it within a second, and so does this window.",
            path.display()
        ));

    let confirming = s.confirm_reset_until.is_some();
    let reset = Button::new("reset-all")
        .label(if confirming { "Click Again to Reset Everything" } else { "Reset All Settings..." })
        .small()
        .when(confirming, |b| b.danger())
        .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| {
            if this.confirm_reset_until.is_some() {
                this.confirm_reset_until = None;
                this.edit(cx, |c| *c = WallpaperConfig::default());
                this.flash("Every setting is back to its default");
            } else {
                this.confirm_reset_until = Some(Instant::now() + Duration::from_secs(4));
                cx.notify();
            }
        }));
    let reset = Group::new(None).row(div().py(px(8.0)).flex().child(reset).into_any_element());
    vec![desktop.into_element(), performance.into_element(), motion.into_element(), lock_screen.into_element(),
         startup.into_element(),
         files.into_element(), reset.into_element()]
}

/// What the wallpaper does while the system asks apps to reduce motion (SystemTab.swift's Reduce
/// Motion section), and whether it's doing it now, so a calmer wallpaper doesn't look like a bug.
fn reduce_motion_group(s: &mut Settings, c: &WallpaperConfig, cx: &mut Context<Settings>) -> Group {
    let items = ReduceMotion::ALL.iter().map(|m| (m.title().to_string(), *m == c.reduce_motion)).collect();
    let picker = s.segmented_row("reduce-motion", "When Reduce Motion is on", items,
                                 |c, i| c.reduce_motion = ReduceMotion::ALL[i], cx);
    let now = match (s.system_reduce_motion, c.reduce_motion) {
        (false, _) => "It's off now, so the wallpaper moves as usual.",
        (true, ReduceMotion::Calm) => "It's on now, so the wallpaper is calmed.",
        (true, ReduceMotion::Still) => "It's on now, so the wallpaper holds a still.",
        (true, ReduceMotion::Ignore) => "It's on now, and the wallpaper moves as usual.",
    };
    Group::titled("Reduce motion").row(picker).footer(format!(
        "{now} The system asks apps to reduce motion with {}. Calm slows the scene to a quarter speed, \
         turns off flashes such as supernovae, flares and lightning, and twinkles, and schedule changes dissolve.",
        platform::reduce_motion_setting()
    ))
}

/// The lock screen still (SystemTab.swift's Lock Screen section). The wallpaper renders and sets
/// it; this shows how that went and asks it to set one now.
fn lock_screen_group(s: &mut Settings, c: &WallpaperConfig, cx: &mut Context<Settings>) -> Group {
    let lock = s.lock_state.clone();
    let mut rows = vec![s.toggle_row("lock-screen", "Use a still of this scene for the lock screen", c.lock_screen_still,
                                     |c, on| c.lock_screen_still = on, None, cx)];
    let status_text = |text: String| div().flex_1().text_size(px(12.0)).text_color(theme::secondary()).child(readable(text));
    if c.lock_screen_still {
        let styles = vec![("Dithered".to_string(), !c.lock_screen_smooth), ("Smooth".to_string(), c.lock_screen_smooth)];
        rows.push(s.segmented_row("lock-style", "Style", styles, |c, i| c.lock_screen_smooth = i == 1, cx));
        let running = s.wallpaper_running;
        let status = if lock.busy {
            "Rendering...".to_string()
        } else if !running {
            "Deep Field isn't running; the still is set once it starts.".to_string()
        } else {
            lock.status.clone()
        };
        let set_now = Button::new("lock-set-now")
            .label("Set Now")
            .small()
            .disabled(lock.busy || !running)
            .tooltip("Render the still and set it, replacing a picture you chose since")
            .on_click(|_, _, _| {
                let _ = std::fs::write(deepfield::lock_screen::request_path(), "");
            });
        rows.push(
            div().min_h(px(38.0)).py(px(6.0)).flex().items_center().gap(px(12.0)).child(status_text(status)).child(set_now)
                .into_any_element(),
        );
    } else if !lock.status.is_empty() {
        rows.push(div().py(px(8.0)).flex().child(status_text(lock.status.clone())).into_any_element());
    }
    Group::titled("Lock screen").rows(rows).footer(
        "The lock screen shows a picture, not the animation. Turning this off, or uninstalling, puts your own picture \
         back; Windows spotlight comes back as a fixed picture, so turn it on again in Settings > Personalization > \
         Lock screen.",
    )
}
