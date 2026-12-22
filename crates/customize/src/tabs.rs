//! The inspector's sections: Scene (SceneTab.swift with SceneColors and PlanetsGroup), Sky
//! (SkyTab.swift), Image (ImageTab.swift) and System (the parts of SystemTab.swift that apply
//! on Windows, plus start at login and the settings folder).

use std::rc::Rc;
use std::time::{Duration, Instant};

use deepfield::catalog::{control_attr, control_title};
use deepfield::text::text;
use deepfield::tr;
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
            let name = p.title();
            let p = Rc::new(p);
            Swatch { name, colors, selected, apply: Rc::new(move |c: &mut WallpaperConfig| p.apply(c)) }
        })
        .collect()
}

fn palette_swatches(c: &WallpaperConfig) -> Vec<Swatch> {
    palette_presets(&c.palette)
        .into_iter()
        .map(|(name, palette, colors)| Swatch {
            name: palette_title(name),
            colors,
            selected: c.palette == palette,
            apply: Rc::new(move |c: &mut WallpaperConfig| c.palette = palette),
        })
        .collect()
}

macro_rules! color {
    ($s:ident, $w:ident, $cx:ident, $($field:ident).+) => {
        $s.color_row(concat!($(stringify!($field), "."),+), control_title(concat!($(stringify!($field), "."),+)),
                     $s.config().$($field).+, |c, v| c.$($field).+ = v, $w, $cx)
    };
    // the label the attribute names instead of the usual one (`controls.ftl`)
    ($s:ident, $w:ident, $cx:ident, $label:literal, $($field:ident).+) => {
        $s.color_row(concat!($(stringify!($field), "."),+),
                     control_attr(concat!($(stringify!($field), "."),+), $label)
                         .unwrap_or_else(|| control_title(concat!($(stringify!($field), "."),+))),
                     $s.config().$($field).+, |c, v| c.$($field).+ = v, $w, $cx)
    };
}

// The labels and help of these come from the core (`control-<key>` in controls.ftl).
macro_rules! toggle {
    ($s:ident, $cx:ident, $field:ident) => {
        toggle!($s, $cx, $field, help: "help")
    };
    ($s:ident, $cx:ident, $field:ident, help: $help:literal) => {
        $s.toggle_row(stringify!($field), control_title(stringify!($field)), $s.config().$field, |c, v| c.$field = v,
                      control_attr(stringify!($field), $help), $cx)
    };
}

macro_rules! pick {
    ($s:ident, $cx:ident, $field:ident, $ty:ident, $name:expr) => {
        $s.picker_row(stringify!($field), control_title(stringify!($field)), $s.config().$field, $ty::ALL, $name,
                      |c, v| c.$field = v, control_attr(stringify!($field), "help"), $cx)
    };
}

macro_rules! freq {
    ($s:ident, $cx:ident, $field:ident) => {
        $s.frequency_row(stringify!($field), control_title(stringify!($field)), $s.config().$field, |c, v| c.$field = v,
                         control_attr(stringify!($field), "help"), $cx)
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
        Some(note) => tr!("customize-reset-scene-help-shared", note = note),
        None => text("customize-reset-scene-help").to_string(),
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
                        .label(text("customize-reset"))
                        // which scene it resets, as SceneTab.swift says it, the shown word first
                        .accessibility_label(tr!("customize-reset-scene", scene = scene.title()))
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
        groups.push(Group::titled(text("customize-colors")).rows(color_rows(s, &c, w, cx)).into_element());
    }
    if let Some(g) = events_group(s, &c, cx) {
        groups.push(g.into_element());
    }
    if scene.has_planets() {
        let collapsed = s.planets_collapsed;
        let mut g = Group::new(Some(collapsible(text("customize-planets"), collapsed, |s| &mut s.planets_collapsed, cx)));
        if !collapsed {
            g = g.rows(planet_rows(s, &c, w, cx)).footer(
                text("customize-planets-note"),
            );
        }
        groups.push(g.into_element());
    }
    // a scene that draws the real sky: its camera only goes where its own place and distance put it
    if !scene.draws_real_sky() {
        let collapsed = s.camera_collapsed;
        let mut cam = Group::new(Some(collapsible(text("customize-camera"), collapsed, |s| &mut s.camera_collapsed, cx)));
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
            star_picker(s, "binaryA", text("customize-star-a"), c.binary_stars[0], |c, v| c.binary_stars[0] = v, cx),
            star_picker(s, "binaryB", text("customize-star-b"), c.binary_stars[1], |c, v| c.binary_stars[1] = v, cx),
            s.slider_row(slider!("starSeparation", star_separation), w, cx),
            s.slider_row(slider!("starOrbitMinutes", star_orbit_minutes), w, cx),
        ],
        Trinary => vec![
            star_picker(s, "trinaryA", text("customize-inner-star-a"), c.trinary_stars[0], |c, v| c.trinary_stars[0] = v, cx),
            star_picker(s, "trinaryB", text("customize-inner-star-b"), c.trinary_stars[1], |c, v| c.trinary_stars[1] = v, cx),
            star_picker(s, "trinaryC", text("customize-outer-star"), c.trinary_stars[2], |c, v| c.trinary_stars[2] = v, cx),
            s.slider_row(slider!("starSeparation", star_separation), w, cx),
            s.slider_row(slider!("trinary.starOrbitMinutes", star_orbit_minutes), w, cx),
        ],
        TidalDisruption => vec![
            star_picker(s, "tdeStar", text("customize-star"), c.tde_star, |c, v| c.tde_star = v, cx),
            s.slider_row(slider!("tdeStarSize", tde_star_size), w, cx),
            s.slider_row(slider!("tdeStarDistance", tde_star_distance), w, cx),
            s.slider_row(slider!("tdeStreamBrightness", tde_stream_brightness), w, cx),
            s.slider_row(slider!("diskSpeed", disk_speed), w, cx),
            toggle!(s, cx, tde_jets),
        ],
        Pulsar => {
            let mut r = vec![
                s.slider_row(slider!("pulsarPeriod", pulsar_period), w, cx),
                s.slider_row(slider!("pulsarInclination", pulsar_inclination), w, cx),
                s.slider_row(slider!("pulsarAxisTilt", pulsar_axis_tilt), w, cx),
                pick!(s, cx, pulsar_beams, PulsarBeams, PulsarBeams::title),
            ];
            s.push_slider(&mut r, slider!("pulsarBeamWidth", pulsar_beam_width), w, cx);
            s.push_slider(&mut r, slider!("pulsarBeamIntensity", pulsar_beam_intensity), w, cx);
            s.push_slider(&mut r, slider!("pulsarBeamTrail", pulsar_beam_trail), w, cx);
            r.push(toggle!(s, cx, pulsar_field_lines));
            if control_shows(c, "pulsarFieldStyle") {
                r.push(pick!(s, cx, pulsar_field_style, PulsarFieldStyle, PulsarFieldStyle::title));
            }
            s.push_slider(&mut r, slider!("pulsarFieldIntensity", pulsar_field_intensity), w, cx);
            r.push(toggle!(s, cx, pulsar_ring));
            s.push_slider(&mut r, slider!("pulsarRingIntensity", pulsar_ring_intensity), w, cx);
            r.push(toggle!(s, cx, pulsar_nebula));
            s.push_slider(&mut r, slider!("pulsarNebulaIntensity", pulsar_nebula_intensity), w, cx);
            r
        }
        Nebula => vec![s.slider_row(slider!("nebulaFlow", nebula_flow), w, cx)],
        PlanetaryNebula => vec![
            s.slider_row(slider!("planetarySize", planetary_size), w, cx),
            s.slider_row(slider!("planetaryElongation", planetary_elongation), w, cx),
            s.slider_row(slider!("planetaryView", planetary_view), w, cx),
            s.slider_row(slider!("planetaryKnots", planetary_knots), w, cx),
            toggle!(s, cx, planetary_halo),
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
                toggle!(s, cx, earth_planets),
            ];
            s.push_slider(&mut r, slider!("earthPlanetSize", earth_planet_size), w, cx);
            if control_shows(c, "earthPlanetLabels") {
                r.push(toggle!(s, cx, earth_planet_labels));
            }
            r.push(toggle!(s, cx, earth_hide_sun_at_night));
            r.push(toggle!(s, cx, earth_marker));
            r
        }
        LiveMoon => {
            let mut r = vec![
                s.slider_row(slider!("liveMoonSize", live_moon_size), w, cx),
                s.slider_row(slider!("liveMoonX", live_moon_x), w, cx),
                toggle!(s, cx, live_moon_southern),
                s.slider_row(slider!("liveMoonEarthshine", live_moon_earthshine), w, cx),
                s.slider_row(slider!("liveMoonRelief", live_moon_relief), w, cx),
                s.slider_row(slider!("earthStars", earth_stars), w, cx),
                s.slider_row(slider!("earthMilkyWay", earth_milky_way), w, cx),
                toggle!(s, cx, earth_planets),
            ];
            if control_shows(c, "earthPlanetLabels") {
                r.push(toggle!(s, cx, earth_planet_labels));
            }
            r
        }
        EarthFromMoon => {
            let mut r = vec![
                s.slider_row(slider!("moonViewZoom", moon_view_zoom), w, cx),
                s.slider_row(slider!("moonViewEarthX", moon_view_earth_x), w, cx),
                s.slider_row(slider!("moonViewEarthshine", moon_view_earthshine), w, cx),
                s.slider_row(slider!("earthAtmosphere", earth_atmosphere), w, cx),
                s.slider_row(slider!("earthStars", earth_stars), w, cx),
                s.slider_row(slider!("earthMilkyWay", earth_milky_way), w, cx),
                toggle!(s, cx, earth_planets),
            ];
            s.push_slider(&mut r, slider!("earthPlanetSize", earth_planet_size), w, cx);
            if control_shows(c, "earthPlanetLabels") {
                r.push(toggle!(s, cx, earth_planet_labels));
            }
            r.push(toggle!(s, cx, earth_marker));
            r
        }
        GasGiant => vec![
            s.slider_row(slider!("gasWind", gas_wind), w, cx),
            s.slider_row(slider!("gasTurbulence", gas_turbulence), w, cx),
            s.slider_row(slider!("gasStormSize", gas_storm_size), w, cx),
            s.slider_row(slider!("gasDistance", gas_distance), w, cx),
            s.slider_row(slider!("gasSun", gas_sun), w, cx),
            s.slider_row(slider!("gasTilt", gas_tilt), w, cx),
            toggle!(s, cx, gas_moon),
            freq!(s, cx, gas_lightning),
        ],
        ProtoplanetaryDisk => vec![
            pick!(s, cx, proto_look, ProtoDiskLook, ProtoDiskLook::title),
            s.slider_row(slider!("protoView", proto_view), w, cx),
            s.slider_row(slider!("protoSlant", proto_slant), w, cx),
            s.slider_row(slider!("protoSize", proto_size), w, cx),
            s.stepper_row("protoGaps", tr!("customize-gaps", count = c.proto_gaps), c.proto_gaps, |c, v| c.proto_gaps = v,
                Some(text("customize-gaps.help")), cx),
            s.slider_row(slider!("protoGapWidth", proto_gap_width), w, cx),
            s.slider_row(slider!("protoFlaring", proto_flaring), w, cx),
            s.slider_row(slider!("protoOrbitSpeed", proto_orbit_speed), w, cx),
            toggle!(s, cx, proto_jets),
        ],
        NeutronMerger => vec![
            s.slider_row(slider!("mergerCycleMinutes", merger_cycle_minutes), w, cx),
            s.slider_row(slider!("mergerBrightness", merger_brightness), w, cx),
            s.slider_row(slider!("mergerGlow", merger_glow), w, cx),
            s.slider_row(slider!("mergerWaves", merger_waves), w, cx),
            s.slider_row(slider!("mergerView", merger_view), w, cx),
            toggle!(s, cx, merger_jet),
        ],
        BlackHoleMerger => {
            let current = Detection::ALL.iter().find(|d| d.matches(c)).map(|d| d.name).unwrap_or(text("customize-custom"));
            let mut options: Vec<(String, bool)> = Detection::ALL.iter().map(|d| (d.name.to_string(), d.name == current)).collect();
            options.push((text("customize-custom").into(), current == text("customize-custom")));
            let detection = s.menu_button("bbhDetection", text("customize-detection"), current.into(), options, |c, i| {
                if let Some(d) = Detection::ALL.get(i) {
                    d.apply(c);
                }
            }, cx);
            vec![
                row(text("customize-detection"), Some(text("customize-detection.help")), detection),
                pick!(s, cx, bbh_model, BlackHoleMergerModel, BlackHoleMergerModel::title),
                s.slider_row(slider!("bbhMassRatio", bbh_mass_ratio), w, cx),
                s.slider_row(slider!("bbhSpin", bbh_spin), w, cx),
                s.slider_row(slider!("bbhPrecession", bbh_precession), w, cx),
                s.slider_row(slider!("bbhKick", bbh_kick), w, cx),
                toggle!(s, cx, bbh_eccentric),
                toggle!(s, cx, bbh_chain),
                s.slider_row(slider!("bbhSpeed", bbh_speed), w, cx),
                s.slider_row(slider!("bbhCycleMinutes", bbh_cycle_minutes), w, cx),
                s.slider_row(slider!("bbhRingdown", bbh_ringdown), w, cx),
                s.slider_row(slider!("bbhLensing", bbh_lensing), w, cx),
                toggle!(s, cx, bbh_galaxy),
                toggle!(s, cx, bbh_trace),
                s.slider_row(slider!("bbhWaves", bbh_waves), w, cx),
                s.slider_row(slider!("bbhView", bbh_view), w, cx),
            ]
        }
        DysonSwarm => vec![
            star_picker(s, "dysonStar", text("customize-star"), c.dyson_star, |c, v| c.dyson_star = v, cx),
            s.slider_row(slider!("dysonDensity", dyson_density), w, cx),
            s.stepper_row("dysonRings", tr!("customize-dyson-rings", count = c.dyson_rings), c.dyson_rings, |c, v| c.dyson_rings = v, None, cx),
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
            toggle!(s, cx, rogue_moon),
        ],
        Eclipse => {
            let mut r = vec![pick!(s, cx, eclipse_motion, EclipseMotion, EclipseMotion::title)];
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
            star_picker(s, "closeStar", text("customize-star"), c.close_star, |c, v| c.close_star = v, cx),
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
            let mut r = vec![pick!(s, cx, galaxy_type, GalaxyType, GalaxyType::title)];
            if control_shows(c, "galaxyArms") {
                r.push(s.stepper_row("galaxyArms", tr!("customize-spiral-arms", count = c.galaxy_arms), c.galaxy_arms,
                    |c, v| c.galaxy_arms = v, None, cx));
            }
            s.push_slider(&mut r, slider!("galaxyPitch", galaxy_pitch), w, cx);
            r.push(s.slider_row(slider!("galaxySize", galaxy_size), w, cx));
            r.push(s.slider_row(slider!("galaxyRotationMinutes", galaxy_rotation_minutes), w, cx));
            r.push(if c.dark_matter {
                toggle!(s, cx, dark_matter)
            } else {
                toggle!(s, cx, dark_matter, help: "help-off")
            });
            r
        }
    }
}

/// The scenes with groups of their own below the first: rings and moons, Earth and view, ground
/// and air, framing.
/// Live Earth's groups beyond its Scene rows, which Earth from the Moon shares: the place (when
/// `with_place`), the time, the live data and the night side.
fn live_earth_groups(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>,
                     with_place: bool) -> Vec<Group> {
    let mut live = vec![toggle!(s, cx, earth_clouds)];
    s.push_slider(&mut live, slider!("earthCloudAmount", earth_cloud_amount), w, cx);
    live.push(toggle!(s, cx, earth_aurora));
    s.push_slider(&mut live, slider!("earthAuroraBrightness", earth_aurora_brightness), w, cx);
    s.push_slider(&mut live, slider!("earthAuroraSpeed", earth_aurora_speed), w, cx);
    // LiveEarthSections.swift's Place: this PC's location, kept up to date by the
    // wallpaper, or a place set by hand
    let mut place = vec![toggle!(s, cx, home_from_device)];
    let location = s.location_state.clone();
    let running = s.wallpaper_running;
    if c.home_from_device {
        let updating = location.updating && running;
        let mut coords = format!("{}, {}", deepfield::sliders::Format::Latitude.text(c.home_latitude),
            deepfield::sliders::Format::Longitude.text(c.home_longitude));
        if updating {
            coords.push_str("  ");
            coords.push_str(text("customize-location-updating"));
        }
        let update = Button::new("location-update")
            .label(text("customize-location-update"))
            .small()
            .disabled(updating || !running)
            .tooltip(text("customize-location-update.help"))
            .accessibility_label(text("customize-location-update.label"))
            .on_click(|_, _, _| {
                let _ = std::fs::write(platform::location_request_path(), "");
            });
        let control = div().flex().items_center().gap(px(12.0))
            .child(div().text_color(theme::secondary()).child(crate::controls::readable(coords)))
            .child(update);
        place.push(row(text("customize-location"), None, control));
    } else {
        place.push(s.slider_row(slider!("homeLatitude", home_latitude), w, cx));
        place.push(s.slider_row(slider!("homeLongitude", home_longitude), w, cx));
    }
    let footer = match (&location.problem, c.home_from_device, running) {
        (_, true, false) => text("customize-location-not-running").to_string(),
        (Some(problem), true, true) => problem.clone(),
        _ => text("customize-location-note").to_string(),
    };
    let mut groups = vec![];
    if with_place {
        groups.push(Group::titled(text("customize-place")).rows(place).footer(footer));
    }
    groups.extend([
        time_group(s, c, w, cx),
        Group::titled(text("customize-live-data")).rows(live)
            .footer(text("customize-live-data-note")),
        Group::titled(text("customize-night-side")).rows(vec![
            s.slider_row(slider!("earthCityLights", earth_city_lights), w, cx),
            s.slider_row(slider!("earthMoonlight", earth_moonlight), w, cx),
        ]),
    ]);
    groups
}

/// LiveEarthSections.swift's Time: the real clock, or one moment held, with what the moment
/// shows in the footer. Live Moon has only this group.
fn time_group(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Group {
    let mut time = vec![s.toggle_row("earthFreezeTime", text("customize-freeze-time"), c.earth_freeze_time, |c, on| {
        // only the switch freezes at now: a preset or an outside change keeps its moment
        if on && !c.earth_freeze_time {
            c.earth_frozen_time = deepfield::scenes::live_earth::now().round();
        }
        c.earth_freeze_time = on;
    }, None, cx)];
    if control_shows(c, "earthFrozenTime") {
        time.push(s.moment_row(c.earth_frozen_time, w, cx));
    }
    Group::titled(text("customize-time")).rows(time).footer(deepfield::catalog::live_earth_sky_note(c, deepfield::scenes::live_earth::now()))
}

fn extra_groups(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Vec<Group> {
    use SceneKind::*;
    match c.scene {
        RingedPlanet => {
            let mut rings = vec![pick!(s, cx, ringed_ring_style, RingStyle, RingStyle::title)];
            s.push_slider(&mut rings, slider!("ringedRingWidth", ringed_ring_width), w, cx);
            s.push_slider(&mut rings, slider!("ringedRingDensity", ringed_ring_density), w, cx);
            if control_shows(c, "ringedSpokes") {
                rings.push(toggle!(s, cx, ringed_spokes));
            }
            rings.push(s.slider_row(slider!("ringedTilt", ringed_tilt), w, cx));
            rings.push(s.slider_row(slider!("ringedRoll", ringed_roll), w, cx));
            let lighting = vec![
                s.slider_row(slider!("ringedSun", ringed_sun), w, cx),
                s.slider_row(slider!("ringedSunHeight", ringed_sun_height), w, cx),
            ];
            let mut moons = vec![s.stepper_row("ringedMoonCount", tr!("customize-moons-count", count = c.ringed_moon_count), c.ringed_moon_count,
                |c, v| c.ringed_moon_count = v, None, cx)];
            s.push_slider(&mut moons, slider!("ringedMoonSize", ringed_moon_size), w, cx);
            s.push_slider(&mut moons, slider!("ringedMoonSpeed", ringed_moon_speed), w, cx);
            vec![Group::titled(text("customize-rings")).rows(rings), Group::titled(text("customize-lighting")).rows(lighting), Group::titled(text("customize-moons")).rows(moons)]
        }
        AuroraOrbit => vec![
            Group::titled(text("customize-earth")).rows(vec![
                s.slider_row(slider!("auroraCityLights", aurora_city_lights), w, cx),
                s.slider_row(slider!("auroraClouds", aurora_clouds), w, cx),
                s.slider_row(slider!("auroraMoonlight", aurora_moonlight), w, cx),
                freq!(s, cx, aurora_lightning),
            ]),
            Group::titled(text("customize-view")).rows(vec![
                s.slider_row(slider!("auroraAltitude", aurora_altitude), w, cx),
                s.slider_row(slider!("auroraHorizon", aurora_horizon), w, cx),
                s.slider_row(slider!("auroraDrift", aurora_drift), w, cx),
                s.slider_row(slider!("auroraSunrise", aurora_sunrise), w, cx),
            ]),
        ],
        LiveEarth => live_earth_groups(s, c, w, cx, true),
        // the place on Earth only matters for its marker
        EarthFromMoon => live_earth_groups(s, c, w, cx, c.earth_marker),
        LiveMoon => vec![time_group(s, c, w, cx)],
        Eclipse => {
            let mut ground = vec![toggle!(s, cx, eclipse_landscape)];
            if control_shows(c, "eclipseWorld") {
                ground.push(pick!(s, cx, eclipse_world, EclipseWorld, EclipseWorld::title));
            }
            let mut sky = vec![pick!(s, cx, eclipse_sky_body, EclipseSkyBody, EclipseSkyBody::title)];
            s.push_slider(&mut sky, slider!("eclipsePlanetSize", eclipse_planet_size), w, cx);
            s.push_slider(&mut sky, slider!("eclipsePlanetX", eclipse_planet_x), w, cx);
            s.push_slider(&mut sky, slider!("eclipsePlanetY", eclipse_planet_y), w, cx);
            let mut air = vec![toggle!(s, cx, eclipse_atmosphere)];
            if control_shows(c, "eclipseAir") {
                let current = EclipseAirPreset::ALL.iter().find(|p| p.matches(c)).map(|p| p.name()).unwrap_or(text("customize-custom"));
                let mut options: Vec<(String, bool)> = EclipseAirPreset::ALL.iter().map(|p| (p.name().to_string(), p.name() == current)).collect();
                options.push((text("customize-custom").into(), current == text("customize-custom")));
                let menu = s.menu_button("eclipseAir", text("customize-composition"), current.into(), options, |c, i| {
                    if let Some(p) = EclipseAirPreset::ALL.get(i) {
                        p.apply(c);
                    }
                }, cx);
                air.push(row(text("customize-composition"), None, menu));
                air.push(color!(s, w, cx, eclipse_air_color));
            }
            s.push_slider(&mut air, slider!("eclipseAirDensity", eclipse_air_density), w, cx);
            s.push_slider(&mut air, slider!("eclipseAirHaze", eclipse_air_haze), w, cx);
            s.push_slider(&mut air, slider!("eclipseClouds", eclipse_clouds), w, cx);
            vec![Group::titled(text("customize-ground")).rows(ground), Group::titled(text("customize-in-the-sky")).rows(sky), Group::titled(text("customize-air")).rows(air)]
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
            vec![Group::titled(text("customize-framing")).rows(vec![
                s.slider_row(slider!("starZoom", star_zoom), w, cx),
                s.slider_row(slider!("starCenterX", star_center_x), w, cx),
                s.slider_row(slider!("starLimbY", star_limb_y), w, cx),
                s.buttons_row(text("customize-framing"), vec![
                    (text("customize-framing-whole-star"), frame(0.45, 0.0, 0.8)),
                    (text("customize-framing-limb"), frame(1.0, -0.15, 0.12)),
                    (text("customize-framing-close-up"), frame(3.0, -0.1, -0.2)),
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
            color!(s, w, cx, palette.receding),
            color!(s, w, cx, palette.approaching),
            color!(s, w, cx, palette.core),
        ]
    };
    match c.scene {
        BlackHole => {
            r.extend(disk(s, w, cx));
            r.push(color!(s, w, cx, palette.ring));
        }
        TidalDisruption => {
            r.push(pick!(s, cx, tde_disk_colors, TdeDiskColors, TdeDiskColors::title));
            if shows("palette.core") {
                r.extend(disk(s, w, cx));
            }
            r.push(color!(s, w, cx, palette.ring));
            if shows("tdeJetColor") {
                r.push(color!(s, w, cx, tde_jet_color));
            }
        }
        Wormhole => {
            r.push(color!(s, w, cx, "wormhole", palette.ring));
            r.push(color!(s, w, cx, palette.far_a));
            r.push(color!(s, w, cx, palette.far_b));
        }
        Galaxy => {
            r.push(color!(s, w, cx, palette.galaxy_core));
            r.push(color!(s, w, cx, palette.galaxy_arms));
            r.push(color!(s, w, cx, palette.galaxy_nebula));
            r.push(color!(s, w, cx, palette.galaxy_dust));
        }
        Pulsar => {
            if shows("pulsarBeamColor") {
                r.push(color!(s, w, cx, pulsar_beam_color));
            }
            if shows("pulsarFieldColor") {
                r.push(color!(s, w, cx, pulsar_field_color));
            }
            if shows("pulsarRingColor") {
                r.push(color!(s, w, cx, pulsar_ring_color));
            }
            if shows("pulsarNebulaColor") {
                r.push(color!(s, w, cx, pulsar_nebula_color));
            }
        }
        GasGiant => {
            r.push(color!(s, w, cx, gas_zone));
            r.push(color!(s, w, cx, gas_belt));
            r.push(color!(s, w, cx, gas_storm));
        }
        ProtoplanetaryDisk => {
            r.push(color!(s, w, cx, proto_dust_color));
            r.push(color!(s, w, cx, proto_gas_color));
            r.push(color!(s, w, cx, proto_star_color));
            if shows("protoJetColor") {
                r.push(color!(s, w, cx, proto_jet_color));
            }
        }
        BlackHoleMerger => {
            r.push(color!(s, w, cx, bbh_ring_color));
            if shows("bbhHot") {
                let gas = c.bbh_model != BlackHoleMergerModel::Intermediate;
                r.push(if gas { color!(s, w, cx, bbh_hot) } else { color!(s, w, cx, "stars", bbh_hot) });
                r.push(if gas { color!(s, w, cx, bbh_cool) } else { color!(s, w, cx, "stars", bbh_cool) });
            }
        }
        NeutronMerger => {
            r.push(color!(s, w, cx, merger_star_color));
            r.push(color!(s, w, cx, merger_hot));
            r.push(color!(s, w, cx, merger_cool));
        }
        DysonSwarm => {
            r.push(color!(s, w, cx, dyson_panel_a));
            r.push(color!(s, w, cx, dyson_panel_b));
            r.push(color!(s, w, cx, dyson_heat));
        }
        RoguePlanet => {
            r.push(color!(s, w, cx, rogue_aurora_low));
            r.push(color!(s, w, cx, rogue_aurora_high));
            r.push(color!(s, w, cx, rogue_rift_color));
        }
        Eclipse => {
            r.push(color!(s, w, cx, eclipse_corona_color));
            r.push(color!(s, w, cx, eclipse_prominence_color));
            if shows("eclipseGroundColor") {
                r.push(color!(s, w, cx, eclipse_ground_color));
            }
            if shows("eclipsePlanetColor") {
                r.push(color!(s, w, cx, eclipse_planet_color));
            }
        }
        AuroraOrbit => {
            r.push(color!(s, w, cx, aurora_green));
            r.push(color!(s, w, cx, aurora_red));
            r.push(color!(s, w, cx, aurora_fringe));
            r.push(color!(s, w, cx, aurora_city_color));
        }
        RingedPlanet => {
            r.push(color!(s, w, cx, ringed_band_light));
            r.push(color!(s, w, cx, ringed_band_dark));
            if shows("ringedRingColor") {
                r.push(color!(s, w, cx, ringed_ring_color));
            }
        }
        PlanetaryNebula => {
            r.push(color!(s, w, cx, planetary_inner_color));
            r.push(color!(s, w, cx, planetary_rim_color));
            if shows("planetaryHaloColor") {
                r.push(color!(s, w, cx, planetary_halo_color));
            }
        }
        Comet => {
            r.push(color!(s, w, cx, comet_ion_color));
            r.push(color!(s, w, cx, comet_dust_color));
        }
        Nebula => {
            r.push(color!(s, w, cx, nebula_ha));
            r.push(color!(s, w, cx, nebula_oiii));
            r.push(color!(s, w, cx, nebula_sii));
        }
        Quasar => {
            r.push(color!(s, w, cx, quasar_jet_color));
            r.push(color!(s, w, cx, quasar_lobe_color));
        }
        Binary | Trinary | StellarSurface | LiveEarth | EarthFromMoon | LiveMoon => {}
    }
    r
}

/// The scene's own occasional events: how often they happen, and Show Me buttons that start one
/// in the running wallpaper (through demo.json).
fn events_group(s: &mut Settings, c: &WallpaperConfig, cx: &mut Context<Settings>) -> Option<Group> {
    use deepfield::events::*;
    use SceneKind::*;
    let g = Group::titled(text("customize-events"));
    let cycle = text("customize-merger-cycle-note");
    Some(match c.scene {
        Comet => g.row(freq!(s, cx, comet_events))
            .row(s.demo_grid(&[(text("event-outburst"), COMET_OUTBURST), (text("event-tail-disconnection"), TAIL_DISCONNECT)], cx)),
        StellarSurface => g.row(freq!(s, cx, star_flares)).row(s.demo_grid(&[
            (text("event-flare"), STELLAR_FLARE), (text("event-surge"), SURGE), (text("event-prominence-eruption"), PROMINENCE_ERUPTION),
            (text("event-coronal-mass-ejection"), CORONAL_EJECTION),
        ], cx)),
        GasGiant => g.row(freq!(s, cx, gas_events)).row(s.demo_grid(&[(text("event-comet-impact"), COMET_IMPACT)], cx)),
        ProtoplanetaryDisk => g.row(freq!(s, cx, proto_events))
            .row(s.demo_grid(&[(text("event-outburst"), ACCRETION_OUTBURST)], cx)),
        BlackHoleMerger => g.row(s.demo_grid(&[(text("event-merger"), BLACK_HOLE_MERGER)], cx)).footer(cycle),
        NeutronMerger => g.row(s.demo_grid(&[(text("event-merger"), NEUTRON_MERGER)], cx)).footer(cycle),
        DysonSwarm => g.row(freq!(s, cx, dyson_events))
            .row(s.demo_grid(&[(text("event-reorientation-wave"), SWARM_WAVE)], cx)),
        RoguePlanet => g.row(freq!(s, cx, rogue_events))
            .row(s.demo_grid(&[(text("event-star-glint"), STAR_GLINT)], cx)),
        Eclipse => g.row(freq!(s, cx, eclipse_events)).row(s.demo_grid(&[(text("event-eruption"), ECLIPSE_ERUPTION)], cx))
            .footer(if c.eclipse_motion == EclipseMotion::Cycle {
                text("customize-eclipse-cycle-note")
            } else {
                text("customize-eclipse-held-note")
            }),
        AuroraOrbit => g.row(freq!(s, cx, aurora_events)).row(s.demo_grid(&[(text("event-substorm"), SUBSTORM)], cx)),
        RingedPlanet => g.row(freq!(s, cx, ringed_events))
            .row(s.demo_grid(&[(text("event-white-storm"), WHITE_STORM)], cx)),
        PlanetaryNebula => g.row(freq!(s, cx, planetary_events))
            .row(s.demo_grid(&[(text("event-shell-ejection"), SHELL_EJECTION)], cx)),
        Quasar => g.row(freq!(s, cx, quasar_events)).row(s.demo_grid(&[(text("event-flare"), QUASAR_FLARE)], cx)),
        Wormhole => g.row(freq!(s, cx, wormhole_events)).row(s.demo_grid(&[
            (text("event-infall"), INFALL), (text("event-emergence"), EMERGENCE), (text("event-rim-flare"), THROAT_FLARE), (text("event-far-side-supernova"), FAR_SUPERNOVA),
        ], cx)),
        _ => return None,
    })
}

fn planet_rows(s: &mut Settings, c: &WallpaperConfig, w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    vec![
        s.stepper_row("planetCount", tr!("customize-planet-count", count = c.planet_count), c.planet_count, |c, v| c.planet_count = v, None, cx),
        s.slider_row(slider!("planetSize", planet_size), w, cx),
        s.slider_row(slider!("planetOrbitMinutes", planet_orbit_minutes), w, cx),
        s.buttons_row(text("customize-arrangement"), vec![(
            text("customize-shuffle"),
            Rc::new(|s: &mut Settings, cx: &mut Context<Settings>| s.edit(cx, |c| c.planet_seed += 1)),
        )], cx),
        toggle!(s, cx, planet_rings),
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
        let note = tr!("customize-real-sky-note", scene = c.scene.title());
        let body = div().text_size(px(12.5)).text_color(theme::secondary()).child(readable(note));
        return vec![Group::new(None).row(body.into_any_element()).into_element()];
    }
    let mut seed_buttons: Vec<(&'static str, Rc<dyn Fn(&mut Settings, &mut Context<Settings>)>)> = vec![(
        text("customize-randomize"),
        Rc::new(|s: &mut Settings, cx: &mut Context<Settings>| {
            let n = random_seed(999_999);
            s.edit(cx, |c| c.sky_seed = n)
        }),
    )];
    if c.sky_seed != 0 {
        seed_buttons.push((text("customize-original"), Rc::new(|s: &mut Settings, cx: &mut Context<Settings>| s.edit(cx, |c| c.sky_seed = 0))));
    }
    let seed_label = if c.sky_seed == 0 { text("customize-star-field-original").to_string() } else { tr!("customize-star-field", seed = c.sky_seed) };
    let background = Group::titled(text("customize-background")).rows(vec![
        s.slider_row(slider!("starDensity", star_density), w, cx),
        s.slider_row(slider!("nebula", nebula), w, cx),
        toggle!(s, cx, galaxies),
        toggle!(s, cx, milky_way),
        s.buttons_row(seed_label, seed_buttons, cx),
    ]);
    let colors = Group::titled(text("customize-colors")).rows(vec![
        color!(s, w, cx, palette.nebula_a),
        color!(s, w, cx, palette.nebula_b),
        color!(s, w, cx, palette.galaxy),
        color!(s, w, cx, palette.star_warm),
        color!(s, w, cx, palette.star_cool),
    ]);
    let mut events = vec![freq!(s, cx, twinkles)];
    s.push_slider(&mut events, slider!("twinkleBrightness", twinkle_brightness), w, cx);
    s.push_slider(&mut events, slider!("twinkleSpeed", twinkle_speed), w, cx);
    events.push(toggle!(s, cx, pulsars));
    events.push(s.frequency_demo_row("supernovae", text("customize-supernovae"), c.supernovae, |c, v| c.supernovae = v,
                                     deepfield::events::SUPERNOVA, text("event-supernova"), cx));
    events.push(s.frequency_demo_row("comets", text("customize-comets"), c.comets, |c, v| c.comets = v, deepfield::events::COMET, text("event-comet"), cx));
    let events = Group::titled(text("customize-events")).rows(events).footer(
        text("customize-sky-events-note"),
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
        tr!("customize-separate", scene = scene.title()),
        own,
        |c, on| c.set_has_own_image(on),
        Some(text("customize-separate.help")),
        cx,
    );
    let sep = Group::new(None).row(separate).footer(if own {
        tr!("customize-separate-on", scene = scene.title())
    } else {
        text("customize-separate-off").to_string()
    });

    let tone_header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(group_header(text("customize-tone")))
        .child(
            Button::new("reset-image")
                .label(text("customize-reset"))
                .accessibility_label(text("customize-reset-image"))
                .xsmall()
                .tooltip(text("customize-reset-image.help"))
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
        .footer(text("customize-tone-note"));

    let mut glow = vec![s.slider_row(slider!("bloom", bloom), w, cx)];
    s.push_slider(&mut glow, slider!("bloomRadius", bloom_radius), w, cx);
    s.push_slider(&mut glow, slider!("bloomThreshold", bloom_threshold), w, cx);
    let glow = Group::titled(text("customize-glow")).rows(glow).footer(text("customize-glow-note"));

    const SIZES: [i64; 6] = PIXEL_SIZES;
    let pixel = s.segmented_row(
        "pixelSize",
        text("phone-pixel-size"),
        SIZES.iter().map(|n| (tr!("tray-pixels", size = *n), *n == c.pixel_size)).collect(),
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
        text("customize-levels"),
        levels.iter().map(|n| (n.to_string(), *n == c.levels)).collect(),
        move |c, i| c.levels = lv[i],
        cx,
    );
    let dither = pick!(s, cx, dither, DitherPattern, DitherPattern::title);
    let pixels = Group::titled(text("customize-pixels")).rows(vec![pixel, levels_row, dither]);
    vec![sep.into_element(), tone.into_element(), glow.into_element(), pixels.into_element()]
}

// MARK: System

pub fn system_tab(s: &mut Settings, _w: &mut Window, cx: &mut Context<Settings>) -> Rows {
    let c = s.config().clone();
    let rates = platform::frame_rate_choices(&s.display_rates, c.fps);
    let items: Vec<(String, bool)> = rates.iter().map(|n| (tr!("customize-fps", fps = *n), *n == c.fps)).collect();
    let picked = rates.clone();
    // the rates follow the displays, often too many for the row's segments
    let menu = s.menu_button("fps", text("customize-frame-rate"), tr!("customize-fps", fps = c.fps), items, move |c, i| c.fps = picked[i], cx);
    let fps = row(text("customize-frame-rate"), None, menu);
    let performance = Group::titled(text("customize-performance")).row(fps).footer(platform::performance_note());

    let motion = reduce_motion_group(s, &c, cx);
    let lock_screen = lock_screen_group(s, &c, cx);

    // the tray menu's Show on Desktop, here too since Windows often hides the tray icon
    let desktop_switch = gpui_kit::component::switch::Switch::new("on-desktop")
        .accessibility_label(text("tray-show-on-desktop"))
        .checked(s.on_desktop)
        .color(theme::accent())
        .on_click(cx.listener(|this: &mut Settings, on: &bool, _, cx| this.switch_on_desktop(*on, cx)));
    let desktop = Group::titled(text("customize-desktop"))
        .row(row(text("tray-show-on-desktop"), None, desktop_switch))
        .footer(text("customize-desktop-note"));

    let login = s.login_item;
    let login_switch = gpui_kit::component::switch::Switch::new("login-item")
        .accessibility_label(text("welcome-login"))
        .checked(login)
        .color(theme::accent())
        .on_click(cx.listener(|this: &mut Settings, on: &bool, _, cx| {
            match platform::set_login_item(*on) {
                Ok(()) => this.login_item = *on,
                Err(e) => this.flash(tr!("welcome-login-failed", error = &e.to_string())),
            }
            this.login_item = platform::login_item().is_some();
            cx.notify();
        }));
    let startup = Group::titled(text("customize-startup"))
        .row(row(text("welcome-login"), None, login_switch))
        .footer(text("customize-startup-note"));

    let path = s.store.path().clone();
    let folder = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let open_folder = Button::new("open-folder").label(text("customize-open-folder")).small().on_click(move |_, _, _| platform::open(&folder));
    let p2 = path.clone();
    let open_file = Button::new("open-file").label(text("customize-edit-file")).small().on_click(move |_, _, _| {
        platform::edit_text(&p2);
    });
    let files = Group::titled(text("customize-settings-file"))
        .row(row("config.json", None, div().flex().gap(px(6.0)).child(open_folder).child(open_file)))
        .footer(tr!("customize-settings-file-note", path = &path.display().to_string()));

    let confirming = s.confirm_reset_until.is_some();
    let reset = Button::new("reset-all")
        .label(if confirming { text("customize-reset-all-confirm") } else { text("customize-reset-all") })
        .small()
        .when(confirming, |b| b.danger())
        .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| {
            if this.confirm_reset_until.is_some() {
                this.confirm_reset_until = None;
                this.edit(cx, |c| *c = WallpaperConfig::default());
                this.flash(text("customize-reset-all-done"));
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
    let picker = s.segmented_row("reduce-motion", text("customize-reduce-motion-picker"), items,
                                 |c, i| c.reduce_motion = ReduceMotion::ALL[i], cx);
    let now = match (s.system_reduce_motion, c.reduce_motion) {
        (false, _) => text("customize-reduce-motion-off"),
        (true, ReduceMotion::Calm) => text("customize-reduce-motion-calm"),
        (true, ReduceMotion::Still) => text("customize-reduce-motion-still"),
        (true, ReduceMotion::Ignore) => text("customize-reduce-motion-ignore"),
    };
    Group::titled(text("customize-reduce-motion")).row(picker).footer(format!(
        "{now} {}",
        tr!("customize-reduce-motion-note", setting = platform::reduce_motion_setting())
    ))
}

/// The lock screen still (SystemTab.swift's Lock Screen section). The wallpaper renders and sets
/// it; this shows how that went and asks it to set one now.
fn lock_screen_group(s: &mut Settings, c: &WallpaperConfig, cx: &mut Context<Settings>) -> Group {
    let lock = s.lock_state.clone();
    let mut rows = vec![s.toggle_row("lock-screen", text("customize-lock-screen"), c.lock_screen_still,
                                     |c, on| c.lock_screen_still = on, None, cx)];
    let status_text = |text: String| div().flex_1().text_size(px(12.0)).text_color(theme::secondary()).child(readable(text));
    if c.lock_screen_still {
        let styles = vec![(text("phone-dithered").to_string(), !c.lock_screen_smooth), (text("phone-smooth").to_string(), c.lock_screen_smooth)];
        rows.push(s.segmented_row("lock-style", text("phone-style"), styles, |c, i| c.lock_screen_smooth = i == 1, cx));
        let running = s.wallpaper_running;
        let status = if lock.busy {
            text("customize-lock-screen-rendering").to_string()
        } else if !running {
            text("customize-lock-screen-not-running").to_string()
        } else {
            lock.status.clone()
        };
        let set_now = Button::new("lock-set-now")
            .label(text("customize-lock-screen-set-now"))
            .small()
            .disabled(lock.busy || !running)
            .tooltip(text("customize-lock-screen-set-now.help"))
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
    Group::titled(text("customize-lock-screen-title")).rows(rows).footer(text("customize-lock-screen-note"))
}
