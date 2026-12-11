//! Keeping the wallpaper alive through GPU trouble: what to do when a surface gives no frame,
//! how long to wait between attempts to make the GPU device again, and a record of the device's
//! errors and loss in place of wgpu's default handler, which panics on the first error.
//!
//! No platform code. The host's own decisions (when to make its windows and the renderer again,
//! the displays settling, the windows' placement) are `deepfield_desktop::recovery`'s.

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
    /// Lost (a resize, a display or mode change) need a new swap chain. Validation is the device's
    /// problem, not the surface's: wgpu reports a device out of memory or lost that way. Occluded
    /// (Metal only, a hidden window) isn't a failure, so it skips without counting. Pass only the
    /// statuses that carry no frame.
    pub fn failed(&mut self, e: &wgpu::CurrentSurfaceTexture) -> SurfaceAction {
        use wgpu::CurrentSurfaceTexture as S;
        match e {
            S::Occluded => return SurfaceAction::Skip,
            S::Validation => {
                self.failures = 0;
                return SurfaceAction::RebuildRenderer;
            }
            _ => {}
        }
        self.failures += 1;
        if self.failures > SURFACE_RETRIES {
            self.failures = 0;
            return SurfaceAction::RebuildSurface;
        }
        match e {
            S::Timeout => SurfaceAction::Skip,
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

/// Attempts at a new renderer, with no frame shown between them, before giving up.
pub const RENDERER_ATTEMPTS: u32 = 10;

/// The renderer's attempts: from a second to a minute apart, `RENDERER_ATTEMPTS` of them, at a
/// new renderer after a GPU failure and at the first one, where the GPU may not be ready yet (a
/// driver installing at sign-in). The host's recovery (`deepfield_desktop::recovery`) runs them.
pub fn renderer_backoff() -> Backoff {
    Backoff::new(Duration::from_secs(1), Duration::from_secs(60), RENDERER_ATTEMPTS)
}

/// Failed renders of the lock screen still on a working GPU before it stops trying until the look
/// or the setting changes. A render that fails there is a bug, not a passing state, and retrying
/// it forever would redo a full-screen render every `STILL_RETRY`.
pub const STILL_ATTEMPTS: u32 = 3;

/// The wait before rendering the still again after it failed on a working GPU.
pub const STILL_RETRY: Duration = Duration::from_secs(30);

/// What a host does after a one-off render for the wallpaper process (the lock screen still)
/// failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillRetry {
    /// The GPU was lost: report it (`Recovery::gpu_failed`) and render again on the new renderer.
    NewRenderer,
    /// The GPU works, so the render itself failed: try again after `STILL_RETRY`, without
    /// touching the renderer or the wallpaper.
    Later,
    /// It failed `STILL_ATTEMPTS` times on a working GPU: stop until something changes.
    GiveUp,
}

/// Failures in a row of the lock screen still, for `StillRetry`.
#[derive(Debug, Default)]
pub struct StillRetries {
    failures: u32,
}

impl StillRetries {
    /// A render failed; `lost` is whether the renderer's device is lost. Losses aren't counted
    /// here: the renderer's own attempts (`Recovery`) limit those.
    pub fn failed(&mut self, lost: bool) -> StillRetry {
        if lost {
            return StillRetry::NewRenderer;
        }
        self.failures += 1;
        if self.failures >= STILL_ATTEMPTS {
            self.failures = 0;
            return StillRetry::GiveUp;
        }
        StillRetry::Later
    }

    /// A render worked, or there is a new reason to try (a new look, Set Now).
    pub fn reset(&mut self) {
        self.failures = 0;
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
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| h.error(e.to_string())));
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

    pub(crate) fn error(&self, message: String) {
        let n = self.errors.fetch_add(1, Ordering::Relaxed);
        // after a loss every call fails; the loss itself was reported
        if !self.is_lost() && n < LOGGED_ERRORS {
            deepfield_core::log_error!("GPU error: {message}");
        }
        if n == 0 {
            *self.first_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(message);
        }
    }

    /// Every reason is a loss: wgpu no longer calls this when the device is dropped or the
    /// callback replaced, and Destroyed is how DEEPFIELD_TEST_GPU_LOSS stands in for one.
    fn device_lost(&self, reason: wgpu::DeviceLostReason, message: &str) {
        if !self.lost.swap(true, Ordering::AcqRel) {
            deepfield_core::log_error!("GPU device lost ({reason:?}): {message}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::CurrentSurfaceTexture as Status;

    #[test]
    fn timeouts_skip_then_rebuild_the_surface() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..SURFACE_RETRIES {
            assert_eq!(s.failed(&Status::Timeout), SurfaceAction::Skip);
        }
        assert_eq!(s.failed(&Status::Timeout), SurfaceAction::RebuildSurface);
        // and it starts counting again for the new surface
        assert_eq!(s.failed(&Status::Timeout), SurfaceAction::Skip);
    }

    #[test]
    fn lost_and_outdated_reconfigure_until_it_stops_helping() {
        let mut s = SurfaceRecovery::default();
        assert_eq!(s.failed(&Status::Outdated), SurfaceAction::Reconfigure);
        assert_eq!(s.failed(&Status::Lost), SurfaceAction::Reconfigure);
        assert_eq!(s.failed(&Status::Timeout), SurfaceAction::Skip);
        assert_eq!(s.failed(&Status::Lost), SurfaceAction::RebuildSurface);
    }

    #[test]
    fn a_frame_clears_the_count() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..10 {
            assert_eq!(s.failed(&Status::Lost), SurfaceAction::Reconfigure);
            assert_eq!(s.failed(&Status::Outdated), SurfaceAction::Reconfigure);
            s.acquired();
        }
    }

    #[test]
    fn a_device_error_rebuilds_the_device_at_once() {
        let mut s = SurfaceRecovery::default();
        assert_eq!(s.failed(&Status::Validation), SurfaceAction::RebuildRenderer);
    }

    #[test]
    fn a_hidden_window_skips_without_counting() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..10 {
            assert_eq!(s.failed(&Status::Occluded), SurfaceAction::Skip);
        }
        assert_eq!(s.failed(&Status::Lost), SurfaceAction::Reconfigure);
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
    fn a_still_failing_on_a_working_gpu_leaves_the_renderer_alone_and_stops() {
        let mut s = StillRetries::default();
        // a lost device is the renderer's to fix, however often
        for _ in 0..10 {
            assert_eq!(s.failed(true), StillRetry::NewRenderer);
        }
        for _ in 1..STILL_ATTEMPTS {
            assert_eq!(s.failed(false), StillRetry::Later);
        }
        assert_eq!(s.failed(false), StillRetry::GiveUp);
        // a new look tries again, with the full count
        s.reset();
        assert_eq!(s.failed(false), StillRetry::Later);
        s.reset();
        for _ in 1..STILL_ATTEMPTS {
            assert_eq!(s.failed(false), StillRetry::Later);
        }
        assert_eq!(s.failed(false), StillRetry::GiveUp);
    }

    #[test]
    fn every_reason_is_a_loss() {
        let h = GpuHealth::default();
        assert!(!h.is_lost());
        h.device_lost(wgpu::DeviceLostReason::Unknown, "driver reset");
        assert!(h.is_lost());
        let h = GpuHealth::default();
        h.device_lost(wgpu::DeviceLostReason::Destroyed, "DEEPFIELD_TEST_GPU_LOSS");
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
