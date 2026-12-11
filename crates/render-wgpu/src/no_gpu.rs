//! The error for a machine where wgpu finds no adapter: what was asked for, what the other
//! graphics APIs did find, and the platform's own advice on getting a driver.
//!
//! The wording that depends on the OS (which packages to install, where the docs are) comes from
//! the host through `set_hint`, so this crate has no per-platform text.

use std::sync::OnceLock;

static HINT: OnceLock<String> = OnceLock::new();

/// The platform's advice for a machine with no usable GPU driver, appended to the error. Set once
/// at startup by the host; later calls are ignored.
pub fn set_hint(hint: String) {
    let _ = HINT.set(hint);
}

pub(crate) fn hint() -> &'static str {
    HINT.get().map_or("", String::as_str)
}

/// One adapter wgpu found, through any API.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub backend: wgpu::Backend,
}

/// The API's name as a person knows it.
fn api_name(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::Dx12 => "Direct3D 12",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        wgpu::Backend::Noop => "no API",
    }
}

fn tried_names(tried: wgpu::Backends) -> String {
    let all = [wgpu::Backend::Vulkan, wgpu::Backend::Metal, wgpu::Backend::Dx12, wgpu::Backend::Gl,
               wgpu::Backend::BrowserWebGpu];
    let names: Vec<_> = all.iter().filter(|b| tried.contains(wgpu::Backends::from(**b))).map(|b| api_name(*b)).collect();
    if names.is_empty() { "any graphics API".into() } else { names.join(" or ") }
}

/// Why no adapter was given: `tried` is what the instance was allowed to use, `found` everything
/// every API offers (for the "found through OpenGL but not Vulkan" line), `hint` the platform's
/// advice. Only a machine with nothing on the tried APIs gets the driver advice; if one is there
/// but can't reach the display (`presenting`), the driver is not what's missing.
pub fn message(tried: wgpu::Backends, found: &[Found], presenting: bool, hint: &str) -> String {
    let tried_text = tried_names(tried);
    let on_tried: Vec<_> = found.iter().filter(|f| tried.contains(wgpu::Backends::from(f.backend))).collect();
    if presenting && !on_tried.is_empty() {
        let names: Vec<_> = on_tried.iter().map(|f| f.name.as_str()).collect();
        return format!("No GPU adapter can present to the display (found {} through {tried_text})", names.join(", "));
    }
    let mut out = format!("No GPU adapter found through {tried_text}.");
    let elsewhere: Vec<_> = found.iter().filter(|f| !tried.contains(wgpu::Backends::from(f.backend))).collect();
    if elsewhere.is_empty() {
        out.push_str(" No GPU was found through any other graphics API either.");
    } else {
        let mut parts: Vec<String> = Vec::new();
        for f in &elsewhere {
            let p = format!("{} through {}", f.name, api_name(f.backend));
            if !parts.contains(&p) {
                parts.push(p);
            }
        }
        out.push_str(&format!(" Found {}, but no {tried_text} driver for it.", parts.join(" and ")));
    }
    if !hint.is_empty() {
        out.push(' ');
        out.push_str(hint);
    }
    out
}

/// The first sentence, for a tray tooltip that has room for one line.
pub fn headline(message: &str) -> &str {
    message.split_once(". ").map_or(message, |(first, _)| first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::{Backend, Backends};

    fn found(name: &str, backend: Backend) -> Found {
        Found { name: name.into(), backend }
    }

    #[test]
    fn names_the_gpu_found_through_another_api() {
        let m = message(Backends::VULKAN, &[found("Intel HD 4600", Backend::Gl)], false, "Install Mesa.");
        assert!(m.starts_with("No GPU adapter found through Vulkan."), "{m}");
        assert!(m.contains("Found Intel HD 4600 through OpenGL, but no Vulkan driver for it."), "{m}");
        assert!(m.ends_with("Install Mesa."), "{m}");
    }

    #[test]
    fn says_so_when_nothing_is_found_anywhere() {
        let m = message(Backends::VULKAN, &[], false, "");
        assert_eq!(m, "No GPU adapter found through Vulkan. No GPU was found through any other graphics API either.");
    }

    #[test]
    fn repeated_adapters_are_listed_once() {
        let g = found("llvmpipe", Backend::Gl);
        let m = message(Backends::VULKAN, &[g.clone(), g], false, "");
        assert_eq!(m.matches("llvmpipe").count(), 1, "{m}");
    }

    #[test]
    fn an_adapter_that_cannot_present_gets_no_driver_advice() {
        let m = message(Backends::VULKAN, &[found("NVIDIA RTX", Backend::Vulkan)], true, "Install Mesa.");
        assert!(m.contains("present to the display"), "{m}");
        assert!(m.contains("NVIDIA RTX") && !m.contains("Install Mesa"), "{m}");
    }

    #[test]
    fn lists_every_tried_api() {
        assert_eq!(tried_names(Backends::VULKAN | Backends::GL), "Vulkan or OpenGL");
        assert_eq!(tried_names(Backends::empty()), "any graphics API");
    }

    #[test]
    fn the_headline_is_the_first_sentence() {
        assert_eq!(headline("No GPU adapter found through Vulkan. Install Mesa."), "No GPU adapter found through Vulkan");
        assert_eq!(headline("one line"), "one line");
    }
}
