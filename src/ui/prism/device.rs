//! GPUI Fast keeps dynamic texture handles valid across D3D11 device
//! removal, but the content is lost. The next update can restore only
//! the bytes we send. Each view, including an inactive one, needs a full
//! upload before it can reuse the surface or submit a narrow dirty strip.

use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(crate) struct Device(AtomicU64);

#[cfg(any(windows, feature = "test-support"))]
pub(crate) static DEVICE: Device = Device(AtomicU64::new(0));

impl Device {
    /// The driver check can run on the frame thread before the window
    /// thread is told about the replacement device. No GPUI calls here.
    pub fn lost(&self) {
        self.0.fetch_or(1, Ordering::Release);
    }

    pub fn presented(&self) {
        let n = self.0.load(Ordering::Acquire);
        if n & 1 == 1 {
            let _ =
                self.0.compare_exchange(n, n.wrapping_add(1), Ordering::AcqRel, Ordering::Relaxed);
        }
    }

    /// A paint in flight between removal and the first successful
    /// presentation is not evidence that the new texture has all pixels.
    pub fn refresh(&self, last: &mut u64) -> bool {
        let now = self.0.load(Ordering::Acquire);
        let pending = now & 1 == 1;
        let changed = *last != now;
        *last = now;
        pending || changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn racing_paints_and_dormant_windows_both_require_full_exposures() {
        let (mut a, mut b) = (0, 0);
        let device = Device::default();
        device.presented();
        assert!(!device.refresh(&mut a));
        device.lost();
        assert!(device.refresh(&mut a));
        assert!(device.refresh(&mut a));
        device.presented();
        assert!(device.refresh(&mut a));
        assert!(!device.refresh(&mut a));
        device.lost();
        device.lost();
        device.presented();
        assert!(device.refresh(&mut b));
        assert!(!device.refresh(&mut b));
        assert!(device.refresh(&mut a));
    }
}
