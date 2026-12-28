//! What the menu bar or taskbar shows, and which colors prices use.

use super::parts;
use crate::{
    api,
    app::{App, Topic},
    currency::Currency,
    model::{ColorScheme, Settings},
    ui::{self, theme::Palette},
};
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Task, Window,
    component::{
        IndexPath,
        select::{Select, SelectEvent, SelectItem, SelectState},
    },
    div, px,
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
        label: format!("{} · {}", instrument.pair_label(), instrument.provider.name()).into(),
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
            ui::observe_in(&app, Topic::Portfolio, window, cx, Self::sync_source),
        ];
        Self {
            app,
            source,
            choices,
            error: None,
            _subscription: subscription,
            _observers: observers,
        }
    }

    fn sync_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (choices, selected) = bar_choices(&self.app);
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

        let divider = |row| div().border_t_1().border_color(p.border).child(row);
        let mut group = parts::group(&self.app, cx)
            .child(source)
            .child(divider(symbol))
            .child(divider(change))
            .child(divider(colors))
            .child(divider(currency));
        if let Some(error) = &self.error {
            group = group
                .child(div().px_3().pb_2().child(parts::problem("display-problem", error.clone())));
        }
        group
    }
}

/// The bar settings with reversed colors and a failed save.
#[cfg(all(target_os = "macos", feature = "test-support"))]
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
