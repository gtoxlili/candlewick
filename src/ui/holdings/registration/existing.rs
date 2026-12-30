//! Show quantities of the same underlying, but never combine the costs
//! of two different quote instruments.
use super::*;
use crate::{
    format,
    market::ProviderId,
    ui::optics::{self, Align},
};
use gpui_kit::{
    AnyElement, UniformListScrollHandle,
    assets::IconName,
    component::{Icon, scroll::ScrollableElement as _, tooltip::Tooltip},
    uniform_list,
};
use std::sync::Arc;

#[derive(Clone, PartialEq)]
enum Record {
    Manual(Box<Holding>),
    Account { exchange: ProviderId, amount: f64, cached: bool },
}

#[derive(Default)]
pub(super) struct Records {
    items: Arc<[Record]>,
    scroll: UniformListScrollHandle,
}

impl PartialEq for Records {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl Records {
    pub(super) fn read(app: &App, item: &Instrument) -> Self {
        let asset = item.metadata().asset_id;
        let id = item.id();
        let model = app.shared().model();
        let mut items: Vec<_> = model
            .manual
            .entries
            .iter()
            .filter(|h| h.input.instrument.metadata().asset_id == asset)
            .map(|h| Record::Manual(Box::new(h.clone())))
            .collect();
        items.sort_by_key(|row| matches!(row, Record::Manual(h) if h.input.instrument.id() != id));
        for a in model.accounts.values() {
            let Some(holdings) = &a.holdings else { continue };
            let Some(value) = holdings.assets.iter().find(|v| v.id == asset) else { continue };
            let cached =
                a.error.is_some() || holdings.receipts.iter().any(|r| r.cached() && r.has(value));
            items.push(Record::Account { exchange: a.exchange, amount: value.amount, cached });
        }
        Self { items: items.into(), scroll: UniformListScrollHandle::new() }
    }

    pub(super) fn rows(&self, app: &App, p: Palette) -> Option<impl IntoElement + use<>> {
        let count = self.items.len();
        if count == 0 {
            return None;
        }
        let app = app.clone();
        let items = self.items.clone();
        let list = uniform_list("registration-peers", count, move |range, _, _| {
            range.map(|i| items[i].row(i, &app, p)).collect()
        })
        .track_scroll(&self.scroll)
        .size_full();
        Some(
            div()
                .id("registration-existing")
                .test_support()
                .flex()
                .flex_col()
                .gap(px(2.))
                .text_size(px(11.))
                .text_color(p.muted)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(IconName::Wallet).size(px(12.)).text_color(p.glow))
                        .child(t!("holdings.manual.already", count = count)),
                )
                .child(
                    div()
                        .relative()
                        .h(px(32. * count.min(2) as f32))
                        .child(list)
                        .vertical_scrollbar(&self.scroll),
                ),
        )
    }
}

impl Record {
    fn row(&self, i: usize, app: &App, p: Palette) -> AnyElement {
        let (label, detail, amount, basis, cached) = match self {
            Self::Manual(h) => {
                let input = &h.input;
                let item = &input.instrument;
                let cost = input
                    .cost
                    .map(|n| format!("{} {}", format::threshold(n, item.decimals), item.quote));
                (
                    input.platform.clone(),
                    item.provider.name(),
                    input.amount,
                    cost.unwrap_or_else(|| "—".into()),
                    false,
                )
            }
            Self::Account { exchange, amount, cached } => (
                exchange.name().to_owned(),
                if *cached { t!("watch.old") } else { t!("holdings.manual.synced") },
                *amount,
                "—".to_owned(),
                *cached,
            ),
        };
        let amount = format::number(amount);
        let note = match self {
            Self::Manual(h) => format!(
                "{}   ·   {}\n{}   ·   {}\n{}  {amount}   ·   {}  {basis}",
                label,
                detail,
                h.input.instrument.pair_label(),
                h.input.instrument.quote,
                t!("holdings.amount"),
                t!("capital.cost")
            ),
            Self::Account { .. } => format!("{label}   ·   {detail}\n{}", t!("capital.formHint")),
        };
        let row = div()
            .id(("registration-peer", i))
            .test_support()
            .w_full()
            .min_w_0()
            .flex()
            .gap_2()
            .items_center()
            .pr(px(14.))
            .h(px(32.))
            .border_b_1()
            .border_color(p.border.opacity(0.63))
            .tooltip(move |w, cx| Tooltip::new(note.clone()).build(w, cx))
            .child(div().flex_1().min_w_0().truncate().text_color(p.foreground).child(label))
            .child(
                div()
                    .w(px(64.))
                    .flex_shrink_0()
                    .truncate()
                    .when(cached, |s| s.text_color(p.amber))
                    .child(detail),
            )
            .child(
                optics::numeric_line(amount, p.foreground, 12., Align::End)
                    .w(px(91.))
                    .flex_shrink_0(),
            )
            .child(
                optics::numeric_line(basis, p.muted, 11., Align::End).w(px(106.)).flex_shrink_0(),
            );
        match self {
            Self::Manual(h) => {
                let record = h.clone();
                let app = app.clone();
                row.cursor_pointer()
                    .hover(move |s| s.bg(p.fill))
                    .child(
                        Icon::new(IconName::Pencil)
                            .size(px(12.))
                            .flex_shrink_0()
                            .text_color(p.glow),
                    )
                    .on_click(move |_, w, cx| {
                        open(&app, Target::Edit(record.clone()), w, cx);
                    })
                    .into_any_element()
            }
            Self::Account { .. } => row.child(div().w(px(12.)).flex_shrink_0()).into_any_element(),
        }
    }
}
