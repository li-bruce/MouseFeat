//! Feedback for the resident only. The renderer is CPU-based, while Windows
//! composites the transparent windows. Time our own work, including submission.
//! DWM counters describe the whole desktop, so they may only corroborate a
//! local bottleneck. Never slow down solely because another app missed a frame.
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};

#[derive(Default, Clone, Copy)]
struct Composition {
    refresh: u64,
    late: u64,
    hz: f64,
}
impl Composition {
    fn read() -> Option<Self> {
        // No graphics device, worker thread or wait for vertical blank.
        let mut info: DWM_TIMING_INFO = unsafe { zeroed() };
        info.cbSize = size_of::<DWM_TIMING_INFO>() as u32;
        if unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut info) } < 0 {
            return None;
        }
        let ratio = info.rateRefresh;
        Some(Self {
            refresh: info.cRefresh,
            late: info.cFramesLate,
            hz: f64::from(ratio.uiNumerator) / f64::from(ratio.uiDenominator).max(1.),
        })
    }
    fn pressured(self, prev: Self) -> bool {
        let periods = self.refresh.saturating_sub(prev.refresh);
        let late = self.late.saturating_sub(prev.late);
        periods >= 6 && late >= 2 && late as f64 > periods as f64 * 0.08
    }
}

/// A bounded rolling window has a fast attack and slow recovery. No heap
/// storage, and no polling or new timer while idle, hidden or asleep.
pub(super) struct Pacer {
    monitor: u32,
    physical: f64,
    limit: u32,
    primary: bool,
    compositor: Option<Composition>,
    last_sample: f64,
    costs: [u32; 64],
    count: usize,
    missed: usize,
    healthy: u8,
    downshifts: u32,
}
impl Pacer {
    pub(super) fn new(hz: u32, primary: bool) -> Self {
        let hz = hz.max(1);
        let mut p = Self {
            monitor: hz,
            physical: f64::from(hz),
            limit: hz,
            primary,
            compositor: None,
            last_sample: 0.,
            costs: [0; 64],
            count: 0,
            missed: 0,
            healthy: 0,
            downshifts: 0,
        };
        if primary {
            p.compositor = Composition::read();
            p.correct_rate();
        }
        p
    }
    fn correct_rate(&mut self) {
        // DEVMODE frequently reports 59 for 60000/1001. Only refine a matching
        // primary output. A secondary monitor can have a different refresh.
        if let Some(c) = self.compositor {
            if (c.hz - f64::from(self.monitor)).abs() < 1.05 && c.hz >= 2. {
                self.physical = c.hz;
            }
        }
    }
    pub(super) fn limit(&self) -> u32 {
        self.limit
    }
    pub(super) fn changes(&self) -> u32 {
        self.downshifts
    }
    /// Keep the 1/24 s bound on physical steps if sustained load forces
    /// a lower rate. Never catch up across sleep, idle throttling or a stall.
    pub(super) fn physics_steps(&self, hz: u32, dt: f64) -> u32 {
        if hz == self.limit && hz <= 24 && dt > 1. / 24. && dt <= 1.5 * self.period(hz) {
            (dt * 24.).ceil().min(4.) as u32
        } else {
            1
        }
    }
    pub(super) fn period(&self, requested: u32) -> f64 {
        let rate = requested.min(self.limit);
        if rate == self.monitor {
            1. / self.physical
        } else {
            1. / f64::from(rate.max(1)).min(self.physical)
        }
    }
    pub(super) fn observe(&mut self, now: f64, interval: f64, work_us: u32) {
        self.costs[self.count % self.costs.len()] = work_us;
        self.count += 1;
        if interval > self.period(self.limit) * 1.32 {
            self.missed += 1;
        }
        if now - self.last_sample < 0.40 || self.count < 8 {
            return;
        }
        let mut pressure = false;
        // A healthy local window needs no additional DWM read. Discard
        // old counters so a later miss cannot inherit stale desktop load.
        if self.primary && self.missed * 8 > self.count {
            let current = Composition::read();
            if let (Some(prev), Some(next)) = (self.compositor, current) {
                pressure = next.pressured(prev);
            }
            self.compositor = current;
            self.correct_rate();
        } else {
            self.compositor = None;
        }
        self.last_sample = now;
        self.evaluate(pressure);
    }
    pub(super) fn clear_samples(&mut self, now: f64) {
        self.last_sample = now;
        self.count = 0;
        self.missed = 0;
        self.compositor = None;
    }
    fn evaluate(&mut self, pressure: bool) {
        let n = self.count.min(self.costs.len());
        let cost = *self.costs[..n].select_nth_unstable(n * 9 / 10).1 as f64;
        let late = self.missed * 8 > self.count;
        let loaded = cost > self.period(self.limit) * 700_000.;
        let supported = (880_000. / cost.max(1.)).floor() as u32;
        let mut target = supported.clamp(self.monitor.min(8), self.monitor);
        if late && (pressure || loaded) {
            target = target.min((self.limit * 9 / 10).max(self.monitor.min(8)));
        }
        if target < self.limit && (target * 100 < self.limit * 96 || late) {
            self.limit = target;
            self.healthy = 0;
            self.downshifts += 1;
        } else if target > self.limit && !late {
            self.healthy += 1;
            if self.healthy >= 2 {
                self.limit = target.min(self.limit + (self.monitor / 8).max(1));
                self.healthy = 0;
            }
        } else {
            self.healthy = 0;
        }
        self.count = 0;
        self.missed = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn batch(p: &mut Pacer, cost: u32, missing: usize, pressure: bool) {
        p.costs.fill(cost);
        p.costs[0] = 150_000;
        p.count = 64;
        p.missed = missing;
        p.evaluate(pressure);
    }
    #[test]
    fn heavy_frames_split_motion_without_replaying_sleep() {
        let mut p = Pacer::new(120, false);
        assert_eq!(p.physics_steps(18, 1. / 18.), 1);
        batch(&mut p, 125000, 50, true);
        assert_eq!(p.limit(), 8);
        assert_eq!(p.physics_steps(8, 0.125), 3);
        assert_eq!(p.physics_steps(0, 1.), 1);
        assert_eq!(p.physics_steps(8, 1.), 1);
    }
    #[test]
    fn honors_screen_rate_even_above_240_and_ignores_outliers() {
        for rate in [24, 30, 59, 60, 75, 120, 144, 165, 240, 360, 500, 540] {
            let mut p = Pacer::new(rate, false);
            for _ in 0..10 {
                batch(&mut p, 900, 1, true);
            }
            assert_eq!(p.limit(), rate);
            assert_eq!(p.period(rate), 1. / rate as f64);
            assert_eq!(p.period(18), 1. / 18.);
        }
    }
    #[test]
    fn heavy_frames_slow_down_but_headroom_is_reclaimed() {
        let mut p = Pacer::new(240, false);
        batch(&mut p, 7300, 16, true);
        assert_eq!(p.limit(), 120);
        for _ in 0..8 {
            batch(&mut p, 7300, 0, false);
        }
        assert_eq!(p.limit(), 120);
        batch(&mut p, 1300, 0, false);
        assert_eq!(p.limit(), 120);
        for _ in 0..10 {
            batch(&mut p, 1300, 0, false);
        }
        assert_eq!(p.limit(), 240);
        assert_eq!(p.changes(), 1);
    }
    #[test]
    fn compositor_pressure_needs_local_misses_and_fractional_rates_are_preserved() {
        let mut p = Pacer::new(59, false);
        let c = Composition {
            refresh: 130,
            late: 6,
            hz: 60000. / 1001.,
        };
        assert!(c.pressured(Composition {
            refresh: 100,
            late: 2,
            hz: 60.
        }));
        p.compositor = Some(c);
        p.correct_rate();
        assert!((p.period(59) - 1001. / 60000.).abs() < 1e-10);
        batch(&mut p, 500, 2, true);
        assert_eq!(p.limit(), 59);
        batch(&mut p, 500, 14, true);
        assert!(p.limit() < 59);
        p.clear_samples(9.);
        assert_eq!((p.count, p.missed), (0, 0));
    }
}
