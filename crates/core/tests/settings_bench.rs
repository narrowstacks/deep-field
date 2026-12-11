//! Timing of the settings paths a per-frame tween would call. Ignored by default; run with
//! `cargo test --release -p deepfield-core --test settings_bench -- --ignored --nocapture`.

use std::hint::black_box;
use std::time::Instant;

use deepfield_core::config::{SceneKind, WallpaperConfig};
use deepfield_core::settings::{self, Typed};
use deepfield_core::{customization, keys};

fn time(name: &str, n: u32, mut f: impl FnMut()) {
    for _ in 0..n / 10 {
        f();
    }
    let start = Instant::now();
    for _ in 0..n {
        f();
    }
    println!("{name:<28} {:>9.2} us", start.elapsed().as_secs_f64() * 1e6 / n as f64);
}

#[test]
#[ignore]
#[allow(clippy::field_reassign_with_default)]
fn settings_timings() {
    let mut c = WallpaperConfig::default();
    c.gas_wind = 2.0;
    c.set_scene(SceneKind::Comet);
    c.tilt = 20.0;
    time("is_customized (comet)", 2000, || {
        black_box(customization::is_customized(black_box(&c), SceneKind::Comet));
    });
    time("is_customized (all scenes)", 200, || {
        for &k in SceneKind::ALL {
            black_box(customization::is_customized(black_box(&c), k));
        }
    });
    let one = keys::assignments(&["bloom=0.6".to_string()]).unwrap();
    time("set bloom=0.6", 2000, || {
        black_box(keys::apply(black_box(&one), &c, true).unwrap());
    });
    let many = keys::assignments(&["bloom=0.6", "pixelSize=4", "dither=blueNoise", "palette.core=#ffd27a", "darkMatter=off"]
        .map(String::from)).unwrap();
    time("set 5 keys", 2000, || {
        black_box(keys::apply(black_box(&many), &c, true).unwrap());
    });
    time("keys rows (scene's own)", 2000, || {
        black_box(keys::rows(&c, &keys::listed_keys(&c, false)));
    });
    // what a tween would call each frame: one typed set, no clamping, no JSON
    let bloom = settings::find("bloom").unwrap();
    let mut t = c.clone();
    time("table set bloom (typed)", 200_000, || {
        black_box(bloom.set(black_box(&mut t), &Typed::Number(0.6)));
    });
}
