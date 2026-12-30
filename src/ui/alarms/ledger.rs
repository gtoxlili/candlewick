//! Virtual rows, stable during updates. Never bind a destructive action to
//! a list index: the quote thread may fire an alert between down and up.

use super::*;
use gpui_kit::{ClickEvent, SharedString};

#[derive(Clone, Copy)]
struct Columns {
    w: f32,
    actions: f32,
    metric: f32,
}

impl Columns {
    fn new(width: f32, archive: bool) -> Self {
        let compact = width < 740.;
        Self {
            w: if compact {
                107.
            } else if width < 920. {
                131.
            } else {
                167.
            },
            actions: if archive { 115. } else { 61. },
            metric: if archive {
                if compact { 91. } else { 134. }
            } else if compact {
                97.
            } else {
                135.
            },
        }
    }
}

impl Monitor {
    fn rearm(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        match api::rearm_alert(&self.app, id, None) {
            Ok(alarm) => {
                self.show(false, w, cx);
                self.reload(cx);
                if let Some(i) = self.active.iter().position(|r| r.alert.id == alarm.id) {
                    self.choose(i, w, cx);
                }
            }
            Err(e) => {
                self.problem = Some(e.to_string());
                cx.notify();
            }
        }
    }

    fn remove(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.confirm.as_deref() == Some(key) {
            self.confirm = None;
            self.problem = api::remove_alert(&self.app, key).err().map(|e| e.to_string());
        } else {
            self.confirm = Some(key.to_owned());
        }
        cx.notify();
    }

    fn row(
        &self,
        index: usize,
        height: gpui_kit::Pixels,
        active: bool,
        col: Columns,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(reading) = self.rows().get(index) else { return div().into_any_element() };
        let alert = &reading.alert;
        let instrument = &alert.instrument;
        let route = Route::alert(alert);
        let id = &alert.id;
        let delete = id.clone();
        let rearm = id.clone();
        let hover = id.clone();
        let full = instrument.pair_label();
        let quote = instrument.quote.clone();
        let source = instrument.provider.name();
        let ink = reading.ink(p);
        let fresh = reading.current.is_some();
        let color = if !fresh && !self.archive { p.faint } else { ink };
        let target = reading.target();
        let price = reading.price();
        let stamp = reading.stamp();
        let help = format!("{full}   {target} {quote}\n{source}   {price} {quote}   ·   {stamp}");
        let origin = format!("{source}  ·  {quote}");
        let move_to = reading.gap().map(editor::gap);
        let side = if let Some(trigger) = alert.triggered {
            let time = crate::calendar::local((trigger.fired_at / 1000.) as i64);
            div().flex().flex_col().items_end().child(format::clock(trigger.fired_at)).child(
                div()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(format!("{}/{}/{}", time.year, time.month, time.day)),
            )
        } else if let Some(gap) = move_to {
            div().text_color(color).child(gap)
        } else {
            div().text_size(px(11.)).whitespace_normal().text_color(p.amber).child(if fresh {
                t!("monitor.pending")
            } else {
                t!("monitor.waiting")
            })
        };
        let confirming = self.confirm.as_ref() == Some(id);
        let mut actions = div().flex_shrink_0().flex().items_center().justify_end().gap_1();
        if self.archive && !confirming {
            if fresh {
                actions = actions.child(
                    Button::new(SharedString::from(format!("again-{id}")))
                        .xsmall()
                        .ghost()
                        .label(t!("chart.alertRearm"))
                        .accessibility_label(t!("chart.alertRearm"))
                        .on_click(cx.listener(move |this, _, w, cx| this.rearm(&rearm, w, cx))),
                );
            } else {
                let here = route.clone();
                actions = actions.child(
                    Button::new(SharedString::from(format!("read-{id}")))
                        .xsmall()
                        .ghost()
                        .icon(IconName::ArrowUpRight)
                        .label(t!("monitor.chart"))
                        .tooltip(t!("monitor.focus"))
                        .accessibility_label(t!("monitor.focus"))
                        .on_click(cx.listener(move |this, _, _, _| {
                            let _ = window::show(&this.app, here.clone());
                        })),
                );
            }
        }
        let close = Button::new(SharedString::from(format!("delete-{id}")))
            .xsmall()
            .ghost()
            .accessibility_label(t!("chart.alertRemove"))
            .tooltip(t!("chart.alertRemove"))
            .when(confirming, |s| {
                s.text_color(p.red).bg(p.red.alpha(0.11)).label(t!("monitor.confirm"))
            })
            .when(!confirming, |s| s.icon(IconName::Close))
            .on_click(cx.listener(move |this, _, _, cx| this.remove(&delete, cx)));
        actions = actions.child(close);
        let number = |text: String| {
            div()
                .w(px(col.w))
                .flex_shrink_0()
                .text_right()
                .text_size(px(if text.len() > 13 { 11. } else { 13. }))
                .truncate()
                .child(text)
        };
        let click = id.clone();
        let open = route.clone();
        let data = div()
            .id(SharedString::from(format!("alarm-{id}")))
            .role(gpui_kit::Role::Button)
            .aria_label(full.clone())
            .aria_description(help.clone())
            .aria_selected(active)
            .test_support()
            .cursor_pointer()
            .min_w_0()
            .flex_1()
            .flex()
            .items_center()
            .gap_2()
            .h_full()
            .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .child(div().size(px(6.)).rounded_full().bg(color).flex_shrink_0())
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().font_weight(FontWeight::MEDIUM).truncate().child(full))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(origin),
                            ),
                    ),
            )
            .child(number(target).text_color(color))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .w(px(col.w))
                    .flex_shrink_0()
                    .child(number(price))
                    .when(col.w >= 131. && reading.last().is_some(), |s| {
                        s.child(
                            div()
                                .max_w_full()
                                .text_size(px(10.))
                                .text_color(p.muted)
                                .truncate()
                                .child(stamp),
                        )
                    }),
            )
            .child(div().w(px(col.metric)).flex_shrink_0().flex().justify_end().child(side))
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                if event.modifiers().secondary(cx) {
                    let _ = window::show_new(&this.app, route.clone());
                } else if let Some(index) = this.rows().iter().position(|row| row.alert.id == click)
                {
                    this.choose(index, w, cx);
                }
            }));
        let action = Button::new(SharedString::from(format!("view-{id}")))
            .xsmall()
            .ghost()
            .icon(IconName::ArrowUpRight)
            .tooltip(t!("monitor.chart"))
            .accessibility_label(t!("monitor.chart"))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let route = open.clone();
                let _ = if event.modifiers().secondary(cx) {
                    window::show_new(&this.app, route)
                } else {
                    window::show(&this.app, route)
                };
            }));
        ui::tabular(
            div()
                .id(("alert-row", index))
                .test_support()
                .h(height)
                .w_full()
                .flex()
                .items_center()
                .pl_2()
                .pr(px(13.))
                .border_b_1()
                .border_color(p.border.opacity(0.76))
                .when(active, |s| {
                    s.bg(optics::gradient(90., color.alpha(0.114), color.alpha(0.01)))
                })
                .hover(move |s| s.bg(p.fill_strong))
                .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                    if *inside {
                        this.hover = Some(hover.clone());
                    } else if this.hover.as_ref() == Some(&hover) {
                        this.hover = None;
                    }
                    cx.notify();
                }))
                .child(data)
                .child(
                    div()
                        .w(px(col.actions))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_end()
                        .when(!confirming && (!self.archive || fresh), |s| s.child(action))
                        .child(actions),
                ),
        )
        .into_any_element()
    }

    pub(super) fn ledger(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let col = Columns::new(self.width, self.archive);
        let archive = self.archive;
        let selected = self.selected();
        let title = div()
            .flex()
            .items_center()
            .h(px(31.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.border)
            .text_size(px(11.))
            .text_color(p.muted)
            .gap_2()
            .pl_2()
            .pr(px(13.))
            .child(div().flex_1().truncate().child(t!("study.instrument")))
            .child(div().w(px(col.w)).text_right().child(t!("monitor.threshold")))
            .child(div().w(px(col.w)).text_right().child(if archive {
                t!("monitor.observed")
            } else {
                t!("monitor.price")
            }))
            .child(div().w(px(col.metric)).text_right().child(if archive {
                t!("monitor.written")
            } else {
                t!("monitor.distance")
            }))
            .child(div().w(px(col.actions - 8.)));
        let view = cx.entity();
        let list = ui::widgets::Ledger::new("alert-registry", 48., 55.).list(
            self.rows().len(),
            &self.scroll,
            move |range, height, _, cx| {
                view.update(cx, |this, cx| {
                    range
                        .map(|index| this.row(index, height, selected == Some(index), col, p, cx))
                        .collect()
                })
            },
        );
        div()
            .mx(px(18.))
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(title)
            .child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.scroll))
    }
}
