//! A disconnected source can't recover by retrying. Keep the symbol and
//! its drawings, remove stale market panels and offer the direct action.
use super::*;
use crate::ui::{
    closes,
    optics::Reveal,
    prism::{Gauge, Prism},
};
use gpui_kit::{FontWeight, KeyDownEvent, assets::IconName, component::button::Button};

pub(super) struct Placeholder {
    prism: Prism,
    opened: Reveal,
    cut: candlewick_prism::Cut,
}

impl ChartView {
    pub(super) fn unavailable(
        &mut self,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = Palette::current(&self.app, cx);
        let item = self.model.read(cx).instrument().expect("access belongs to a source");
        let meta = item.metadata();
        let cut = Gauge::cut(meta.asset_class, &meta.asset_id);
        let symbol = item.pair_label();
        let caption = closes::disconnected(item.provider);
        let mount = self.offline.get_or_insert_with(|| Placeholder {
            prism: Prism::default(),
            opened: Reveal::start(cx),
            cut,
        });
        if mount.cut != cut {
            mount.cut = cut;
            mount.opened = Reveal::start(cx);
        }
        let phase = mount.opened.phase(640., w, cx);
        let art = mount.prism.element(
            candlewick_prism::Glass::Quote(cut, None),
            p,
            phase,
            (-0.59 + (1. - phase).powi(3), -0.30),
        );
        let height = (f32::from(w.viewport_size().height) * 0.49).clamp(130., 325.);
        div()
            .id("source-access")
            .test_support()
            .track_focus(&self.overlay.read(cx).focus_handle())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(p.foreground)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if !e.is_held && !e.keystroke.modifiers.modified() && e.keystroke.key == "enter" {
                    let _ = closes::open_source(&this.app);
                    cx.stop_propagation();
                }
            }))
            .child(art.h(px(height)).w_full().max_w(px(454.)))
            .child(
                div()
                    .max_w_full()
                    .px_3()
                    .truncate()
                    .text_size(px(19.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(symbol),
            )
            .child(
                div()
                    .max_w_full()
                    .px_3()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .child(caption),
            )
            .child(
                div().mt_2().child(
                    Button::new("source-resolve")
                        .ghost()
                        .text_color(p.glow)
                        .icon(if crate::app::PREVIEW {
                            IconName::Search
                        } else {
                            IconName::Settings
                        })
                        .label(closes::source_action())
                        .on_click(cx.listener(|this, _, _, _| {
                            let _ = closes::open_source(&this.app);
                        })),
                ),
            )
    }
}
