//! Each scene's render recipe: the fragment function that draws it, the kernel that bakes its
//! rays, and which bake textures it keeps, in what format. Both renderers read it (the Mac's
//! through `df_render_recipes`), and render-wgpu's tests check the shader translator's entry list
//! against it, so a new scene is named here once.

use serde::Serialize;

use crate::config::{SceneKind, WallpaperConfig};
use crate::scene_params::needs_shells;

/// A bake texture slot, numbered as the shaders' texture indices (Metal `[[texture(n)]]`, WGSL
/// `@binding(n)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BakeSlot {
    HitA = 0,
    HitB,
    Sky,
    Shell0P,
    Shell0D,
    Shell1P,
    Shell1D,
    Dir,
    Info,
    StarId,
}

impl BakeSlot {
    pub const ALL: [BakeSlot; 10] = [
        BakeSlot::HitA, BakeSlot::HitB, BakeSlot::Sky, BakeSlot::Shell0P, BakeSlot::Shell0D,
        BakeSlot::Shell1P, BakeSlot::Shell1D, BakeSlot::Dir, BakeSlot::Info, BakeSlot::StarId,
    ];
}

/// The smallest texture format that holds what a scene keeps in a slot, named as Metal names it.
/// The Mac stores each slot at this format. WebGPU can't write 16-bit normalized textures from a
/// compute shader, so the Windows port keeps one wide format per slot and reads only whether the
/// slot is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BakeFormat {
    Rgba32Float,
    Rgba16Float,
    Rgba16Unorm,
    Rgba16Snorm,
    Rg16Snorm,
    R32Float,
    R16Uint,
}

/// How a scene is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RenderRecipe {
    /// Its fragment function.
    pub fragment: &'static str,
    /// The compute kernel that traces its rays.
    pub bake: &'static str,
    /// Each `BakeSlot`'s format, None where the scene doesn't use it (a placeholder is bound).
    pub slots: [Option<BakeFormat>; 10],
}

impl SceneKind {
    /// The scene's fragment function.
    pub fn fragment_entry(self) -> &'static str {
        use SceneKind::*;
        match self {
            BlackHole | Wormhole => "lensedFragment",
            TidalDisruption => "tdeFragment",
            Binary | Trinary => "systemFragment",
            Galaxy => "galaxyFragment",
            Pulsar => "pulsarFragment",
            Nebula => "nebulaFragment",
            Comet => "cometFragment",
            StellarSurface => "stellarFragment",
            PlanetaryNebula => "planetaryFragment",
            RingedPlanet => "ringedFragment",
            AuroraOrbit => "auroraFragment",
            LiveEarth => "liveEarthFragment",
            EarthFromMoon => "earthFromMoonFragment",
            LiveMoon => "liveMoonFragment",
            GasGiant => "gasGiantFragment",
            ProtoplanetaryDisk => "protoDiskFragment",
            NeutronMerger => "neutronMergerFragment",
            BlackHoleMerger => "blackHoleMergerFragment",
            DysonSwarm => "dysonFragment",
            RoguePlanet => "rogueFragment",
            Eclipse => "eclipseFragment",
            Quasar => "quasarFragment",
        }
    }

    /// The kernel that bakes the scene's rays: through a black hole's spacetime, a wormhole's,
    /// the nebula's volume, or straight lines.
    pub fn bake_entry(self) -> &'static str {
        use SceneKind::*;
        match self {
            BlackHole | TidalDisruption => "bakeBlackHole",
            Wormhole => "bakeWormhole",
            Nebula => "bakeNebula",
            _ => "bakeFlat",
        }
    }

    /// The scene's recipe; `shells` is whether its bake records the planets' orbit-shell
    /// crossings (`needs_shells`). Ray hits keep float32, since radii and angles feed fine noise;
    /// directions and shell crossing angles are 16-bit fixed point (well under a pixel), the sky
    /// scalars half floats. The nebula keeps two slices of its glow in the hit slots, and the
    /// tidal disruption keeps its stream and star in the shell position and info slots.
    pub fn render_recipe(self, shells: bool) -> RenderRecipe {
        use BakeFormat::*;
        let lens = self.lensing();
        let tde = self == SceneKind::TidalDisruption;
        let slots = BakeSlot::ALL.map(|slot| match slot {
            BakeSlot::HitA | BakeSlot::HitB if lens == 1.0 => Some(Rgba32Float),
            BakeSlot::HitA | BakeSlot::HitB => (self == SceneKind::Nebula).then_some(Rgba16Float),
            BakeSlot::Sky => Some(Rgba16Float),
            BakeSlot::Shell0P | BakeSlot::Shell1P if shells => Some(Rgba16Unorm),
            BakeSlot::Shell0P | BakeSlot::Shell1P => tde.then_some(Rgba16Float),
            BakeSlot::Shell0D | BakeSlot::Shell1D => shells.then_some(Rgba16Snorm),
            BakeSlot::Dir => Some(Rg16Snorm),
            BakeSlot::Info if lens > 0.0 => Some(if tde { Rgba32Float } else { R32Float }),
            BakeSlot::Info => None,
            BakeSlot::StarId => Some(R16Uint),
        });
        RenderRecipe { fragment: self.fragment_entry(), bake: self.bake_entry(), slots }
    }
}

/// The recipe a config is drawn with.
pub fn recipe_for(c: &WallpaperConfig) -> RenderRecipe {
    c.scene.render_recipe(needs_shells(c))
}

/// Every fragment function some scene uses, each once, in scene order.
pub fn fragment_entries() -> Vec<&'static str> {
    unique(SceneKind::ALL.iter().map(|s| s.fragment_entry()))
}

/// Every bake kernel some scene uses, each once, in scene order.
pub fn bake_entries() -> Vec<&'static str> {
    unique(SceneKind::ALL.iter().map(|s| s.bake_entry()))
}

fn unique(names: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for n in names {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use BakeFormat::*;

    /// The bake tables the Mac kept before the recipe moved here (Renderer.swift's bake pipelines
    /// and `formats(for:)`), so every scene bakes as it did.
    fn old_mac(scene: SceneKind, shells: bool) -> (&'static str, [Option<BakeFormat>; 10]) {
        use SceneKind::*;
        let bake = match scene {
            BlackHole | TidalDisruption => "bakeBlackHole",
            Wormhole => "bakeWormhole",
            Nebula => "bakeNebula",
            _ => "bakeFlat",
        };
        let lens = scene.lensing();
        let tde = scene == TidalDisruption;
        let formats = [
            if lens == 1.0 { Some(Rgba32Float) } else if scene == Nebula { Some(Rgba16Float) } else { None },
            if lens == 1.0 { Some(Rgba32Float) } else if scene == Nebula { Some(Rgba16Float) } else { None },
            Some(Rgba16Float),
            if shells { Some(Rgba16Unorm) } else if tde { Some(Rgba16Float) } else { None },
            if shells { Some(Rgba16Snorm) } else { None },
            if shells { Some(Rgba16Unorm) } else if tde { Some(Rgba16Float) } else { None },
            if shells { Some(Rgba16Snorm) } else { None },
            Some(Rg16Snorm),
            if lens > 0.0 { Some(if tde { Rgba32Float } else { R32Float }) } else { None },
            Some(R16Uint),
        ];
        (bake, formats)
    }

    /// render-wgpu's old `bake_entry` and `allocated`.
    fn old_windows(scene: SceneKind, shells: bool) -> (&'static str, [bool; 10]) {
        let lens = scene.lensing();
        let tde = scene == SceneKind::TidalDisruption;
        let bake = match lens as i32 {
            1 => "bakeBlackHole",
            2 => "bakeWormhole",
            _ => "bakeFlat",
        };
        let allocated = [lens == 1.0, lens == 1.0, true, shells || tde, shells, shells || tde, shells, true, lens > 0.0, true];
        (bake, allocated)
    }

    #[test]
    fn every_scene_bakes_as_the_mac_baked_it() {
        for &s in SceneKind::ALL {
            for shells in [false, true] {
                let r = s.render_recipe(shells);
                assert_eq!((r.bake, r.slots), old_mac(s, shells), "{s:?} shells {shells}");
            }
        }
    }

    #[test]
    fn every_listed_scene_bakes_as_windows_baked_it() {
        for s in SceneKind::listed() {
            for shells in [false, true] {
                let r = s.render_recipe(shells);
                let (bake, allocated) = old_windows(s, shells);
                assert_eq!((r.bake, r.slots.map(|f| f.is_some())), (bake, allocated), "{s:?} shells {shells}");
            }
        }
    }

    #[test]
    fn the_nebula_bakes_its_own_volume() {
        // Windows baked it flat into no hit slots until the recipe was shared
        let r = SceneKind::Nebula.render_recipe(false);
        assert_eq!(r.bake, "bakeNebula");
        assert_eq!(r.slots[BakeSlot::HitA as usize], Some(Rgba16Float));
        assert_eq!(r.slots[BakeSlot::HitB as usize], Some(Rgba16Float));
    }

    #[test]
    fn a_configs_recipe_follows_its_planets() {
        let mut c = WallpaperConfig::default();
        c.scene = SceneKind::BlackHole;
        c.planet_count = 2;
        assert_eq!(recipe_for(&c).slots[BakeSlot::Shell0D as usize], Some(Rgba16Snorm));
        c.planet_count = 0;
        assert_eq!(recipe_for(&c).slots[BakeSlot::Shell0D as usize], None);
    }

    #[test]
    fn entry_lists_name_each_function_once() {
        let f = fragment_entries();
        assert!(SceneKind::ALL.iter().all(|s| f.contains(&s.fragment_entry())));
        assert!(f.iter().enumerate().all(|(i, name)| !f[..i].contains(name)), "{f:?}");
        assert_eq!(f.iter().filter(|n| **n == "lensedFragment").count(), 1, "shared by two scenes, listed once");
        assert_eq!(bake_entries(), ["bakeBlackHole", "bakeWormhole", "bakeFlat", "bakeNebula"]);
    }

    #[test]
    fn slots_are_numbered_as_the_shaders_bind_them() {
        for (i, s) in BakeSlot::ALL.iter().enumerate() {
            assert_eq!(*s as usize, i);
        }
        let json = serde_json::to_value(SceneKind::Galaxy.render_recipe(false)).unwrap();
        assert_eq!(json["slots"][2], "rgba16Float");
        assert_eq!(json["slots"][0], serde_json::Value::Null);
        assert_eq!(json["bake"], "bakeFlat");
    }
}
