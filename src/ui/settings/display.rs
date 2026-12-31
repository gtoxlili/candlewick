//! What the menu bar or taskbar shows, and which colors prices use.

use super::parts;
use crate::{
    api,
    app::{App, Topic},
    bar::{self, Glyph, Ticker},
    currency::Currency,
    model::{ColorScheme, Settings, WatchScale},
    ui::{self, theme::Palette},
};
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Task, Window,
    component::{
        IndexPath,
        select::{Select, SelectEvent, SelectItem, SelectState},
    },
    div,
    prelude::FluentBuilder as _,
    px, svg,
};

#[derive(Clone, PartialEq, Eq)]
enum BarSource {
    None,
    Holdings,
    Instrument(String),
}

#[derive(Clone, PartialEq, Eq)]
struct BarChoice {
    label: SharedString,
    source: BarSource,
}

impl SelectItem for BarChoice {
    type Value = BarSource;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &BarSource {
        &self.source
    }
}

fn bar_choices(app: &App) -> (Vec<BarChoice>, BarSource) {
    let model = app.shared().model();
    let mut choices =
        vec![BarChoice { label: t!("settings.display.none").into(), source: BarSource::None }];
    let has_holdings = model.has_holdings();
    if has_holdings {
        choices.push(BarChoice {
            label: t!("settings.display.totalHoldings").into(),
            source: BarSource::Holdings,
        });
    }
    choices.extend(model.settings.watchlist.iter().map(|instrument| BarChoice {
        label: instrument.quote_label().into(),
        source: BarSource::Instrument(instrument.id()),
    }));
    let selected = if model.settings.holdings_in_bar && has_holdings {
        BarSource::Holdings
    } else {
        model.settings.pinned().map_or(BarSource::None, |item| BarSource::Instrument(item.id()))
    };
    (choices, selected)
}

pub struct DisplaySection {
    app: App,
    source: Entity<SelectState<Vec<BarChoice>>>,
    visible: bool,
    sample: Option<Ticker>,
    choices: Vec<BarChoice>,
    _subscription: Subscription,
    /// Why a change was refused, as the last save reported it.
    error: Option<String>,
    _observers: Vec<Task<()>>,
}

impl DisplaySection {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (choices, selected) = bar_choices(&app);
        let index = choices.iter().position(|choice| choice.source == selected);
        let source =
            cx.new(|cx| SelectState::new(choices.clone(), index.map(IndexPath::new), window, cx));
        let subscription = cx.subscribe_in(
            &source,
            window,
            |this, _, event: &SelectEvent<Vec<BarChoice>>, window, cx| {
                if let SelectEvent::Confirm(Some(source)) = event {
                    this.set(
                        |settings| {
                            settings.holdings_in_bar = *source == BarSource::Holdings;
                            for item in &mut settings.watchlist {
                                item.pinned =
                                    matches!(source, BarSource::Instrument(id) if item.id() == *id);
                            }
                        },
                        cx,
                    );
                    this.sync_source(window, cx);
                }
            },
        );
        let observers = vec![
            ui::observe_in(&app, Topic::Locale, window, cx, Self::sync_source),
            ui::observe_in(&app, Topic::Settings, window, cx, Self::sync_source),
            ui::observe_in(&app, Topic::Portfolio, window, cx, |this, w, cx| {
                if this.visible {
                    this.sync_source(w, cx);
                }
            }),
            ui::on_change(&app, Topic::Quotes, cx, Self::sync_sample),
            ui::on_change(&app, Topic::Looks, cx, Self::sync_sample),
        ];
        Self {
            app,
            visible: false,
            sample: None,
            source,
            choices,
            error: None,
            _subscription: subscription,
            _observers: observers,
        }
    }

    pub fn active(&mut self, yes: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.visible = yes;
        if yes {
            self.sync_source(w, cx);
            cx.notify();
        } else {
            self.sample = None;
        }
    }

    fn sync_sample(&mut self, cx: &mut Context<Self>) {
        if self.visible {
            let sample = bar::preview(&self.app.shared().model());
            if self.sample != sample {
                self.sample = sample;
                cx.notify();
            }
        }
    }

    fn sync_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (choices, selected) = bar_choices(&self.app);
        if self.visible {
            self.sample = bar::preview(&self.app.shared().model());
        }
        if choices != self.choices {
            self.source.update(cx, |select, cx| select.set_items(choices.clone(), window, cx));
            self.choices = choices;
        }
        if self.source.read(cx).selected_value() != Some(&selected) {
            self.source.update(cx, |select, cx| select.set_selected_value(&selected, window, cx));
        }
    }

    fn set(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        self.error = parts::update_settings(&self.app, change).err();
        cx.notify();
    }
}

/// The scheme a "Red for up" switch turned on or off selects.
fn color_scheme(red_up: bool) -> ColorScheme {
    if red_up { ColorScheme::RedUp } else { ColorScheme::GreenUp }
}

impl Render for DisplaySection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = api::get_settings(&self.app);
        let p = Palette::current(&self.app, cx);
        let this = cx.entity().downgrade();

        let label = t!("settings.display.source");
        let source = parts::picker_row(
            label,
            ui::tabular(
                Select::new(&self.source)
                    .id("bar-source")
                    .accessibility_label(label)
                    .w(px(244.))
                    .menu_width(px(304.)),
            ),
        );

        let currency = {
            let this = this.clone();
            parts::picker_row(
                t!("settings.display.currency"),
                ui::widgets::pill_tabs(
                    "display-currency",
                    Currency::ALL.map(|currency| gpui_kit::SharedString::from(currency.code())),
                    settings.currency as usize,
                    move |index, _, cx| {
                        let currency = Currency::ALL[*index];
                        let _ = this.update(cx, |this, cx| {
                            this.set(|settings| settings.currency = currency, cx)
                        });
                    },
                ),
            )
        };

        let symbol = {
            let this = this.clone();
            parts::switch_row(
                "display-show-symbol",
                if self.source.read(cx).selected_value() == Some(&BarSource::Holdings) {
                    t!("settings.display.showPortfolioIcon")
                } else {
                    t!("settings.display.showSymbol")
                },
                settings.show_symbol,
                false,
                move |on, _, cx| {
                    let _ = this
                        .update(cx, |this, cx| this.set(|settings| settings.show_symbol = *on, cx));
                },
            )
        };
        let change = {
            let this = this.clone();
            parts::switch_row(
                "display-show-change",
                t!("settings.display.showChange"),
                settings.show_change,
                false,
                move |on, _, cx| {
                    let _ = this
                        .update(cx, |this, cx| this.set(|settings| settings.show_change = *on, cx));
                },
            )
        };
        let colors = {
            let this = this.clone();
            parts::switch_row(
                "display-red-up",
                t!("settings.display.redUp"),
                settings.color_scheme == ColorScheme::RedUp,
                false,
                move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.set(|settings| settings.color_scheme = color_scheme(*on), cx);
                    });
                },
            )
        };

        let candles = {
            let selected =
                WatchScale::CHOICES.iter().position(|&s| s == settings.watch_scale).unwrap_or(0);
            let tabs = ui::widgets::pill_tabs(
                "watch-scale",
                WatchScale::CHOICES.map(|scale| {
                    scale.map_or_else(
                        || SharedString::from(t!("settings.display.off")),
                        |s| SharedString::from(s.label()),
                    )
                }),
                selected,
                cx.listener(|this, index: &usize, _, cx| {
                    this.set(|s| s.watch_scale = WatchScale::CHOICES[*index], cx)
                }),
            );
            parts::picker_row(t!("settings.display.wicks"), tabs)
        };
        let small_assets = {
            const LIMITS: [u32; 4] = [0, 1, 10, 100];
            let selected = LIMITS.iter().position(|&v| v == settings.hide_below_usd).unwrap_or(0);
            let tabs = ui::widgets::pill_tabs(
                "hide-small-assets",
                LIMITS.map(|amount| match amount {
                    0 => SharedString::from(t!("settings.display.showAll")),
                    _ => SharedString::from(format!("< ${amount}")),
                }),
                selected,
                cx.listener(|this, index: &usize, _, cx| {
                    this.set(|s| s.hide_below_usd = LIMITS[*index], cx)
                }),
            );
            parts::picker_row(t!("settings.display.smallAssets"), tabs)
        };
        let covered = parts::switch_row(
            "cover-balances",
            t!("settings.display.cover"),
            settings.cover_balances,
            false,
            cx.listener(|this, on, _, cx| this.set(|s| s.cover_balances = *on, cx)),
        );
        let divider = |row| div().border_t_1().border_color(p.border).child(row);
        let mut group = parts::group(&self.app, cx)
            .child(source)
            .child(divider(symbol))
            .child(divider(change))
            .child(divider(colors))
            .child(divider(candles));
        if let Some(error) = &self.error {
            group = group
                .child(div().px_3().pb_2().child(parts::problem("display-problem", error.clone())));
        }
        let note = |label: &'static str| {
            div()
                .px_3()
                .pb(px(9.))
                .text_size(px(11.))
                .text_color(p.muted)
                .whitespace_normal()
                .child(label)
        };
        if settings.watch_scale.is_some() {
            group = group.child(note(t!("settings.display.wicksNote")));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .flex_shrink_0()
            .child(ribbon(self.sample.as_ref(), p))
            .child(group)
            .child(
                parts::group(&self.app, cx)
                    .child(currency)
                    .child(note(t!("settings.display.baseNote")))
                    .child(divider(small_assets))
                    .child(note(t!("settings.display.smallAssetsNote")))
                    .child(divider(covered))
                    .child(note(t!("settings.display.covered"))),
            )
    }
}

/// An enlargement of the text and the actual template paths delivered to
/// the system bar. It never creates a second market subscription.
fn ribbon(ticker: Option<&Ticker>, p: Palette) -> impl IntoElement + use<> {
    use crate::format::Direction;
    use gpui_kit::FontWeight;
    let price = ticker.filter(|t| !t.price.is_empty()).map(|t| t.price.clone());
    let strip = ticker.and_then(|t| t.wicks.clone());
    let split = if strip.is_some() { 0.62 } else { 0.55 };
    let candles = strip.map(|wicks| {
        let scale = if wicks.width() > 68. { 1.25 } else { 1.55 };
        let width = wicks.width() * scale;
        ui::optics::plate(move |g, _| {
            wicks.paint(|stroke| {
                let ink = match stroke.direction {
                    Direction::Up => p.up,
                    Direction::Down => p.down,
                    Direction::Flat => p.foreground,
                };
                g.fill(
                    stroke.x * scale,
                    stroke.y * scale,
                    stroke.w * scale,
                    stroke.h * scale,
                    ink.alpha(stroke.opacity),
                );
            });
        })
        .w(px(width))
        .h(px(bar::wicks::HEIGHT * scale))
        .flex_shrink_0()
    });
    let symbol = ticker.and_then(Ticker::symbol).map(str::to_owned);
    let glyph = ticker.map_or(Some(Glyph::Quote), Ticker::glyph);
    let change = ticker.and_then(|t| t.change.clone());
    let status = ticker.and_then(|t| t.indicator.note.clone());
    let two = ticker.is_some_and(|t| t.two_rows);
    let text = ui::tabular(
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .items_end()
            .text_size(px(if two { 15. } else { 17. }))
            .font_weight(FontWeight::MEDIUM)
            .children(price)
            .when(two, |b| {
                let (s, d) = change.unwrap_or_else(|| ("—".into(), Direction::Flat));
                b.child(
                    div()
                        .text_size(px(13.))
                        .text_color(match d {
                            Direction::Up => p.up,
                            Direction::Down => p.down,
                            Direction::Flat => p.muted,
                        })
                        .child(s),
                )
            }),
    );
    let sample = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(8.))
        .children(candles)
        .children(glyph.map(|g| {
            svg().size(px(22.)).flex_shrink_0().text_color(p.foreground).data(g.svg().as_bytes())
        }))
        .children(symbol.map(|s| {
            div()
                .min_w_0()
                .text_ellipsis()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(16.))
                .text_color(p.foreground)
                .font_weight(FontWeight::SEMIBOLD)
                .child(s)
        }))
        .when(ticker.is_some_and(|t| !t.price.is_empty()), |d| d.child(text));
    let band = ui::optics::plate(move |g, _| {
        let mid = g.h * 0.5;
        g.bloom((g.w * 0.21, mid), g.w * 0.29, p.glow.alpha(0.12));
        g.fill(g.w * split, 12., 0.9, g.h - 24., p.input);
        for i in 0..35 {
            let x = 12. + (g.w * split - 24.) * i as f32 / 34.;
            let h = if i % 5 == 0 { 4. } else { 1.4 };
            g.fill(x, 0., 0.8, h, p.faint);
            g.fill(x, g.h - h, 0.8, h, p.faint);
        }
    })
    .absolute()
    .inset_0();
    let title =
        if ticker.is_none() { t!("settings.display.none") } else { t!("settings.display.preview") };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .flex_shrink_0()
        .child(
            div()
                .relative()
                .h(px(70.))
                .flex()
                .items_center()
                .overflow_hidden()
                .rounded(px(10.))
                .border_1()
                .border_color(p.border)
                .bg(p.plot)
                .child(band)
                .child(
                    div()
                        .w(gpui_kit::relative(split))
                        .px(px(8.))
                        .flex()
                        .justify_center()
                        .overflow_hidden()
                        .child(sample),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(12.))
                        .flex()
                        .flex_col()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .gap(px(3.))
                        .child(div().text_color(p.glow).text_size(px(12.)).child(title))
                        .child(t!("settings.display.primary"))
                        .child(t!("settings.display.secondary")),
                ),
        )
        .children(status.map(|s| {
            div().px_2().text_color(p.amber).text_size(px(11.)).whitespace_normal().child(s)
        }))
}

/// The bar settings with reversed colors and a failed save.
#[cfg(feature = "test-support")]
pub fn samples(
    cx: &mut gpui_kit::HeadlessAppContext,
    app: &App,
    render: &dyn Fn(&mut gpui_kit::HeadlessAppContext, gpui_kit::AnyWindowHandle, &str),
) {
    use crate::i18n::Locale;

    let original = api::get_settings(app);
    let exchange = crate::market::ProviderId::Binance;
    let previous =
        app.shared().model().accounts.insert(exchange, crate::portfolio::Account::new(exchange));
    let (window, view) = super::samples::open(cx, app, 680., 480.);
    super::samples::navigate(cx, window, &view, super::Page::MenuBar);
    let section = cx.update(|cx| view.read(cx).display.clone());
    {
        let mut model = app.shared().model();
        model.settings.holdings_in_bar = true;
        model.settings.show_symbol = false;
        model.settings.show_change = true;
        model.settings.color_scheme = ColorScheme::RedUp;
    }
    app.notify(Topic::Settings);
    cx.run_until_parked();
    for (tag, locale) in [("en", Locale::En), ("zh-CN", Locale::ZhCn), ("ja", Locale::Ja)] {
        super::samples::locale(cx, app, locale);
        section.update(cx, |section, cx| {
            section.error = Some(t!("settings.display.currencyUnavailable").into());
            cx.notify();
        });
        super::samples::themes(
            cx,
            app,
            window,
            &format!("settings-menu-bar-problem-{tag}"),
            render,
        );
    }
    {
        let mut model = app.shared().model();
        model.settings = original;
        model.accounts.remove(&exchange);
        if let Some(account) = previous {
            model.accounts.insert(exchange, account);
        }
    }
    app.notify(Topic::Settings);
    super::samples::locale(cx, app, Locale::En);
    cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_selects_the_scheme_it_names() {
        assert_eq!(color_scheme(true), ColorScheme::RedUp);
        assert_eq!(color_scheme(false), ColorScheme::GreenUp);
    }
}
