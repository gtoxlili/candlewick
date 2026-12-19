//! Opt in to the official CLI session. Disconnect only this app.

use gpui_kit::{
    Context, IntoElement, ParentElement, Render, Styled, Task, Window,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
};

use super::parts;
use crate::{
    api,
    app::{App, Topic},
    platform,
    ui::{self, theme::Palette, widgets},
};

pub struct ThsSection {
    app: App,
    connecting: Option<Task<()>>,
    error: Option<String>,
    _observers: Vec<Task<()>>,
}

impl ThsSection {
    pub fn new(app: App, cx: &mut Context<Self>) -> Self {
        let observers = [Topic::Settings, Topic::Locale]
            .into_iter()
            .map(|topic| ui::observe(&app, topic, cx, |_, _| {}))
            .collect();
        Self { app, connecting: None, error: None, _observers: observers }
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        let task = ui::run(&self.app, api::connect_ths());
        self.connecting = Some(cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.connecting = None;
                this.error = match result {
                    Ok(Ok(())) => parts::update_settings(&this.app, |s| s.ths_enabled = true).err(),
                    Ok(Err(error)) => Some(error.to_string()),
                    Err(error) => Some(error.to_string()),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for ThsSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = api::get_settings(&self.app).ths_enabled;
        let problem = if enabled { api::ths_problem() } else { None };
        let busy = self.connecting.is_some();
        let p = Palette::current(&self.app, cx);
        let (status, label, note) = if busy {
            (widgets::Status::Busy, t!("settings.cancel"), t!("settings.ths.authorizing"))
        } else if let Some(problem) = problem {
            (widgets::Status::Error, t!("settings.ths.disconnect"), problem)
        } else if enabled {
            (widgets::Status::Live, t!("settings.ths.disconnect"), t!("settings.ths.enabled"))
        } else {
            (widgets::Status::Stale, t!("settings.ths.connect"), t!("settings.ths.footnote"))
        };
        let button = Button::new("ths-connect").compact().label(label).on_click(cx.listener(
            move |this, _, _, cx| {
                if busy {
                    this.connecting = None;
                } else if enabled {
                    this.error = parts::update_settings(&this.app, |s| s.ths_enabled = false).err();
                } else {
                    this.connect(cx);
                }
                cx.notify();
            },
        ));
        let row = div()
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .gap_2()
            .child(widgets::status_dot(status, p))
            .child(div().flex_1().child(t!("settings.ths.markets")))
            .child(button);
        let mut section = parts::section(t!("common.provider.ths"), &self.app, cx)
            .child(parts::group(&self.app, cx).child(row));
        if let Some(error) = &self.error {
            section = section.child(parts::problem("ths-error", error.clone()));
        }
        let mut detail = div()
            .px_1()
            .flex()
            .items_center()
            .gap_3()
            .text_xs()
            .text_color(p.muted)
            .child(div().flex_1().child(note));
        if !busy && (!enabled || problem.is_some()) {
            detail = detail.child(
                Button::new("ths-guide")
                    .link()
                    .xsmall()
                    .label(t!("settings.ths.install"))
                    .on_click(|_, _, _| {
                        platform::open_url("https://fuyao.aicubes.cn/docs/developer-tools/cli/")
                    }),
            );
        }
        section.child(detail)
    }
}
