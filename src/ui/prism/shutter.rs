//! One mechanical iris for a continuous gesture. As the first instrument
//! retracts, selection can travel over many symbols. Only the final one
//! deploys. A new gesture during deployment starts at its actual opening.
use candlewick_prism::Cut;
use gpui_kit::{App, Window};
use std::time::Instant;

const DOWN: f32 = 0.124;
const UP: f32 = 0.218;
const REST: f32 = 0.079;

#[derive(Clone, Copy)]
pub(crate) struct Shutter {
    departing: Cut,
    height: f32,
    velocity: f32,
    start: Instant,
    touch: Instant,
    wheel: Instant,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    pub cut: Cut,
    pub amount: f32,
    pub spin: Option<f32>,
}

impl Pose {
    pub fn arrive(cut: Cut, amount: f32) -> Self {
        Self { cut, amount, spin: None }
    }
}

fn elapsed(t: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(t).as_secs_f32()
}

impl Shutter {
    pub fn select(old: Option<Self>, prior: Cut, cx: &App) -> Self {
        Self::retarget(old, prior, cx.background_executor().now())
    }

    fn retarget(old: Option<Self>, prior: Cut, now: Instant) -> Self {
        let mut state =
            Self { departing: prior, height: 1., velocity: 0., start: now, touch: now, wheel: now };
        if let Some(old) = old {
            if old.rise(now) <= 0. {
                return Self { touch: now, ..old };
            }
            let pose = old.sample(prior, now);
            if pose.spin.is_some() {
                state.height = pose.amount;
                state.velocity = 1. / UP;
                state.wheel = old.wheel;
            }
        }
        state
    }

    fn duration(self) -> f32 {
        DOWN * self.height.sqrt()
    }

    fn rise(self, now: Instant) -> f32 {
        (elapsed(self.start, now) - self.duration()).min(elapsed(self.touch, now) - REST)
    }

    fn sample(self, to: Cut, now: Instant) -> Pose {
        let rise = self.rise(now);
        if rise >= UP {
            return Pose::arrive(to, 1.);
        }
        let spin = Some(elapsed(self.wheel, now) * 2.33);
        if rise >= 0. {
            return Pose { cut: to, amount: rise / UP, spin };
        }
        let duration = self.duration();
        let t = elapsed(self.start, now);
        // At a reversal carry the old velocity for a short distance, then
        // draw the leaves together. The renderer eases both endpoints.
        let amount = if t >= duration {
            0.
        } else {
            let u = t / duration;
            let coast = self.velocity * t * (1. - u).powi(2);
            (self.height * (1. - u * u) + coast).clamp(0., 1.)
        };
        Pose { cut: self.departing, amount, spin }
    }

    pub fn frame(self, to: Cut, w: &Window, cx: &App) -> Pose {
        if cx.reduce_motion() {
            return Pose::arrive(to, 1.);
        }
        let pose = self.sample(to, cx.background_executor().now());
        if pose.spin.is_some() {
            w.request_animation_frame();
        }
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candlewick_prism::Form;
    use std::time::Duration;
    fn cut(name: &str) -> Cut {
        Cut::for_asset(Form::Exchange, name)
    }

    #[test]
    fn retarget_at_any_frame_keeps_the_actual_pose_and_angle() {
        let start = Instant::now();
        let (a, b, c) = (cut("crypto:BTC"), cut("crypto:ETH"), cut("crypto:SOL"));
        let initial = Shutter::retarget(None, a, start);
        for ms in 0..=390 {
            let at = start + Duration::from_millis(ms);
            let observed = initial.sample(b, at);
            let next = Shutter::retarget(Some(initial), b, at);
            let outgoing = next.sample(c, at);
            assert!((observed.amount - outgoing.amount).abs() < 0.00001);
            if observed.amount > 0.00001 {
                assert_eq!(observed.cut, outgoing.cut);
            }
            if observed.spin.is_some() {
                assert_eq!(observed.spin, outgoing.spin);
            }
            let done = next.sample(c, at + Duration::from_millis(380));
            assert_eq!((done.cut, done.spin, done.amount), (c, None, 1.));
        }
    }
    #[test]
    fn a_rapid_scrub_uses_one_rotating_shutter() {
        let start = Instant::now();
        let mut previous = None;
        let mut last = cut("crypto:BTC");
        for i in 0..30 {
            let t = start + Duration::from_millis(i * 32);
            let next = Shutter::retarget(previous, last, t);
            let target = cut(&format!("crypto:C{i}"));
            let pose = next.sample(target, t);
            if i >= 4 {
                assert_eq!(pose.amount, 0.);
            }
            assert_eq!(next.wheel, start);
            previous = Some(next);
            last = target;
        }
        let rest = previous.unwrap().sample(last, start + Duration::from_secs(2));
        assert_eq!((rest.cut, rest.spin, rest.amount), (last, None, 1.));
    }
}
