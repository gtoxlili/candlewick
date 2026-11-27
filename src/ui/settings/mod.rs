//! The settings window.

mod about;
mod coingecko;
mod crypto;
mod display;
pub mod keys;
mod language;
mod longbridge;
pub mod parts;
#[cfg(all(target_os = "macos", feature = "test-support"))]
pub(crate) mod samples;
mod ths;

#[cfg(all(target_os = "macos", feature = "test-support"))]
pub use about::samples as settings_samples;
#[cfg(all(target_os = "macos", feature = "test-support"))]
pub use display::samples as display_samples;
#[cfg(all(target_os = "macos", feature = "test-support"))]
pub(crate) use longbridge::LongbridgeSection;
#[cfg(not(all(target_os = "macos", feature = "test-support")))]
use longbridge::LongbridgeSection;

use self::{
    about::GeneralPage, coingecko::CoinGeckoSection, crypto::ExchangeRow, display::DisplaySection,
    keys::ApiKeysSection, ths::ThsSection,
};
use crate::{app::App, ui::theme::Palette};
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
    div, px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    MenuBar,
    MarketData,
    Accounts,
}

impl Page {
    const ALL: [Self; 4] = [Self::General, Self::MenuBar, Self::MarketData, Self::Accounts];

    fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::MenuBar => "menu-bar",
            Self::MarketData => "market-data",
            Self::Accounts => "accounts",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::General => t!("settings.general.title"),
            Self::MenuBar => t!("settings.display.title"),
            Self::MarketData => t!("settings.crypto.page"),
            Self::Accounts => t!("settings.holdings.page"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::MenuBar => IconName::AppWindow,
            Self::MarketData => IconName::ChartLine,
            Self::Accounts => IconName::Wallet,
        }
    }
}

pub struct SettingsView {
    app: App,
    page: Page,
    navigation: [FocusHandle; Page::ALL.len()],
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
        Self {
            page: Page::General,
            navigation: Page::ALL.map(|_| cx.focus_handle()),
            general: cx.new(|cx| GeneralPage::new(app.clone(), window, cx)),
            display: cx.new(|cx| DisplaySection::new(app.clone(), window, cx)),
            exchange: cx.new(|cx| ExchangeRow::new(app.clone(), window, cx)),
            longbridge: cx.new(|cx| LongbridgeSection::new(app.clone(), window, cx)),
            ths: cx.new(|cx| ThsSection::new(app.clone(), window, cx)),
            coingecko: cx.new(|cx| CoinGeckoSection::new(app.clone(), window, cx)),
            keys: cx.new(|cx| ApiKeysSection::new(app.clone(), window, cx)),
            app,
            _observers: observers,
        }
    }

    pub(crate) fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.navigation[page as usize].focus(window, cx);
            cx.notify();
        }
    }

    #[cfg(all(target_os = "macos", feature = "test-support"))]
    pub(crate) fn keys(&self) -> Entity<ApiKeysSection> {
        self.keys.clone()
    }

    #[cfg(all(target_os = "macos", feature = "test-support"))]
    pub(crate) fn longbridge(&self) -> Entity<LongbridgeSection> {
        self.longbridge.clone()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let navigation = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(168.))
            .p_3()
            .gap_1()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.border)
            .children(Page::ALL.map(|page| {
                let selected = page == self.page;
                let mut button = Button::new(format!("settings-page-{}", page.id()))
                    .ghost()
                    .toggled(selected)
                    .track_focus(&self.navigation[page as usize])
                    .accessibility_label(page.title())
                    .h(px(34.))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(page.icon()).size(px(16.)).text_color(if selected {
                                p.glow
                            } else {
                                p.muted
                            }))
                            .child(page.title()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_page(page, window, cx);
                    }));
                if selected {
                    button = button.bg(p.glow.alpha(0.12)).font_semibold();
                }
                button
            }));
        let page = div()
            .id(format!("settings-scroll-{}", self.page.id()))
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .px_6()
            .pb_5()
            .flex()
            .flex_col()
            .gap_4();
        let page = match self.page {
            Page::General => page.child(self.general.clone()),
            Page::MenuBar => page.child(self.display.clone()),
            Page::MarketData => page
                .child(self.exchange.clone())
                .child(self.longbridge.clone())
                .child(self.ths.clone())
                .child(self.coingecko.clone()),
            Page::Accounts => page.child(self.keys.clone()),
        };

        super::frame(t!("window.settings").to_owned(), cx).child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .text_color(p.foreground)
                .border_t_1()
                .border_color(p.border)
                .child(navigation)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_shrink_0()
                                .px_6()
                                .pt_4()
                                .pb_3()
                                .text_lg()
                                .font_semibold()
                                .child(self.page.title()),
                        )
                        .child(page),
                ),
        )
    }
}
