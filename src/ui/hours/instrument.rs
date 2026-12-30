use super::*;
use candlewick_prism::venue::{self, Clock, Dial, House, Span};

fn house(venue: Venue) -> House {
    match venue {
        Venue::Mainland => House::Shanghai,
        Venue::NewYork => House::NewYork,
        Venue::HongKong => House::HongKong,
        Venue::Gold => House::Gold,
    }
}

fn dial(bounds: Bounds<Pixels>, pitch: f32) -> Dial {
    Dial::new(bounds.size.width.into(), bounds.size.height.into(), pitch)
}

fn scale(venue: Venue, shown: i64) -> Vec<Span> {
    let lower = shown - DAY / 2;
    let upper = shown + DAY / 2;
    let to_minute = |utc: i64| ((utc - lower).clamp(0, DAY) / 60) as u16;
    venue
        .between(lower, upper)
        .into_iter()
        .map(|b| {
            let kind = match b.phase {
                Phase::GoldNight => venue::Band::Night,
                Phase::Fixed => venue::Band::Extension,
                Phase::Opening | Phase::Closing => venue::Band::Auction,
                _ => venue::Band::Core,
            };
            Span { start: to_minute(b.start), end: to_minute(b.end), kind }
        })
        .collect()
}

impl Hours {
    fn begin(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let b = self.model.get();
        let local = e.position - b.origin;
        w.focus(&self.focus, cx);
        if e.click_count >= 2 {
            self.drag = None;
            self.pose = (-0.36, PITCH);
            cx.notify();
            return;
        }
        let rim = dial(b, self.pose.1);
        self.drag = Some(if rim.on_rim(local.x.into(), local.y.into()) {
            Drag::Dial(e.position.x, self.shown)
        } else {
            Drag::Building(e.position, self.pose)
        });
        cx.notify();
    }

    pub(super) fn moved(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            if self.drag.take().is_some() {
                cx.notify();
            }
            return;
        }
        match self.drag {
            Some(Drag::Building(point, (yaw, pitch))) => {
                let d = e.position - point;
                let scale = f32::from(self.model.get().size.width).max(200.);
                self.pose = (
                    yaw + f32::from(d.x) * 5.7 / scale,
                    (pitch - f32::from(d.y) * 1.45 / scale).clamp(0.105, 0.48),
                );
                cx.notify();
            }
            Some(Drag::Dial(origin, at)) => {
                let dx = f32::from(e.position.x - origin);
                let dt = dial(self.model.get(), self.pose.1).minutes(dx);
                self.set(at + MINUTE * dt, cx);
            }
            Some(Drag::Time(_)) => self.on_line(e.position.x, w, cx),
            None => {}
        }
    }
    pub(super) fn end(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            if let Drag::Time(pending) = drag {
                self.on_line(e.position.x, w, cx);
                if let Some(v) = pending {
                    self.choose(v, cx);
                }
            }
            cx.notify();
        }
    }

    pub(super) fn model(
        &self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + Styled + use<> {
        let bounds = self.model.clone();
        let surface = self.sky.clone();
        let sky = Sun::at(self.venue, self.shown);
        let hour = self.venue.local(self.shown);
        let phase = self.turn.phase(if self.previous.is_some() { 630. } else { 650. }, w, cx);
        let data = Clock {
            hall: house(self.venue),
            previous: self.previous.filter(|_| phase < 1.).map(house),
            light: [sky.east, sky.north, sky.elevation],
            minute: (hour.hour * 60 + hour.minute) as u16,
            bands: scale(self.venue, self.shown),
        };
        let pose = self.pose;
        let artwork = optics::plate(move |g, _| {
            bounds.set(g.bounds);
            surface.venue(g, data, p.dark, pose, phase);
        });
        div()
            .id("hours-model")
            .test_support()
            .relative()
            .cursor(if self.drag.is_some() {
                gpui_kit::CursorStyle::ClosedHand
            } else {
                gpui_kit::CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::begin))
            .child(artwork.size_full())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bands_under_the_pointer_match_every_exact_phase_and_cut_at_midnight() {
        for v in Venue::ALL {
            for date in [(12, 31), (10, 2), (11, 27), (8, 7)] {
                let start = calendar::days_from_civil(2026, date.0, date.1) * DAY;
                for minute in 0..1440 {
                    let utc = start + minute * MINUTE;
                    let slots = scale(v, utc);
                    let active = slots.iter().filter(|s| s.start <= 720 && s.end > 720).count();
                    assert_eq!(active, usize::from(matches!(v.at(utc).state, State::Session(_))));
                    assert!(slots.iter().all(|s| s.start < s.end && s.end <= 1440));
                    assert!(slots.windows(2).all(|pair| pair[0].end <= pair[1].start));
                }
            }
        }
    }
}
