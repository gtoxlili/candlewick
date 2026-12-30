//! Before the first quote the watchlist represents subscriptions, not zeroes.
use super::*;
use gpui_kit::component::tooltip::Tooltip;

impl Glance {
    pub(super) fn awaiting(&self) -> bool {
        !self.watch.rows.is_empty() && self.watch.rows.iter().all(|row| row.quote.is_none())
    }

    fn sources(&self, w: &mut Window) {
        if self.screen.settings(&self.app, Some(ui::settings::Page::MarketData)).is_ok() {
            w.remove_window();
        }
    }

    pub(super) fn arrival(&self, phase: f32, p: Palette, cx: &mut Context<Self>) -> Div {
        let caption = if self.watch.caption.is_empty() {
            t!("watch.waiting").to_owned()
        } else {
            self.watch.caption.clone()
        };
        let yaw = -0.23 - (1. - ui::ease_out(phase)) * 0.91;
        div()
            .flex_shrink_0()
            .h(px(self.space.lens + self.space.trace))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .child(
                self.lens
                    .element(candlewick_prism::Glass::Mark, p, phase, (yaw, -0.13))
                    .w(px(308.))
                    .h(px((self.space.lens + self.space.trace - 87.).max(90.))),
            )
            .child(
                div()
                    .px(px(INSET))
                    .max_w_full()
                    .text_size(px(14.))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(caption),
            )
            .child(
                Button::new("quick-sources")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowUpRight)
                    .label(t!("settings.marketData"))
                    .text_color(p.glow)
                    .on_click(cx.listener(|this, _, w, _| this.sources(w))),
            )
    }

    pub(super) fn status(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hint = self.watch.caption.clone();
        div()
            .id("quick-source-status")
            .role(Role::Button)
            .aria_label(hint.clone())
            .aria_description(t!("settings.marketData"))
            .test_support()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_1()
            .h(px(31.))
            .text_size(px(11.5))
            .text_color(p.amber)
            .rounded(px(7.))
            .px_1()
            .hover(move |s| s.bg(p.fill_strong))
            .cursor_pointer()
            .tooltip(move |w, cx| {
                Tooltip::new(format!("{}   ·   {}", hint, t!("settings.marketData"))).build(w, cx)
            })
            .on_click(cx.listener(|this, _, w, _| this.sources(w)))
            .child(div().min_w_0().truncate().child(self.watch.caption.clone()))
            .child(Icon::new(IconName::ArrowUpRight).size(px(11.)))
    }

    pub(super) fn pending_row(
        &self,
        row: &Row,
        index: usize,
        active: bool,
        height: Pixels,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let route = Route::chart(row.instrument.clone());
        let status = bar::Indicator::quote(&self.app.shared().model(), &row.instrument, false);
        let ink = if status.glyph == bar::Glyph::Loading { p.muted } else { p.brass };
        let note = status.note.unwrap_or_else(|| t!("watch.waiting").to_owned());
        let label =
            if self.awaiting() { row.instrument.provider.name().to_owned() } else { note.clone() };
        let name = if row.show_source && !self.awaiting() {
            row.instrument.quote_label()
        } else {
            row.instrument.pair_label()
        };
        let hint = format!("{name}   ·   {note}");
        div()
            .id(SharedString::from(format!("quick-row-{index}")))
            .role(Role::Button)
            .aria_label(hint.clone())
            .when(active, |s| s.aria_active_descendant())
            .test_support()
            .w_full()
            .h(height)
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(11.))
            .cursor_pointer()
            .rounded(px(8.))
            .gap_2()
            .when(active, |s| s.bg(p.glow.alpha(0.087)))
            .child(optics::emblem(row.cut, p, 18.))
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
            .when(row.pinned, |s| {
                s.child(Icon::new(IconName::Pin).size(px(11.)).text_color(p.muted))
            })
            .child(div().flex_1().h(px(0.8)).bg(optics::gradient(
                90.,
                p.border.alpha(0.),
                p.border,
            )))
            .child(div().min_w_0().text_size(px(11.)).text_color(ink).truncate().child(label))
            .child(Icon::new(IconName::ArrowUpRight).size(px(12.)).text_color(p.faint))
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .on_hover(cx.listener(move |this, hover: &bool, _, cx| {
                if *hover {
                    this.select(index, cx)
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                this.open(route.clone(), event.modifiers().secondary(cx), w)
            }))
            .into_any_element()
    }
}
