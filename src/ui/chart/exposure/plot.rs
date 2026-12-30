use super::*;

impl Panel {
    pub(super) fn field(
        &self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let e = self.edition.as_ref().unwrap();
        let pose =
            Pose { range: e.projection(e.progress.frame(w, cx)), open: self.open.frame(w, cx) };
        let screen = self.screen.clone();
        let record = e.record.clone();
        let scale = record.scale(record.full());
        let first = e.selected;
        let span = e.section();
        let series = self.lens.clone();
        let d = self.item.decimals;
        let money = move |n| format::quote(n, d);
        let locked = self.locked;
        let art = optics::plate(move |g, cx| {
            let compact = g.w < 640.;
            let rail_height = (g.h * 0.114).clamp(21., 44.);
            let h = g.h - rail_height - 60.;
            if h <= 45. || g.w < 200. {
                return;
            }
            let price_width = optics::text_width(g.window, money(scale.high), 11.);
            let width = g.w - (price_width + 26.).clamp(82., 138.);
            let left = 9.;
            let top = 3.;
            let area = g.rect(left, top, width, h);
            let rail_top = top + h + 37.;
            let rail = g.rect(left, rail_top, width, rail_height);
            screen.set(Some(Screen { plot: area, rail, pose }));
            g.fill(left, top, width, h, p.plot.opacity(0.56));
            let x_at = |i| left + width * pose.x(i, record.strip.0[i]);
            let x = x_at(first);
            let y_at = |v| top + h * pose.y(v);
            let y = y_at(record.rows[first].price);
            let mark = record.rows[first];
            let frame = pose.range;
            let pad = INSET * width;
            let edge = left + width;
            let r0 = x_at(span.start).clamp(left, edge);
            let r1 = x_at(span.end).clamp(left, edge);
            if r1 > r0 {
                g.fill(
                    r0,
                    top,
                    r1 - r0,
                    h,
                    optics::gradient(180., p.brass.opacity(0.11), p.glow.opacity(0.035)),
                );
            }
            let ticks = if h < 340. { 4 } else { 6 };
            let decimals = format::decimals(frame.high, d);
            let mut last = String::new();
            for n in 0..=ticks {
                let price = frame.low + (frame.high - frame.low) * n as f64 / ticks as f64;
                let text = format::price(price, decimals);
                if last == text {
                    continue;
                }
                let at = y_at(price);
                g.fill(left, at - 0.35, width, 0.7, p.border);
                g.fill(edge, at - 0.5, 4., 1., p.muted.opacity(0.6));
                if (y - at).abs() > 18. {
                    g.fit(
                        (g.w - 2., at),
                        text.clone(),
                        (11., g.w - edge - 8.),
                        p.muted,
                        Align::End,
                        cx,
                    );
                }
                last = text;
            }
            for &i in &record.quotes {
                let x = x_at(i);
                if x < left || x > edge {
                    continue;
                }
                let active = i == span.start || i == span.end;
                let ink = if active { p.brass.opacity(0.56) } else { p.brass.opacity(0.125) };
                g.fill(x - 0.42, top, 0.84, h, ink);
                g.fill(x - 0.5, top, 1., if active { 9. } else { 4. }, p.brass.opacity(0.8));
            }
            g.fill(left, top + 0.824 * h, width, 0.7, p.border);
            series.exposure(
                &mut Plate { window: g.window, bounds: area, w: width, h },
                record.strip.clone(),
                p.dark,
                pose,
            );
            pose.sizes(&record.strip, width, |j, size, count| {
                let x = x_at(j);
                let at = top + pose.volume(size) * h;
                let length = top + h * BASE - at;
                let ink = if count > 1 {
                    p.violet
                } else {
                    match record.strip.0[j].side {
                        1 => p.up,
                        -1 => p.down,
                        _ => p.muted,
                    }
                };
                g.fill(x - 0.77, at, 1.54, length.max(0.65), ink.opacity(0.82));
                if count > 1 {
                    g.fill(x - 1.7, at - 0.5, 3.4, 1., ink);
                    g.fill(x - 1.7, at - 2.6, 3.4, 0.85, ink);
                }
            });
            let ink = if mark.trade().is_some() { p.glow } else { p.brass };
            if let Some(trade) = mark.trade() {
                let at = top + h * pose.volume(trade.qty);
                g.dot((x, at), 3.25, p.plot);
                g.dot((x, at), 2.23, p.glow);
            }
            g.fill(x - 0.52, top, 1.04, h, ink.opacity(0.62));
            if let Some(i) =
                record.previous(first).filter(|&i| mark.trade().is_some() && i >= span.start)
            {
                let anchor = y_at(record.rows[i].price);
                g.fill(x - 1., y.min(anchor), 2., (y - anchor).abs(), ink);
                g.dot((x, anchor), 3., p.brass);
            }
            g.fill(x, y - 0.45, (edge - x + 4.).max(0.), 0.9, ink.opacity(0.79));
            g.bloom((x, y), 14., ink.opacity(0.88));
            g.dot((x, y), 4.1, ink);
            g.dot((x, y), 2.1, p.background);
            if locked {
                g.arc((x, y), 8.6, (0., std::f32::consts::TAU), 1., ink);
            }
            g.fill(edge + 4., y - 10., g.w - edge - 4., 20., ink.opacity(0.13));
            g.fit((g.w - 2., y), money(mark.price), (12.5, g.w - edge - 9.), ink, Align::End, cx);
            if frame.largest > 0. {
                g.fit(
                    (g.w - 2., top + h * 0.866),
                    format::number(frame.largest),
                    (10.5, g.w - edge - 6.),
                    p.muted,
                    Align::End,
                    cx,
                );
                g.fit(
                    (g.w - 2., top + h * BASE - 3.),
                    "0",
                    (10.5, g.w - edge - 6.),
                    p.muted,
                    Align::End,
                    cx,
                );
            }

            let rank = pose.open > 0.5;
            let label = |right: bool| {
                let f = f64::from(right);
                if rank {
                    format!("#{}", (frame.first + f * frame.steps + 1.).round() as usize)
                } else {
                    format::clock_ms(
                        (record.rows[0].at as f64 + frame.start + f * frame.duration).round()
                            as u64,
                    )
                }
            };
            let at = top + h + 13.;
            g.label((left, at), label(false), 10.7, p.muted, Align::Start, cx);
            g.label((edge, at), label(true), 10.7, p.muted, Align::End, cx);
            let center =
                if rank { t!("chart.exposure.index") } else { t!("chart.exposure.exchange") };
            g.fit(
                (left + width * 0.5, at),
                center,
                (10.8, width - 172.),
                p.muted,
                Align::Center,
                cx,
            );
            let pos = Pose { open: 0., range: scale };
            let overview = |i: usize| {
                let point = record.strip.0[i];
                let x = left + width * pos.x(i, point);
                let y = rail_top
                    + (0.12 + 0.76 * (pos.y(point.price) - ROOF) / (FLOOR - ROOF)) * rail_height;
                (x, y)
            };
            g.fill(left, rail_top, width, rail_height, p.fill);
            let view = |time: f64| {
                (left + pad + (width - 2. * pad) * ((time - scale.start) / scale.duration) as f32)
                    .clamp(left, edge)
            };
            let (a, b) = (view(frame.start), view(frame.start + frame.duration));
            g.fill(a, rail_top, (b - a).max(1.), rail_height, p.glow.opacity(0.098));
            for x in [a, b] {
                g.fill(x - 0.5, rail_top, 1., rail_height, p.glow.opacity(0.79));
            }
            let (a, b) = (overview(span.start).0, overview(span.end).0);
            g.fill(a, rail_top, (b - a).max(1.), rail_height, p.brass.opacity(0.18));
            let density = (width / record.rows.len() as f32).clamp(0.33, 1.);
            for (i, m) in record.rows.iter().enumerate() {
                let (x, y) = overview(i);
                if m.trade().is_some() {
                    g.fill(x - 0.72, y - 0.72, 1.44, 1.44, p.glow.opacity(density));
                } else {
                    g.fill(x - 0.35, rail_top, 0.7, rail_height, p.brass.opacity(0.39));
                    g.dot((x, y), 1.66, p.brass);
                }
            }
            g.dot(overview(first), 3., ink);
            let duration = format!(
                "{:.3} s",
                (record.rows[record.rows.len() - 1].at - record.rows[0].at) as f64 / 1000.
            );
            let y = rail_top + rail_height * 0.5;
            g.fit(
                (g.w - 2., if compact { y } else { y - 7. }),
                duration,
                (11., g.w - edge - 7.),
                p.foreground,
                Align::End,
                cx,
            );
            if !compact {
                g.fit(
                    (g.w - 2., y + 8.),
                    t!("chart.exposure.overview"),
                    (10., g.w - edge - 7.),
                    p.muted,
                    Align::End,
                    cx,
                );
            }
        });
        div()
            .id("exposure-plot")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .mx_3()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_move(cx.listener(Self::motion))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .child(art.absolute().inset_0())
    }
}
