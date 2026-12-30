//! The reference can be browsed by task, or by pressing any base key.
//! Only the guide page receives the latter. No text, recording or history.
mod catalog;
use super::*;
use crate::ui::keymap::cap;
use catalog::{Section, sections};
use gpui_kit::{
    KeyDownEvent, StatefulInteractiveElement as _, TestSupportExt as _, component::Sizable as _,
};

#[derive(Default)]
pub(super) struct Guide {
    tab: usize,
    pub(super) query: Option<&'static str>,
}

impl Guide {
    pub fn scroll_id(&self) -> String {
        format!("settings-guide-{}-{}", self.tab, self.query.unwrap_or_default())
    }

    fn reset(view: &mut SettingsView, w: &mut Window, cx: &mut Context<SettingsView>) {
        view.guide.query = None;
        view.seal.update(cx, |s, cx| s.type_key(None, false, cx));
        view.navigation[Page::Guide as usize].focus(w, cx);
        cx.notify();
    }

    fn physical(name: &str) -> &str {
        match name {
            "?" | "／" | "？" => "/",
            "delete" => "backspace",
            _ => name,
        }
    }
    pub(super) fn up(
        view: &mut SettingsView,
        event: &gpui_kit::KeyUpEvent,
        _: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        let k = Self::physical(&event.keystroke.key);
        if view.guide.query == Some(k) {
            view.seal.update(cx, |s, cx| s.lift_key(k, cx));
        }
    }
    pub(super) fn key(
        view: &mut SettingsView,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        if view.page != Page::Guide || event.is_held {
            return;
        }
        let k = &event.keystroke;
        if k.modifiers.control || k.modifiers.platform || k.modifiers.alt || k.modifiers.function {
            return;
        }
        let key = match k.key.as_str() {
            "escape" if view.guide.query.is_some() => {
                Self::reset(view, w, cx);
                w.prevent_default();
                cx.stop_propagation();
                return;
            }
            other => Self::physical(other),
        };
        // Keep Tab traversal and keyboard activation of other navigation
        // buttons available, including during a reverse lookup.
        if matches!(key, "enter" | "space")
            && view.navigation.iter().take(Page::Guide as usize).any(|h| h.is_focused(w))
        {
            return;
        }
        let Some(base) = sections()
            .iter()
            .flat_map(|s| s.rows.iter())
            .find_map(|(binding, _)| binding.find(key))
        else {
            return;
        };
        view.guide.query = Some(base);
        view.seal.update(cx, |s, cx| s.type_key(Some(base), true, cx));
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn hint(
        &self,
        p: Palette,
        cx: &mut Context<SettingsView>,
    ) -> impl IntoElement + use<> {
        let key = self.query;
        let caption =
            key.map_or_else(|| t!("guide.try").to_owned(), |k| format!("{}   ·   Esc", cap(k)));
        Button::new("guide-listen")
            .small()
            .ghost()
            .label(caption)
            .icon(if key.is_some() { IconName::Close } else { IconName::Keyboard })
            .text_color(if key.is_some() { p.brass } else { p.glow })
            .tooltip(t!("guide.lookup"))
            .on_click(cx.listener(|this, _, w, cx| Self::reset(this, w, cx)))
    }

    pub(super) fn tabs(
        &self,
        p: Palette,
        inset: f32,
        cx: &mut Context<SettingsView>,
    ) -> impl IntoElement + use<> {
        let categories = [
            t!("guide.workspace"),
            t!("guide.bar"),
            t!("guide.research"),
            t!("guide.chart"),
            t!("workspace.holdings"),
            t!("watch.market"),
        ];
        let current = self.tab;
        let active = self.query.is_none();
        div().flex().flex_shrink_0().flex_wrap().px(px(inset)).pb_1().gap_1().children(
            categories.into_iter().enumerate().map(|(index, label)| {
                let selected = active && current == index;
                Button::new(("guide-tab", index))
                    .ghost()
                    .compact()
                    .label(label)
                    .toggled(selected)
                    .when(selected, |b| b.text_color(p.glow).bg(p.glow.alpha(0.13)))
                    .on_click(cx.listener(move |view, _, w, cx| {
                        view.guide.tab = index;
                        Self::reset(view, w, cx);
                    }))
            }),
        )
    }

    pub(super) fn render(
        &self,
        p: Palette,
        header_height: f32,
        w: &Window,
        cx: &mut Context<SettingsView>,
    ) -> impl IntoElement + use<> {
        // Compact tabs use two rems plus the quarter-rem bottom inset.
        // Wrapped translations may still increase an individual row.
        let space = f32::from(w.viewport_size().height - gpui_kit::component::TITLE_BAR_HEIGHT)
            - 1.
            - header_height
            - 2.25 * f32::from(w.rem_size());
        let row = ui::widgets::row_pitch(space, w.scale_factor(), 36., 41.).0;
        let mut list = div().flex().flex_col().flex_shrink_0();
        let mut n = 0;
        for Section { tab, name, rows } in sections() {
            if self.query.is_none() && tab != self.tab {
                continue;
            }
            let mut first = true;
            for (binding, label) in rows {
                if self.query.is_some_and(|k| binding.find(k).is_none()) {
                    continue;
                }
                let tint = p.series[tab];
                if first && self.query.is_none() && n != 0 {
                    list = list.child(
                        div()
                            .flex()
                            .gap_3()
                            .h(px(row))
                            .items_center()
                            .text_color(tint)
                            .text_size(px(12.))
                            .font_semibold()
                            .child(name)
                            .child(div().flex_1().h(px(1.)).bg(optics::gradient(
                                90.,
                                tint.opacity(0.38),
                                tint.opacity(0.),
                            ))),
                    );
                }
                let search = self.query.is_some();
                let key = binding.single().filter(|k| self.query != Some(*k));
                let chip = div()
                    .id(("guide-key", n))
                    .test_support()
                    .flex_shrink_0()
                    .text_color(if search { p.brass } else { p.foreground })
                    .text_size(px(12.))
                    .px_2()
                    .py(px(3.))
                    .bg(if search { p.brass.opacity(0.08) } else { p.fill })
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if search { p.brass.opacity(0.28) } else { p.border })
                    .when_some(key, |d, k| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(p.fill_strong).border_color(p.glow))
                            .on_click(cx.listener(move |view, _, w, cx| {
                                view.guide.query = Some(k);
                                view.seal.update(cx, |s, cx| s.type_key(Some(k), false, cx));
                                view.navigation[Page::Guide as usize].focus(w, cx);
                                cx.notify();
                            }))
                    })
                    .child(binding.caption());
                let mut line = div()
                    .id(("guide-action", n))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .flex_shrink_0()
                    .py(px(4.))
                    .min_h(px(row))
                    .border_b_1()
                    .border_color(p.border);
                if search {
                    line = line.child(
                        div()
                            .w(px(120.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(2.)).h(px(17.)).rounded_full().bg(tint.opacity(0.82)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_size(px(11.5))
                                    .text_color(p.muted)
                                    .child(name),
                            ),
                    );
                } else {
                    line = line.child(
                        optics::plate(move |g, _| {
                            let y = g.h * 0.5;
                            let ink = if first { tint } else { p.muted };
                            g.fill(1., y, 7., 0.8, p.input);
                            g.dot((1.4, y), 1.25, ink);
                        })
                        .w(px(10.))
                        .h(px(17.))
                        .flex_shrink_0(),
                    );
                }
                list = list.child(ui::tabular(
                    line.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .whitespace_normal()
                            .child(label),
                    )
                    .child(chip),
                ));
                n += 1usize;
                first = false;
            }
        }
        list
    }
}
