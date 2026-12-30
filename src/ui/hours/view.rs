use super::*;
use gpui_kit::component::Disableable as _;

fn note(day: Day) -> Option<&'static str> {
    match day {
        Day::Short => Some(t!("hours.short")),
        Day::NoNight => Some(t!("hours.noNight")),
        Day::NightUnknown => Some(t!("hours.nightPending")),
        Day::Holiday => Some(t!("hours.holiday")),
        Day::Weekend => Some(t!("hours.weekend")),
        Day::Unknown => Some(t!("hours.unknown")),
        Day::Normal => None,
    }
}

fn venue_info(v: Venue) -> &'static str {
    match v {
        Venue::Mainland => t!("hours.cnInfo"),
        Venue::HongKong => t!("hours.hkInfo"),
        Venue::Gold => t!("hours.goldInfo"),
        Venue::NewYork => t!("hours.usInfo"),
    }
}

fn timeline(r: &Reading, utc: i64, v: Venue) -> String {
    let Some(t) = r.change() else { return t!("hours.nextUnknown").into() };
    let local = v.local(utc);
    let label = relative(v.local(t), local);
    if let State::Session(b) = r.state {
        if b.random_end {
            return t!("hours.rangeEnd", start = hm(v.local(t - 120)), end = hm(v.local(t)));
        }
        if let Some(next) = r.next.filter(|s| s.start == t) {
            return format!("{label}  {}   ·   {}", next.phase.name(), span(t - utc));
        }
        return t!("hours.toEnd", time = label, left = span(t - utc));
    }
    t!("hours.toStart", time = label, left = span(t - utc))
}

fn stamp(b: Band, zone: Zone, date: i64) -> String {
    let at = |t| {
        let d = zone.local(t);
        let delta = calendar::days_from_civil(d.year, d.month, d.day) - date;
        if delta == 0 { hm(d) } else { format!("{}{delta:+}", hm(d)) }
    };
    let first = at(b.start);
    let last = at(b.end);
    if b.random_end {
        let start = at(b.end - 120);
        return format!("{first}→{start}–{last}");
    }
    format!("{first} – {last}")
}

impl Hours {
    fn special(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let earlier = self.venue.special(self.shown, true);
        let later = self.venue.special(self.shown, false);
        let title = if later.is_some() { t!("hours.special") } else { t!("hours.prior") };
        let label = later.or(earlier).map(|(kind, t)| {
            let d = self.venue.local(t);
            let direction = if later.is_some() { "" } else { "←  " };
            format!("{direction}{}/{}  {}", d.month, d.day, kind.name())
        });
        let help = format!(
            "{}   ·   {}\n{}",
            title,
            label.clone().unwrap_or_default(),
            t!("hours.scheduleKey")
        );
        Button::new("hours-exception")
            .xsmall()
            .ghost()
            .icon(IconName::CalendarClock)
            .tooltip(help)
            .accessibility_label(title)
            .when(self.width >= 715. && !self.small, |b| {
                b.when_some(label, |b, l| b.label(l).text_color(p.muted))
            })
            .disabled(earlier.is_none() && later.is_none())
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                w.focus(&this.focus, cx);
                if let Some((_, time)) =
                    if e.modifiers().shift { earlier } else { later.or(earlier) }
                {
                    this.set(time, cx);
                }
            }))
    }

    fn top(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let current = self.axis.zone.local(self.shown);
        let relative_date =
            if self.small { format!("{}/{}", current.month, current.day) } else { date(current) };
        let label = format!("{relative_date}  {}  {}", weekday(current), hm(current));
        let back = Button::new("clock-back")
            .small()
            .ghost()
            .icon(IconName::ArrowLeft)
            .accessibility_label(t!("hours.back"))
            .tooltip(t!("hours.back"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Return)));
        let day = |id, name: &'static str, icon, step| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .tooltip(name)
                .accessibility_label(name)
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.page(step, cx);
                }))
        };
        let now = Button::new("hours-now")
            .ghost()
            .xsmall()
            .label(t!("hours.now"))
            .when(self.live, |b| b.text_color(p.glow).bg(p.glow.alpha(0.098)))
            .when(!self.live, |b| b.icon(IconName::RotateCcw))
            .tooltip(t!("hours.follow"))
            .on_click(cx.listener(|this, _, w, cx| {
                w.focus(&this.focus, cx);
                this.today(cx);
            }));
        let zone = match self.axis.zone {
            Zone::Local => t!("hours.local"),
            Zone::Utc => "UTC",
            Zone::Market(_) => t!("hours.venue"),
        };
        let clock = Button::new("hours-zone")
            .xsmall()
            .ghost()
            .label(zone)
            .tooltip(t!("hours.switchZone"))
            .accessibility_label(t!("hours.switchZone"))
            .on_click(cx.listener(|this, _, w, cx| {
                w.focus(&this.focus, cx);
                this.zone(cx);
            }));
        let help = format!(
            "{}\n{}\n{}",
            t!("hours.guide"),
            t!("hours.keys"),
            t!("hours.scope", venue = self.venue.name(), year = self.venue.announced_through())
        );
        ui::tabular(
            div()
                .h(px(if self.small { 41. } else { 48. }))
                .flex_shrink_0()
                .px(px(if self.small { 10. } else { 19. }))
                .flex()
                .gap(px(if self.small { 4. } else { 7. }))
                .items_center()
                .when(self.small, |s| s.child(back))
                .child(day("hours-prev", t!("hours.previous"), IconName::ChevronLeft, -1))
                .child(
                    div()
                        .text_size(px(if self.small { 12. } else { 14. }))
                        .text_color(if self.live { p.foreground } else { p.brass })
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(day("hours-next", t!("hours.tomorrow"), IconName::ChevronRight, 1))
                .child(now)
                .child(div().flex_1())
                .child(self.special(p, cx))
                .child(clock)
                .when(!self.small, |s| {
                    let duration = (self.axis.to - self.axis.from) / 3600;
                    s.when(duration != 24, |s| {
                        s.child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.brass)
                                .child(format!("{duration} h")),
                        )
                    })
                    .child(
                        Button::new("hours-help")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Info)
                            .tooltip(help)
                            .accessibility_label(t!("hours.guide")),
                    )
                })
                .when(self.small, |s| {
                    s.child(
                        Button::new("hours-expand")
                            .small()
                            .ghost()
                            .icon(IconName::ArrowUpRight)
                            .tooltip(t!("hours.expand"))
                            .accessibility_label(t!("hours.expand"))
                            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                                cx.emit(Event::Expand(this.target(), e.modifiers().secondary(cx)))
                            })),
                    )
                }),
        )
    }

    fn schedule_rows(&self, r: &Reading, compact: bool, p: Palette, cx: &mut Context<Self>) -> Div {
        let venue = self.venue;
        let today = venue.date(self.shown);
        let mut day = today;
        if let State::Session(b) = r.state
            && venue.date(b.start) != today
        {
            day = venue.date(b.start);
        }
        let mut schedule = venue.schedule(day);
        if schedule.bands.is_empty()
            && let Some(next) = r.next
        {
            day = venue.date(next.start);
            schedule = venue.schedule(day);
        }
        let venue_zone = Zone::Market(venue);
        let axis = self.axis.zone;
        let a = calendar::civil(day * DAY);
        let other = if axis == Zone::Utc { "UTC" } else { t!("hours.local") };
        let mirror = !compact
            && !matches!(axis, Zone::Market(_))
            && schedule.bands.iter().any(|b| axis.offset(b.start) != venue_zone.offset(b.start));
        let heading = if day == today {
            t!("hours.venue").to_owned()
        } else {
            format!("{}/{}", a.month, a.day)
        };
        let mut panel = div().flex().flex_col().w_full().min_h_0().child(
            div()
                .flex()
                .items_center()
                .h(px(if compact { 19. } else { 25. }))
                .text_size(px(10.5))
                .text_color(p.muted)
                .child(div().flex_1().truncate().child(heading))
                .child(div().child(offset(
                    venue_zone.offset(schedule.bands.first().map_or(self.shown, |b| b.start)),
                )))
                .when(mirror, |s| s.child(div().w(px(132.)).text_right().child(other))),
        );
        for (i, b) in schedule.bands.into_iter().enumerate() {
            let active = b.contains(self.shown);
            let ink = color(p, b.phase);
            let display = stamp(b, venue_zone, day);
            let local = stamp(b, axis, day);
            let to_clock = |instant| {
                let t = axis.local(instant);
                format!("{} {}", date(t), hm(t))
            };
            let end = if b.random_end {
                format!("{}–{}", to_clock(b.end - 120), hm(axis.local(b.end)))
            } else {
                to_clock(b.end)
            };
            let tip = format!(
                "{}   ·   {}  {}\n{}  →  {}  {}\n{}",
                b.phase.name(),
                date(a),
                display,
                to_clock(b.start),
                end,
                offset(axis.offset(b.end)),
                t!("hours.jump")
            );
            panel = panel.child(
                div()
                    .id(("hours-band", i))
                    .test_support()
                    .cursor_pointer()
                    .h(px(if compact { 21. } else { 28. }))
                    .text_size(px(if compact { 11. } else { 12. }))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .border_b_1()
                    .border_color(p.border.opacity(0.48))
                    .hover(move |s| s.bg(p.fill_strong))
                    .when(active, |s| s.bg(ink.alpha(0.105)).text_color(ink))
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.set(b.start, cx);
                    }))
                    .child(div().w(px(2.)).h(px(10.)).bg(ink.opacity(if active {
                        1.
                    } else {
                        0.66
                    })))
                    .child(div().flex_1().min_w_0().truncate().child(b.phase.name()))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .when(b.random_end, |s| s.text_size(px(11.)))
                            .child(display),
                    )
                    .when(mirror, |s| {
                        s.child(
                            div()
                                .text_color(p.muted)
                                .w(px(126.))
                                .text_right()
                                .whitespace_nowrap()
                                .when(local.len() > 19, |s| s.text_size(px(10.5)))
                                .child(local),
                        )
                    }),
            );
        }
        panel
    }

    fn information(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let reading = self.venue.at(self.shown);
        let compact = self.width < 760. || w.viewport_size().height < px(667.);
        let local = self.venue.local(self.shown);
        let color = tone(p, reading.state, self.shown);
        let stamp = format!("{}/{} {}", local.month, local.day, weekday(local));
        use crate::market::hours::Exception;
        let clock_change = self
            .venue
            .exception(self.venue.date(self.shown))
            .filter(|(event, _)| matches!(event, Exception::Summer | Exception::Winter))
            .map(|(event, _)| event.name());
        let detail = if clock_change.is_some() {
            clock_change
        } else if reading.state == State::Unknown {
            Some(t!("hours.unknown"))
        } else if matches!(reading.state,State::Session(b) if b.phase==Phase::GoldNight) {
            None
        } else {
            note(reading.day)
        };
        let countdown = timeline(&reading, self.shown, self.venue);
        let time = if compact && self.width < 650. {
            format!("{}  ·  {}/{}", self.venue.name(), local.month, local.day)
        } else {
            format!("{}   ·   {stamp}", self.venue.name())
        };
        let label = reading.label(self.venue, self.shown);
        let title = div()
            .flex()
            .gap(px(6.))
            .items_center()
            .child(
                div()
                    .text_size(px(if compact { 12. } else { 14. }))
                    .text_color(p.muted)
                    .min_w_0()
                    .truncate()
                    .child(time),
            )
            .when_some(detail.filter(|d| *d != label), |s, text| {
                s.child(div().text_color(p.amber).text_size(px(11.)).truncate().child(text))
            });
        let next = Button::new("hours-transition")
            .ghost()
            .xsmall()
            .icon(IconName::ArrowRight)
            .accessibility_label(t!("hours.advance"))
            .tooltip(t!("hours.advance"))
            .on_click(cx.listener(|this, _, w, cx| {
                w.focus(&this.focus, cx);
                this.next(cx);
            }));
        let time = div()
            .flex()
            .items_center()
            .gap(px(11.))
            .child(
                div()
                    .text_size(px(if compact { 28. } else { 41. }))
                    .font_weight(FontWeight::MEDIUM)
                    .child(hm(local)),
            )
            .child(
                div()
                    .text_size(px(if compact { 12. } else { 15. }))
                    .text_color(color)
                    .truncate()
                    .child(label),
            );
        let mut information = div()
            .flex()
            .flex_col()
            .min_w_0()
            .justify_center()
            .gap(px(if compact { 1. } else { 5. }))
            .child(title)
            .child(time)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(if compact { 11. } else { 12. }))
                            .min_w_0()
                            .truncate()
                            .text_color(p.muted)
                            .child(countdown),
                    )
                    .when(reading.change().is_some(), |s| s.child(next)),
            )
            .child(self.schedule_rows(&reading, compact, p, cx));
        if !compact {
            information = information.child(
                div()
                    .mt(px(6.))
                    .text_size(px(11.))
                    .whitespace_normal()
                    .text_color(p.faint)
                    .child(venue_info(self.venue)),
            );
        }
        ui::tabular(information)
    }

    fn legend(&self, p: Palette) -> impl IntoElement + use<> {
        let sun = Sun::at(self.venue, self.shown);
        let degrees = format!("{}°", format::signed(sun.elevation.to_degrees() as f64, 1));
        let value = t!("hours.sun", alt = degrees);
        let detail = format!("{}\n{}", t!("hours.lighting"), t!("hours.guide"));
        div()
            .id("hours-sun")
            .test_support()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(10.5))
            .text_color(if sun.elevation > 0. { p.brass } else { p.muted })
            .child(Icon::new(IconName::SunMoon).size(px(13.)))
            .child(value)
            .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
    }

    fn main(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let width = if self.width < 775. {
            (self.width * 0.40).max(215.)
        } else {
            (self.width * 0.37).min(384.)
        };
        let short = w.viewport_size().height < px(640.);
        let model = div()
            .relative()
            .flex_1()
            .h_full()
            .min_w_0()
            .child(self.model(p, w, cx).size_full())
            .when(!short, |s| {
                s.child(div().absolute().left(px(6.)).top(px(4.)).child(self.legend(p)))
            });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .px(px(17.))
            .pb(px(5.))
            .gap(px(if short { 12. } else { 23. }))
            .child(model)
            .child(
                div()
                    .w(px(width))
                    .flex_shrink_0()
                    .pr(px(8.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(self.information(p, w, cx)),
            )
    }

    fn compact(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let reading = self.venue.at(self.shown);
        let local = self.venue.local(self.shown);
        let color = tone(p, reading.state, self.shown);
        let short = w.viewport_size().height < px(450.);
        let next = timeline(&reading, self.shown, self.venue);
        let state = reading.label(self.venue, self.shown);
        let local = format!(
            "{}   ·   {}",
            self.venue.name(),
            relative(local, self.axis.zone.local(self.shown))
        );
        let mut head = ui::tabular(
            div()
                .flex()
                .items_center()
                .w_full()
                .px(px(16.))
                .gap_2()
                .flex_shrink_0()
                .h(px(if short { 25. } else { 33. }))
                .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(local))
                .child(div().text_color(color).text_size(px(12.)).min_w_0().truncate().child(state))
                .child(div().flex_1()),
        );
        if let Some(special) = note(reading.day).filter(|s| {
            *s != state && !matches!(reading.state,State::Session(b) if b.phase==Phase::GoldNight)
        }) {
            head =
                head.child(div().text_color(p.amber).text_size(px(11.)).truncate().child(special));
        }
        let model = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.model(p, w, cx).size_full())
            .when(!short, |s| {
                s.child(div().absolute().top(px(1.)).left(px(16.)).child(self.legend(p)))
            });
        let summary = div()
            .id("hours-skip")
            .test_support()
            .flex()
            .justify_center()
            .items_center()
            .mx(px(12.))
            .h(px(if short { 23. } else { 31. }))
            .flex_shrink_0()
            .gap(px(5.))
            .text_color(p.muted)
            .text_size(px(11.5))
            .child(next)
            .when(reading.change().is_some(), |s| {
                s.child(Icon::new(IconName::ArrowRight).size(px(11.)))
                    .cursor_pointer()
                    .hover(move |s| s.text_color(p.glow))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.next(cx);
                    }))
            });
        div().flex_1().min_h_0().flex().flex_col().child(head).child(model).child(summary)
    }

    fn bottom(&self, p: Palette) -> Div {
        let hint = if self.small {
            t!("hours.brief", year = self.venue.announced_through())
        } else {
            t!("hours.scope", venue = self.venue.name(), year = self.venue.announced_through())
        };
        let help = format!(
            "{}\n{}\n{}",
            venue_info(self.venue),
            t!("hours.scope", venue = self.venue.name(), year = self.venue.announced_through()),
            t!("hours.keys")
        );
        div()
            .h(px(if self.small { 24. } else { 31. }))
            .flex_shrink_0()
            .mx(px(if self.small { 14. } else { 20. }))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_color(p.faint)
            .child(Icon::new(IconName::Info).size(px(11.)))
            .child(
                div()
                    .id("hours-info")
                    .test_support()
                    .min_w_0()
                    .text_size(px(if self.small { 10.5 } else { 11. }))
                    .truncate()
                    .child(hint)
                    .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx)),
            )
            .when(self.width > 810., |s| {
                s.child(div().flex_1())
                    .child(div().text_size(px(11.)).text_color(p.muted).child(t!("hours.drag")))
            })
    }
}

impl Render for Hours {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let short = self.small && w.viewport_size().height < px(410.);
        div()
            .id("market-hours")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_color(p.foreground)
            .text_size(px(13.))
            .overflow_hidden()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end))
            .when(!self.small, |s| s.child(optics::ground(p, (0.36, 0.28)).absolute().inset_0()))
            .child(self.top(p, cx))
            .child(if self.small { self.compact(p, w, cx) } else { self.main(p, w, cx) })
            .child(self.lines(p, w, cx))
            .when(!short, |s| s.child(self.bottom(p)))
    }
}
