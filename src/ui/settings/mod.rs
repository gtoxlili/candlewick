//! The settings window.

mod about;
mod coingecko;
mod crypto;
mod display;
mod guide;
pub mod keys;
mod language;
mod longbridge;
pub mod parts;
mod receipts;
#[cfg(feature = "test-support")]
pub(crate) mod samples;
mod seal;
mod ths;

#[cfg(feature = "test-support")]
pub use about::samples as settings_samples;
#[cfg(feature = "test-support")]
pub use display::samples as display_samples;
#[cfg(feature = "test-support")]
pub(crate) use longbridge::LongbridgeSection;
#[cfg(not(feature = "test-support"))]
use longbridge::LongbridgeSection;

use self::{
    about::GeneralPage, coingecko::CoinGeckoSection, crypto::ExchangeRow, display::DisplaySection,
    keys::ApiKeysSection, ths::ThsSection,
};
use crate::{
    app::App,
    ui::{self, optics, theme::Palette},
};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Task, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        Icon,
        button::{Button, ButtonVariants},
        scroll::ScrollableElement,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    MenuBar,
    MarketData,
    Accounts,
    Guide,
}

impl Page {
    const ALL: [Self; 5] =
        [Self::General, Self::MenuBar, Self::MarketData, Self::Accounts, Self::Guide];

    fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::MenuBar => "menu-bar",
            Self::MarketData => "market-data",
            Self::Accounts => "accounts",
            Self::Guide => "guide",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::General => t!("settings.general.title"),
            Self::MenuBar => t!("settings.display.title"),
            Self::MarketData => t!("settings.crypto.page"),
            Self::Accounts => t!("settings.holdings.page"),
            Self::Guide => t!("guide.title"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::MenuBar => IconName::AppWindow,
            Self::MarketData => IconName::ChartLine,
            Self::Accounts => IconName::Wallet,
            Self::Guide => IconName::Keyboard,
        }
    }
}

pub struct SettingsView {
    app: App,
    page: Page,
    navigation: [FocusHandle; Page::ALL.len()],
    seal: Entity<seal::Seal>,
    receipts: Option<Entity<receipts::Receipts>>,
    guide: guide::Guide,
    general: Entity<GeneralPage>,
    display: Entity<DisplaySection>,
    exchange: Entity<ExchangeRow>,
    longbridge: Entity<LongbridgeSection>,
    ths: Entity<ThsSection>,
    coingecko: Entity<CoinGeckoSection>,
    keys: Entity<ApiKeysSection>,
    _observers: Vec<Task<()>>,
}

impl SettingsView {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut observers = super::setup(&app, window, cx);
        observers
            .push(super::observe_title(&app, window, cx, |_, _| t!("window.settings").to_owned()));
        cx.observe_window_activation(window, |view, w, cx| {
            if view.page == Page::Guide && !w.is_window_active() {
                view.seal.update(cx, |s, cx| s.lift_key("", cx));
            }
        })
        .detach();
        Self {
            page: Page::General,
            seal: cx.new(|cx| seal::Seal::new(app.clone(), cx)),
            guide: Default::default(),
            receipts: None,
            navigation: Page::ALL.map(|_| cx.focus_handle()),
            general: cx.new(|cx| GeneralPage::new(app.clone(), window, cx)),
            display: cx.new(|cx| DisplaySection::new(app.clone(), window, cx)),
            exchange: cx.new(|cx| ExchangeRow::new(app.clone(), window, cx)),
            longbridge: cx.new(|cx| LongbridgeSection::new(app.clone(), window, cx)),
            ths: cx.new(|cx| ThsSection::new(app.clone(), cx)),
            coingecko: cx.new(|cx| CoinGeckoSection::new(app.clone(), window, cx)),
            keys: cx.new(|cx| ApiKeysSection::new(app.clone(), window, cx)),
            app,
            _observers: observers,
        }
    }

    pub(crate) fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.guide.query = None;
            self.display.update(cx, |s, cx| s.active(page == Page::MenuBar, window, cx));
            self.seal.update(cx, |s, cx| s.set(page, cx));
            self.receipts = match page {
                Page::MarketData => Some(receipts::Kind::Quotes),
                Page::Accounts if !crate::app::PREVIEW => Some(receipts::Kind::Accounts),
                _ => None,
            }
            .map(|kind| cx.new(|cx| receipts::Receipts::new(self.app.clone(), kind, cx)));
            self.navigation[page as usize].focus(window, cx);
            cx.notify();
        }
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn keys(&self) -> Entity<ApiKeysSection> {
        self.keys.clone()
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn longbridge(&self) -> Entity<LongbridgeSection> {
        self.longbridge.clone()
    }
}

impl Render for SettingsView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let h = f32::from(w.viewport_size().height);
        let header_height = if h < 520. { 48. } else { 62. };
        let compact = w.viewport_size().width < px(730.);
        let width = if compact { 165. } else { 185. };
        let rail = div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(width))
            .px(px(10.))
            .gap(px(4.))
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.border)
            .child(optics::ground(p, (0.48, 0.195)).absolute().inset_0())
            .child(
                div()
                    .mt(px(7.))
                    .h(px((h * 0.251).clamp(103., 179.)))
                    .flex_shrink_0()
                    .child(self.seal.clone()),
            )
            .child(
                div()
                    .text_size(px(15.))
                    .font_semibold()
                    .text_center()
                    .mb(px(14.))
                    .child(crate::app::NAME),
            )
            .children(Page::ALL.map(|page| {
                let selected = page == self.page;
                Button::new(format!("settings-page-{}", page.id()))
                    .ghost()
                    .toggled(selected)
                    .track_focus(&self.navigation[page as usize])
                    .accessibility_label(page.title())
                    .h(px(36.))
                    .when(selected, |b| b.bg(p.glow.alpha(0.112)).font_semibold())
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .gap(px(10.))
                            .items_center()
                            .text_size(px(13.))
                            .text_color(if selected { p.glow } else { p.foreground })
                            .child(Icon::new(page.icon()).size(px(15.)).text_color(if selected {
                                p.glow
                            } else {
                                p.muted
                            }))
                            .child(div().min_w_0().truncate().child(page.title()))
                            .child(div().flex_1())
                            .when(selected, |s| {
                                s.child(div().size(px(4.)).rounded_full().bg(p.glow))
                            }),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.show_page(page, w, cx)))
            }))
            .child(div().flex_1())
            .child(ui::tabular(
                div()
                    .my_3()
                    .text_size(px(11.))
                    .text_center()
                    .text_color(p.faint)
                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
            ));
        let inset = if compact { 18. } else { 25. };
        let content = div()
            .id(if self.page == Page::Guide {
                self.guide.scroll_id()
            } else {
                format!("settings-scroll-{}", self.page.id())
            })
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .px(px(inset))
            .pb_5()
            .flex()
            .flex_col()
            .gap(px(15.))
            .children(self.receipts.clone());
        let content = match self.page {
            Page::General => content.child(self.general.clone()),
            Page::MenuBar => content.child(self.display.clone()),
            Page::MarketData => content.child(self.exchange.clone()).when_else(
                crate::app::PREVIEW,
                |s| s.child(parts::preview(&self.app, cx)),
                |s| {
                    s.child(self.longbridge.clone())
                        .child(self.ths.clone())
                        .child(self.coingecko.clone())
                },
            ),
            Page::Accounts => {
                let app = self.app.clone();
                content
                    .when_else(
                        crate::app::PREVIEW,
                        |s| s.child(parts::preview(&self.app, cx)),
                        |s| s.child(self.keys.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.))
                                    .text_color(p.muted)
                                    .whitespace_normal()
                                    .child(t!("settings.manualEntry")),
                            )
                            .child(
                                Button::new("settings-portfolio")
                                    .ghost()
                                    .label(t!("settings.openPortfolio"))
                                    .text_color(p.glow)
                                    .on_click(move |_, _, _| {
                                        let _ = crate::window::show(
                                            &app,
                                            crate::window::Route::Portfolio,
                                        );
                                    }),
                            ),
                    )
            }
            Page::Guide => content.child(self.guide.render(p, header_height, w, cx)),
        };
        let index = self.page as usize;
        let guide = self.page == Page::Guide;
        let header = div()
            .flex()
            .items_center()
            .gap(px(15.))
            .flex_shrink_0()
            .px(px(inset))
            .h(px(header_height))
            .child(div().text_size(px(19.)).font_semibold().child(self.page.title()))
            .child(
                optics::plate(move |g, _| {
                    let y = g.h * 0.5;
                    g.fill(0., y, g.w, 0.7, optics::gradient(90., p.input, p.border));
                    for i in 0..5 {
                        let x = g.w - 3. - (4 - i) as f32 * 8.;
                        let active = i == index;
                        let h = if active { 9. } else { 4. };
                        g.fill(x, y - h * 0.5, 1.2, h, if active { p.brass } else { p.faint });
                    }
                })
                .flex_1()
                .h(px(22.)),
            )
            .when(guide, |s| s.child(self.guide.hint(p, cx)));
        super::frame(t!("window.settings").to_owned(), cx)
            .when(guide, |s| {
                s.capture_key_down(cx.listener(guide::Guide::key))
                    .capture_key_up(cx.listener(guide::Guide::up))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .text_color(p.foreground)
                    .border_t_1()
                    .border_color(p.border)
                    .child(rail)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(header)
                            .when(guide, |s| s.child(self.guide.tabs(p, inset, cx)))
                            .child(content),
                    ),
            )
    }
}
