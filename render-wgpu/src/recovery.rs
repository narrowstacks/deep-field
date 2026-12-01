//! Keeping the wallpaper alive through GPU trouble: what to do when a surface gives no frame,
//! how long to wait between attempts to make the GPU device again, and a record of the device's
//! errors and loss in place of wgpu's default handler, which panics on the first error.
//!
//! No platform code: the decisions are here, and the host (the Windows wallpaper today) acts on
//! them with its windows and surfaces.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What a host does when `Surface::get_current_texture` fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceAction {
    /// Draw nothing this frame and try again at the next.
    Skip,
    /// Configure the surface again (a new swap chain), then try at the next frame.
    Reconfigure,
    /// Make the window and its surface again: reconfiguring hasn't helped.
    RebuildSurface,
    /// The GPU itself failed: make the device, the renderer and every surface again.
    RebuildRenderer,
}

/// Failures in a row on one surface before it is made again. A timeout blocks for up to a second
/// in wgpu, so this also bounds how long a stuck swap chain stalls the loop.
pub const SURFACE_RETRIES: u32 = 3;

/// One surface's failures in a row, so a fix that doesn't take moves on to a bigger one.
#[derive(Debug, Default)]
pub struct SurfaceRecovery {
    failures: u32,
}

impl SurfaceRecovery {
    /// A frame was acquired: the surface is healthy again.
    pub fn acquired(&mut self) {
        self.failures = 0;
    }

    /// Timeout (the GPU busy, or the window briefly unable to show) waits a frame; Outdated and
    /// Lost (a resize, a display or mode change) need a new swap chain; out of memory is the
    /// device's problem, not the surface's.
    pub fn failed(&mut self, e: &wgpu::SurfaceError) -> SurfaceAction {
        if matches!(e, wgpu::SurfaceError::OutOfMemory) {
            self.failures = 0;
            return SurfaceAction::RebuildRenderer;
        }
        self.failures += 1;
        if self.failures > SURFACE_RETRIES {
            self.failures = 0;
            return SurfaceAction::RebuildSurface;
        }
        match e {
            wgpu::SurfaceError::Timeout => SurfaceAction::Skip,
            _ => SurfaceAction::Reconfigure,
        }
    }
}

/// Exponential backoff for an attempt that may keep failing (making the GPU device again while a
/// driver installs, finding the desktop window while Explorer starts), with a cap on the wait and
/// on the number of attempts, so a failure that never clears doesn't recompile every shader
/// forever.
#[derive(Debug)]
pub struct Backoff {
    failures: u32,
    next: Option<Instant>,
    first: Duration,
    max: Duration,
    limit: u32,
}

impl Backoff {
    pub fn new(first: Duration, max: Duration, limit: u32) -> Backoff {
        Backoff { failures: 0, next: None, first, max, limit }
    }

    /// Whether an attempt may be made now.
    pub fn due(&self, now: Instant) -> bool {
        !self.gave_up() && self.next.is_none_or(|t| now >= t)
    }

    /// An attempt failed: the next waits twice as long as the last, up to the cap.
    pub fn failed(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        self.next = Some(now + self.delay());
    }

    /// Success, or a fresh reason to try (a display change, Explorer back): start over.
    pub fn reset(&mut self) {
        self.failures = 0;
        self.next = None;
    }

    pub fn gave_up(&self) -> bool {
        self.failures >= self.limit
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// The wait after the latest failure.
    pub fn delay(&self) -> Duration {
        let doublings = self.failures.saturating_sub(1).min(31);
        self.first.saturating_mul(1u32 << doublings).min(self.max)
    }
}

/// The first errors are printed; after that only counted, since a broken pipeline fails every
/// frame.
const LOGGED_ERRORS: u32 = 10;

/// A device's errors and whether it was lost, filled in by the handlers `watch` installs. wgpu's
/// default error handler panics, which would end the wallpaper on a driver reset.
#[derive(Debug, Default)]
pub struct GpuHealth {
    lost: AtomicBool,
    errors: AtomicU32,
    first_error: Mutex<Option<String>>,
}

impl GpuHealth {
    /// Installs the uncaptured-error and device-lost handlers on `device`.
    pub fn watch(device: &wgpu::Device) -> Arc<GpuHealth> {
        let health = Arc::new(GpuHealth::default());
        let h = health.clone();
        device.on_uncaptured_error(Box::new(move |e| h.error(e.to_string())));
        let h = health.clone();
        device.set_device_lost_callback(move |reason, message| h.device_lost(reason, &message));
        health
    }

    /// The device was lost (a driver update or reset, the adapter disabled or removed). Every
    /// call on it fails from here on, and some in wgpu panic; make a new one.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// The first error the device reported, if any.
    pub fn first_error(&self) -> Option<String> {
        self.first_error.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn error_count(&self) -> u32 {
        self.errors.load(Ordering::Relaxed)
    }

    fn error(&self, message: String) {
        let n = self.errors.fetch_add(1, Ordering::Relaxed);
        // after a loss every call fails; the loss itself was reported
        if !self.is_lost() && n < LOGGED_ERRORS {
            eprintln!("deepfield: GPU error: {message}");
        }
        if n == 0 {
            *self.first_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(message);
        }
    }

    fn device_lost(&self, reason: wgpu::DeviceLostReason, message: &str) {
        // wgpu also calls it when the device is dropped or the callback replaced, which are not losses
        if matches!(reason, wgpu::DeviceLostReason::Dropped | wgpu::DeviceLostReason::ReplacedCallback) {
            return;
        }
        if !self.lost.swap(true, Ordering::AcqRel) {
            eprintln!("deepfield: GPU device lost ({reason:?}): {message}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::SurfaceError;

    #[test]
    fn timeouts_skip_then_rebuild_the_surface() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..SURFACE_RETRIES {
            assert_eq!(s.failed(&SurfaceError::Timeout), SurfaceAction::Skip);
        }
        assert_eq!(s.failed(&SurfaceError::Timeout), SurfaceAction::RebuildSurface);
        // and it starts counting again for the new surface
        assert_eq!(s.failed(&SurfaceError::Timeout), SurfaceAction::Skip);
    }

    #[test]
    fn lost_and_outdated_reconfigure_until_it_stops_helping() {
        let mut s = SurfaceRecovery::default();
        assert_eq!(s.failed(&SurfaceError::Outdated), SurfaceAction::Reconfigure);
        assert_eq!(s.failed(&SurfaceError::Lost), SurfaceAction::Reconfigure);
        assert_eq!(s.failed(&SurfaceError::Timeout), SurfaceAction::Skip);
        assert_eq!(s.failed(&SurfaceError::Lost), SurfaceAction::RebuildSurface);
    }

    #[test]
    fn a_frame_clears_the_count() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..10 {
            assert_eq!(s.failed(&SurfaceError::Lost), SurfaceAction::Reconfigure);
            assert_eq!(s.failed(&SurfaceError::Outdated), SurfaceAction::Reconfigure);
            s.acquired();
        }
    }

    #[test]
    fn out_of_memory_rebuilds_the_device_at_once() {
        let mut s = SurfaceRecovery::default();
        assert_eq!(s.failed(&SurfaceError::OutOfMemory), SurfaceAction::RebuildRenderer);
    }

    #[test]
    fn backoff_doubles_up_to_the_cap_then_gives_up() {
        let t0 = Instant::now();
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(60), 9);
        assert!(b.due(t0));
        let mut waits = Vec::new();
        let mut now = t0;
        while !b.gave_up() {
            b.failed(now);
            waits.push(b.delay().as_secs());
            assert!(!b.due(now));
            assert!(b.gave_up() || !b.due(now + b.delay() - Duration::from_millis(1)));
            now += b.delay();
            assert_eq!(b.due(now), !b.gave_up());
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        b.reset();
        assert!(b.due(now));
        assert_eq!(b.failures(), 0);
    }

    #[test]
    fn backoff_delay_does_not_overflow() {
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(60), u32::MAX);
        for _ in 0..100 {
            b.failed(Instant::now());
        }
        assert_eq!(b.delay(), Duration::from_secs(60));
    }

    #[test]
    fn dropping_the_device_is_not_a_loss() {
        let h = GpuHealth::default();
        h.device_lost(wgpu::DeviceLostReason::Dropped, "dropped");
        h.device_lost(wgpu::DeviceLostReason::ReplacedCallback, "replaced");
        assert!(!h.is_lost());
        h.device_lost(wgpu::DeviceLostReason::Unknown, "driver reset");
        assert!(h.is_lost());
        h.device_lost(wgpu::DeviceLostReason::Destroyed, "again");
        assert!(h.is_lost());
    }

    #[test]
    fn errors_are_counted_and_the_first_kept() {
        let h = GpuHealth::default();
        assert_eq!(h.first_error(), None);
        for i in 0..20 {
            h.error(format!("error {i}"));
        }
        assert_eq!(h.error_count(), 20);
        assert_eq!(h.first_error().as_deref(), Some("error 0"));
    }
}
