//! Navigation, the watchlist and the reference switch.
use super::*;

impl Glance {
    pub(super) fn header(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        if let Some((value, _)) = &self.acknowledged {
            return div()
                .h(px(layout::HEADER))
                .flex_shrink_0()
                .flex()
                .items_center()
                .px(px(INSET))
                .gap_2()
                .child(Icon::new(IconName::BellRing).size(px(14.)).text_color(p.brass))
                .child(div().text_size(px(12.)).text_color(p.brass).child(t!("aim.saved")))
                .child(div().flex_1().min_w_0().truncate().child(value.clone()))
                .child(
                    Button::new("quick-confirmed")
                        .small()
                        .ghost()
                        .icon(IconName::ArrowUpRight)
                        .tooltip(t!("watch.alarm"))
                        .accessibility_label(t!("watch.alarm"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.acknowledged = None;
                            cx.notify();
                            this.open(Route::Alerts, false, w)
                        })),
                );
        }
        let w = self.space.width;
        let compact = w < 422.;
        let name = if crate::app::PREVIEW && w < 355. { "Preview" } else { crate::app::NAME };
        div()
            .h(px(layout::HEADER))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(if compact { 10. } else { INSET - 2. }))
            .gap(px(if compact { 4. } else { 6. }))
            .child(optics::mark(23., p).flex_shrink_0())
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(if compact { 13. } else { 14. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                Button::new("quick-map")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Keyboard)
                    .accessibility_label(t!("map.open"))
                    .tooltip(t!("map.open"))
                    .on_click(cx.listener(|this, _, w, cx| this.keymap.toggle(w, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("quick-market")
                    .small()
                    .ghost()
                    .icon(IconName::ChartNoAxesCombined)
                    .when_else(
                        compact,
                        |b| b.tooltip(t!("watch.market")),
                        |b| b.label(t!("watch.market")),
                    )
                    .accessibility_label(t!("watch.market"))
                    .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                        this.open(Route::Market, e.modifiers().secondary(cx), w)
                    })),
            )
            .when(self.target().is_some(), |s| {
                let hint = if self.pinned.is_some() { t!("desk.here") } else { t!("desk.keep") };
                s.child(
                    Button::new("quick-keep")
                        .ghost()
                        .small()
                        .icon(IconName::PictureInPicture2)
                        .tooltip(hint)
                        .accessibility_label(hint)
                        .on_click(cx.listener(|this, _, w, cx| this.detach(w, cx))),
                )
            })
            .when(self.watch.last_look.is_some() || self.wallet.visible, |s| {
                let title =
                    if self.wallet.visible { t!("changes.title") } else { t!("recap.title") };
                s.child(
                    Button::new("quick-recap")
                        .small()
                        .ghost()
                        .icon(IconName::RotateCcwClock)
                        .tooltip(format!("{title}   R"))
                        .accessibility_label(title)
                        .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                            this.recap(e.modifiers().secondary(cx), w)
                        })),
                )
            })
            .child(
                Button::new("quick-hours")
                    .small()
                    .ghost()
                    .icon(IconName::Clock)
                    .tooltip(format!("{}   T", t!("hours.title")))
                    .accessibility_label(t!("hours.title"))
                    .on_click(cx.listener(|this, _, w, cx| this.show_hours(w, cx))),
            )
            .child(
                Button::new("quick-reminders")
                    .small()
                    .ghost()
                    .icon(if self.watch.armed == 0 { IconName::Bell } else { IconName::BellRing })
                    .when(self.watch.armed > 0, |s| s.text_color(p.brass))
                    .tooltip(t!("watch.alarm"))
                    .accessibility_label(t!("watch.alarm"))
                    .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                        this.open(Route::Alerts, e.modifiers().secondary(cx), w)
                    })),
            )
            .child(
                Button::new("quick-settings")
                    .ghost()
                    .small()
                    .icon(IconName::Settings)
                    .accessibility_label(t!("tray.settings"))
                    .tooltip(t!("tray.settings"))
                    .on_click(cx.listener(|this, _, w, _| {
                        if this.screen.settings(&this.app, None).is_ok() {
                            w.remove_window()
                        }
                    })),
            )
    }

    pub(super) fn row(
        &self,
        row: &Row,
        index: usize,
        height: Pixels,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let route = self.chart_route(row);
        let active = self.active() == index;
        let narrow = self.space.width < 396.;
        let price_width = if narrow { 86. } else { 99. };
        let change_width = if narrow { 68. } else { 81. };
        let gap = if narrow { 6. } else { 8. };
        let pct = self.pct(row);
        let color = self.direction(row, pct, p);
        let quote_above =
            row.class == AssetClass::Crypto && !narrow && row.name.len() + row.detail.len() <= 10;
        let code = if quote_above || row.class == AssetClass::Gold {
            String::new()
        } else {
            row.detail.clone()
        };
        let detail = if row.stale && row.show_source {
            format!("{} · {}", row.instrument.source_label(), t!("watch.old"))
        } else if row.stale {
            t!("watch.old").into()
        } else if let Some(session) = row.session {
            format!("{} · {session}", row.instrument.provider.name())
        } else if row.class == AssetClass::Fund {
            row.nav_date().unwrap_or_else(|| row.stamp())
        } else if code.is_empty() {
            row.instrument.source_label()
        } else {
            format!("{} · {}", code, row.instrument.source_label())
        };
        let name = row.name.clone();
        let base = self.baseline(row).0;
        if row.quote.is_none() {
            return self.pending_row(row, index, active, height, p, cx);
        }
        let origin = if self.at().is_some() || self.since {
            base.map_or_else(|| "—".into(), |price| format::quote(price, row.instrument.decimals))
        } else {
            row.basis().to_owned()
        };
        div()
            .id(SharedString::from(format!("quick-row-{index}")))
            .role(Role::Button)
            .aria_label(format!("{}, {detail}", row.name))
            .aria_value(format!(
                "{} {}, {}",
                row.price,
                row.instrument.quote,
                pct.map(|v| self.print_pct(v)).unwrap_or_default()
            ))
            .aria_description(origin.clone())
            .when(active, |s| s.aria_active_descendant())
            .test_support()
            .w_full()
            .h(height)
            .flex_shrink_0()
            .px(px(if narrow { 8. } else { 10. }))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap(px(gap))
            .cursor_pointer()
            .relative()
            .when(active, |s| {
                s.bg(optics::gradient(90., p.glow.alpha(0.115), p.glow.alpha(0.028)))
                    .child(div().absolute().left_0().h(px(19.)).w(px(2.)).rounded_full().bg(p.glow))
            })
            .child(optics::emblem(row.cut, p, if narrow { 16. } else { 18. }).flex_shrink_0())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(if quote_above {
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name)
                            } else {
                                div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(
                                    optics::plate(move |g, cx| {
                                        g.fit(
                                            (0., g.h * 0.5),
                                            name,
                                            (13., g.w),
                                            p.foreground,
                                            optics::Align::Start,
                                            cx,
                                        );
                                    })
                                    .h(px(18.))
                                    .w_full(),
                                )
                            })
                            .when(quote_above, |s| {
                                s.child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(11.))
                                        .truncate()
                                        .text_color(p.muted)
                                        .child(row.detail.clone()),
                                )
                            })
                            .when(row.alerted, |s| {
                                s.child(
                                    Icon::new(IconName::BellRing).size(px(12.)).text_color(p.brass),
                                )
                            })
                            .when(row.pinned, |s| {
                                s.child(Icon::new(IconName::Pin).size(px(11.)).text_color(p.faint))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .truncate()
                            .text_color(if row.stale { p.amber } else { p.faint })
                            .child(detail),
                    ),
            )
            .child(
                watch::trail(
                    row,
                    self.watch.now,
                    self.watch.history_span,
                    if active { p.glow } else { p.muted },
                    self.at().map(|at| (at, p.brass, self.anchor(row))),
                )
                .w(px(if narrow {
                    39.
                } else if self.space.width < 418. {
                    48.
                } else {
                    61.
                }))
                .flex_shrink_0()
                .h(px(23.)),
            )
            .child(
                optics::numeric_line(
                    row.price.clone(),
                    if row.stale { p.faint } else { p.foreground },
                    13.,
                    optics::Align::End,
                )
                .w(px(price_width))
                .flex_shrink_0(),
            )
            .child(
                div()
                    .w(px(change_width))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(div().font_weight(FontWeight::MEDIUM).w_full().child(
                        optics::numeric_line(
                            pct.map(|v| self.print_pct(v)).unwrap_or_else(|| "—".into()),
                            color,
                            13.,
                            optics::Align::End,
                        ),
                    ))
                    .child(if self.at().is_some() || self.since {
                        optics::numeric_line(origin, p.faint, 10., optics::Align::End)
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(10.))
                            .text_color(p.faint)
                            .truncate()
                            .child(origin)
                            .into_any_element()
                    }),
            )
            .on_hover(cx.listener(move |this, hover: &bool, _, cx| {
                if *hover {
                    this.select(index, cx)
                }
            }))
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                this.open(route.clone(), e.modifiers().secondary(cx), w)
            }))
            .into_any_element()
    }

    pub(super) fn selector(
        &self,
        solo: Option<&solo::Solo>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut bar = div()
            .h(px(layout::SELECTOR))
            .flex_shrink_0()
            .px(px(INSET))
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(solo.map_or(t!("workspace.watchlist"), solo::Solo::title)),
            )
            .when(solo.is_none(), |s| {
                s.child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.faint)
                        .child(self.watch.rows.len().to_string()),
                )
            })
            .when_else(
                solo.is_none() && !self.awaiting(),
                |s| s.child(self.strip(p, cx)),
                |s| s.child(div().flex_1()),
            );
        if self.awaiting() {
            return bar;
        }
        if let Some(at) = self.pinned.as_ref().map(|c| c.at) {
            return bar.child(
                div()
                    .id("quick-unpin")
                    .role(Role::Button)
                    .aria_label(t!("watch.sinceAt", time = format::clock_ms(at)))
                    .aria_description(t!("watch.pinnedHint"))
                    .aria_keyshortcuts("Escape")
                    .test_support()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(7.))
                    .text_color(p.brass)
                    .text_size(px(11.))
                    .bg(p.brass.alpha(0.09))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .hover(move |s| s.bg(p.brass.alpha(0.16)))
                    .child(Icon::new(IconName::Pin).size(px(11.)))
                    .child(t!(
                        "watch.sinceAt",
                        time = if self.pinned.as_ref().is_some_and(|c| c.precise) {
                            format::clock_ms(at)
                        } else {
                            format::clock(at as f64)
                        }
                    ))
                    .child(Icon::new(IconName::Close).size(px(11.)))
                    .on_click(cx.listener(|this, _, _, cx| this.unpin(cx))),
            );
        }
        if let Some(time) = self.cursor.map(|c| c.at) {
            return bar.child(
                div()
                    .text_color(p.brass)
                    .text_size(px(11.))
                    .child(t!("watch.sinceAt", time = format::clock(time as f64))),
            );
        }
        if self.watch.last_look.is_some() {
            for (since, label) in [(false, t!("watch.reference")), (true, t!("watch.since"))] {
                let chosen = since == self.since;
                bar = bar.child(
                    div()
                        .id(if since { "quick-since" } else { "quick-reference" })
                        .role(Role::Button)
                        .aria_label(label)
                        .aria_toggled(chosen.into())
                        .test_support()
                        .px_2()
                        .py(px(3.))
                        .rounded(px(6.))
                        .text_size(px(11.))
                        .cursor_pointer()
                        .text_color(if chosen { p.glow } else { p.muted })
                        .when(chosen, |b| b.bg(p.glow.alpha(0.105)))
                        .hover(move |s| s.bg(p.fill_strong))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.since = since;
                            this.cursor = None;
                            cx.notify();
                        })),
                );
            }
        } else if !matches!(solo, Some(solo::Solo::History(_))) {
            bar =
                bar.child(div().text_size(px(11.)).text_color(p.faint).child(if solo.is_some() {
                    t!("watch.lookback")
                } else {
                    t!("watch.marketChange")
                }));
        }
        bar
    }

    pub(super) fn footer(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let status = !self.watch.caption.is_empty() && !self.awaiting();
        div()
            .h(px(layout::FOOTER))
            .flex_shrink_0()
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .border_t_1()
            .border_color(p.border)
            .when(status, |s| s.child(self.status(p, cx)))
            .child(
                div()
                    .id("quick-search")
                    .role(Role::Button)
                    .aria_label(t!("workspace.search"))
                    .aria_keyshortcuts(primary!("k"))
                    .test_support()
                    .min_w_0()
                    .when(!status, |s| s.flex_1())
                    .when(status, |s| s.flex_shrink_0())
                    .h(px(31.))
                    .px_2()
                    .rounded(px(11.))
                    .bg(p.fill.opacity(0.57))
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .gap_2()
                    .hover(move |s| s.bg(p.fill_strong))
                    .cursor_pointer()
                    .text_color(p.muted)
                    .text_size(px(12.))
                    .child(Icon::new(IconName::Search).size(px(15.)))
                    .when(!status, |s| {
                        s.child(div().flex_1().truncate().child(if self.space.width < 396. {
                            t!("workspace.search")
                        } else {
                            t!("workspace.searchPlaceholder")
                        }))
                    })
                    .child(div().text_color(p.faint).child(if cfg!(target_os = "macos") {
                        "⌘ K"
                    } else {
                        "Ctrl+K"
                    }))
                    .on_click(cx.listener(|this, _, w, _| this.search(w))),
            )
            .child(
                Button::new("quick-account")
                    .ghost()
                    .small()
                    .when(self.account.shown().is_some(), |s| s.tooltip(t!("watch.flip")))
                    .icon(if self.wallet.visible { IconName::ChartLine } else { IconName::Wallet })
                    .label(if self.wallet.visible {
                        t!("workspace.watchlist")
                    } else {
                        t!("workspace.holdings")
                    })
                    .accessibility_label(if self.wallet.visible {
                        t!("workspace.watchlist")
                    } else {
                        t!("workspace.holdings")
                    })
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_wallet(w, cx))),
            )
    }
}
