//! Offscreen samples of the real settings pages.

use super::{Page, SettingsView};
use crate::{
    app::{App, Topic},
    i18n::{self, Locale},
    ui,
};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, HeadlessAppContext, WindowBounds, px, size,
    test::TestWindowExt as _,
};

pub(crate) fn open(
    cx: &mut HeadlessAppContext,
    app: &App,
    width: f32,
    height: f32,
) -> (AnyWindowHandle, Entity<SettingsView>) {
    cx.update(|cx| {
        let mut options = crate::window::window_options(
            cx,
            crate::window::Kind::Settings,
            t!("window.settings").into(),
        );
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::new(
            Default::default(),
            size(px(width), px(height)),
        )));
        options.focus = false;
        options.show = false;
        let mut created = None;
        let (window, _) = gpui_kit::open_window(options, cx, |window, cx| {
            assert_eq!(window.viewport_size(), size(px(width), px(height)));
            let view = cx.new(|cx| SettingsView::new(app.clone(), window, cx));
            created = Some(view.clone());
            ui::testing::backdrop(view, app, cx)
        })
        .unwrap();
        (window, created.unwrap())
    })
}

pub(crate) fn navigate(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    view: &Entity<SettingsView>,
    page: Page,
) {
    cx.update_window(window, |_, window, cx| {
        view.update(cx, |view, cx| view.show_page(page, window, cx));
    })
    .unwrap();
}

pub(crate) fn locale(cx: &mut HeadlessAppContext, app: &App, locale: Locale) {
    i18n::set(locale);
    app.notify(Topic::Locale);
    cx.run_until_parked();
}

pub(crate) fn themes(
    cx: &mut HeadlessAppContext,
    app: &App,
    window: AnyWindowHandle,
    sample: &str,
    render: &dyn Fn(&mut HeadlessAppContext, AnyWindowHandle, &str),
) {
    for (theme, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render(cx, window, &format!("{sample}-{theme}"));
    }
}

fn check_navigation(cx: &mut HeadlessAppContext, window: AnyWindowHandle) {
    cx.update_window(window, |_, window, cx| {
        let menu_bar = "settings-page-menu-bar";
        let market_data = "settings-page-market-data";
        window.render_frame(cx);
        window.click(menu_bar, cx);
        assert!(window.try_find("bar-source").is_some());

        window.press("tab", cx);
        assert_eq!(window.find(market_data).focused(), Some(true));
        window.press("enter", cx);
        assert!(window.try_find("bar-source").is_none());
        assert!(window.try_find("exchange-select").is_some());
    })
    .unwrap();
}

pub(crate) fn pages(
    cx: &mut HeadlessAppContext,
    app: &App,
    render: &dyn Fn(&mut HeadlessAppContext, AnyWindowHandle, &str),
) {
    let original = i18n::current();
    for (width, height) in [(760., 600.), (680., 480.)] {
        let (window, view) = open(cx, app, width, height);
        check_navigation(cx, window);
        for (tag, language) in [("en", Locale::En), ("zh-CN", Locale::ZhCn), ("ja", Locale::Ja)] {
            locale(cx, app, language);
            for page in Page::ALL {
                navigate(cx, window, &view, page);
                let name = format!("settings-{}-{width}x{height}-{tag}", page.id());
                themes(cx, app, window, &name, render);
                if page == Page::MarketData && width == 680. {
                    app.shared().model().settings.ths_enabled = true;
                    app.notify(Topic::Settings);
                    cx.run_until_parked();
                    themes(cx, app, window, &format!("settings-ths-{tag}"), render);
                    app.shared().model().settings.ths_enabled = false;
                    app.notify(Topic::Settings);
                    cx.run_until_parked();
                }
            }
        }
        cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
    }
    locale(cx, app, original);
}
