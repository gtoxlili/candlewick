//! General preferences and update status.

use super::{language::LanguageRow, parts};
use crate::{
    agent::AgentStatus,
    api,
    app::{App, Topic},
    i18n::{self, Locale},
    model::{Appearance, Settings},
    ui::{self, theme::Palette},
    update::{UpdateState, UpdateView},
};
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Task, Window,
    component::{
        Sizable as _, button::Button, button::ButtonVariants as _, spinner::Spinner, switch::Switch,
    },
    div, px,
};

pub struct GeneralPage {
    app: App,
    language: Entity<LanguageRow>,
    update: Entity<UpdateRow>,
    /// The login item as the system reports it, or as just asked for while
    /// the call that changes it runs.
    login_item: bool,
    /// A login item call is in flight; the switch waits for it.
    login_busy: bool,
    login_task: Option<Task<()>>,
    /// What a save or the login item call said, as the group shows it.
    error: Option<String>,
    /// The status the offscreen renderer shows instead of the app's.
    #[cfg(feature = "test-support")]
    status: Option<AgentStatus>,
    _observers: Vec<Task<()>>,
}

impl GeneralPage {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let login_item = api::get_login_item();
        let observers = vec![
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
            // Applying agent access ends with this notification.
            ui::observe(&app, Topic::Settings, cx, |_, _| {}),
        ];
        Self {
            language: cx.new(|cx| LanguageRow::new(app.clone(), window, cx)),
            update: cx.new(|cx| UpdateRow::new(app.clone(), window, cx)),
            app,
            login_item,
            login_busy: false,
            login_task: None,
            error: None,
            #[cfg(feature = "test-support")]
            status: None,
            _observers: observers,
        }
    }

    /// Registers or removes the login item off the UI thread, then adopts
    /// the state the system reports back.
    fn toggle_login_item(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.login_item = enabled;
        self.login_busy = true;
        self.error = None;
        let app = self.app.clone();
        let job = ui::run(&app, async move { api::set_login_item(enabled) });
        self.login_task = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |this, cx| {
                this.login_busy = false;
                match result {
                    Ok(Ok(enabled)) => this.login_item = enabled,
                    Ok(Err(error)) => {
                        this.login_item = api::get_login_item();
                        this.error = Some(error.to_string());
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn set(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        self.error = parts::update_settings(&self.app, change).err();
        cx.notify();
    }

    /// Whether agents have the skill, and who has it.
    fn status(&self) -> AgentStatus {
        #[cfg(feature = "test-support")]
        if let Some(status) = &self.status {
            return status.clone();
        }
        api::get_agent(&self.app)
    }
}

impl Render for GeneralPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = api::get_settings(&self.app);
        let p = Palette::current(&self.app, cx);
        let this = cx.entity().downgrade();

        let appearance = {
            let owner = this.clone();
            parts::picker_row(
                t!("settings.general.appearance"),
                ui::widgets::pill_tabs(
                    "app-appearance",
                    [
                        t!("settings.general.inherit"),
                        t!("settings.general.light"),
                        t!("settings.general.dark"),
                    ]
                    .map(SharedString::from),
                    settings.appearance as usize,
                    move |i, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.set(
                                |s| {
                                    s.appearance =
                                        [Appearance::System, Appearance::Light, Appearance::Dark]
                                            [*i]
                                },
                                cx,
                            )
                        });
                    },
                ),
            )
        };
        if crate::app::PREVIEW {
            return div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    parts::group(&self.app, cx).child(appearance).child(
                        div().border_t_1().border_color(p.border).child(self.language.clone()),
                    ),
                )
                .child(parts::preview(&self.app, cx))
                .children(
                    self.error.as_ref().map(|e| parts::problem("general-problem", e.clone())),
                );
        }
        let login = {
            let this = this.clone();
            parts::switch_row(
                "general-login-item",
                t!("settings.general.loginItem"),
                self.login_item,
                self.login_busy,
                move |enabled, _, cx| {
                    let _ = this.update(cx, |this, cx| this.toggle_login_item(*enabled, cx));
                },
            )
        };
        let auto_update = {
            let this = this.clone();
            let available = !matches!(self.update.read(cx).view().state, UpdateState::Disabled);
            parts::switch_row(
                "general-auto-update",
                t!("settings.general.autoUpdate"),
                available && settings.auto_update,
                !available,
                move |enabled, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.set(|settings| settings.auto_update = *enabled, cx);
                    });
                },
            )
        };
        // The line under the switch spans the row, where the longest
        // translation still fits.
        let status = self.status();
        let agents = if settings.agent_access && status.on {
            agent_note(&status, &p)
        } else {
            div()
                .text_size(px(11.))
                .text_color(p.muted)
                .whitespace_normal()
                .child(if settings.agent_access {
                    t!("settings.general.sync")
                } else {
                    t!("settings.general.accessScope")
                })
                .into_any_element()
        };
        let access_label: SharedString = t!("settings.general.agentAccess").into();
        let access = {
            let this = this.clone();
            let label = access_label.clone();
            let switch = Switch::new("general-agent-access")
                .accessibility_label(label.clone())
                .checked(settings.agent_access)
                .on_change(move |enabled, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.set(|settings| settings.agent_access = *enabled, cx);
                    });
                });
            div()
                .flex()
                .flex_col()
                .gap_1()
                .px_3()
                .py_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .min_h(px(24.))
                        .child(label)
                        .child(switch),
                )
                .child(agents)
        };

        let divider = |row: AnyElement| div().border_t_1().border_color(p.border).child(row);
        let mut rows = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                parts::group(&self.app, cx)
                    .child(appearance)
                    .child(divider(self.language.clone().into_any_element()))
                    .child(divider(login.into_any_element())),
            )
            .child(
                parts::group(&self.app, cx)
                    .child(auto_update)
                    .child(divider(self.update.clone().into_any_element())),
            )
            .child(parts::group(&self.app, cx).child(access));
        if let Some(error) = &self.error {
            rows = rows
                .child(div().px_3().pb_2().child(parts::problem("general-problem", error.clone())));
        }
        rows
    }
}

/// Who can read the app's data now, as a line under the agent access switch.
fn agent_note(status: &AgentStatus, p: &Palette) -> AnyElement {
    let (text, color) = match &status.error {
        Some(error) => (error.clone(), p.red),
        None if status.agents.is_empty() => (t!("settings.general.noAgents").to_owned(), p.muted),
        None => (
            t!(
                "settings.general.agentsCanRead",
                agents = agent_list(&status.agents, i18n::current())
            ),
            p.muted,
        ),
    };
    div().text_xs().text_color(color).child(text).into_any_element()
}

/// The agents with the skill as one phrase: "Claude Code, Codex, and
/// OpenCode".
fn agent_list(agents: &[&'static str], locale: Locale) -> String {
    let Some((last, rest)) = agents.split_last() else {
        return String::new();
    };
    if rest.is_empty() {
        return (*last).to_owned();
    }
    match locale {
        // "A and B", "A, B, and C".
        Locale::En if rest.len() == 1 => format!("{} and {last}", rest[0]),
        Locale::En => format!("{}, and {last}", rest.join(", ")),
        Locale::ZhCn => format!("{}和{last}", rest.join("、")),
        Locale::Ja => format!("{}、{last}", rest.join("、")),
    }
}

/// Running version, update status and its available action.
struct UpdateRow {
    app: App,
    /// The update view the offscreen renderer shows instead of the app's.
    #[cfg(feature = "test-support")]
    preview: Option<UpdateView>,
    _observers: Vec<Task<()>>,
}

impl UpdateRow {
    pub fn new(app: App, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let observers = vec![
            ui::observe(&app, Topic::Update, cx, |_, _| {}),
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
        ];
        Self {
            app,
            #[cfg(feature = "test-support")]
            preview: None,
            _observers: observers,
        }
    }

    fn view(&self) -> UpdateView {
        #[cfg(feature = "test-support")]
        if let Some(preview) = &self.preview {
            return preview.clone();
        }
        api::get_update(&self.app)
    }
}

impl Render for UpdateRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let view = self.view();
        let state = &view.state;
        let label = update_label(state);
        let note = update_note(state);
        let busy = matches!(
            state,
            UpdateState::Checking
                | UpdateState::Downloading { .. }
                | UpdateState::Restarting { .. }
        );
        let action: AnyElement = if matches!(state, UpdateState::Disabled) {
            div().text_color(p.muted).whitespace_nowrap().child(label).into_any_element()
        } else {
            let hint: Option<SharedString> = match state {
                UpdateState::Idle { checked: true } => {
                    Some(t!("settings.update.checkAgain").into())
                }
                UpdateState::Idle { .. }
                | UpdateState::Unreachable
                | UpdateState::Failed { .. } => Some(t!("settings.update.checkForNew").into()),
                _ => None,
            };
            let mut button =
                Button::new("update-action").small().ghost().label(label).loading(busy);
            if busy {
                button = button.icon(Spinner::new());
            }
            if matches!(state, UpdateState::Ready { .. }) {
                button = button.text_color(p.glow);
            }
            if let Some(hint) = hint {
                button = button.tooltip(hint);
            }
            let app = self.app.clone();
            let state = state.clone();
            button.on_click(move |_, _, _| act(&app, &state)).into_any_element()
        };
        let version = ui::tabular(div()).text_color(p.muted).child(format!("v{}", view.current));
        div()
            .flex()
            .flex_col()
            .px_3()
            .py_2()
            .gap_1()
            .child(
                div()
                    .min_h(px(24.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(t!("settings.update.version"))
                            .child(version),
                    )
                    .child(div().flex_shrink_0().child(action)),
            )
            .children(note.map(|note| ui::tabular(div()).text_xs().text_color(p.muted).child(note)))
    }
}

/// The update action: a ready update restarts into it, anything else
/// checks. The outcome arrives as `Topic::Update`.
fn act(app: &App, state: &UpdateState) {
    if matches!(state, UpdateState::Ready { .. }) {
        api::restart_to_update(app);
    } else {
        api::check_update(app);
    }
}

/// What the update button says for each update state.
fn update_label(state: &UpdateState) -> SharedString {
    match state {
        UpdateState::Disabled => t!("settings.update.unavailable").into(),
        UpdateState::Idle { checked } if *checked => t!("settings.update.upToDate").into(),
        UpdateState::Idle { .. } => t!("settings.update.check").into(),
        UpdateState::Checking => t!("settings.update.checking").into(),
        UpdateState::Downloading { .. } => t!("settings.update.downloading").into(),
        UpdateState::Ready { .. } => t!("settings.update.restartToUpdate").into(),
        UpdateState::Restarting { .. } => t!("settings.update.restarting").into(),
        UpdateState::Unreachable => t!("settings.update.checkFailed").into(),
        UpdateState::Failed { .. } => t!("settings.update.updateFailed").into(),
    }
}

/// What the row says about the update state, under the version line, for
/// the states whose button cannot say it all: which release is on its way,
/// why a check failed, or that this copy never updates itself. Up to date,
/// checking and restarting are their button's own words, and say nothing
/// twice.
fn update_note(state: &UpdateState) -> Option<String> {
    match state {
        UpdateState::Disabled => Some(t!("settings.update.noteDisabled").to_owned()),
        UpdateState::Idle { .. } | UpdateState::Checking | UpdateState::Restarting { .. } => None,
        UpdateState::Unreachable => Some(t!("settings.update.noteUnreachable").to_owned()),
        UpdateState::Downloading { version } => {
            Some(t!("settings.update.noteDownloading", version = version))
        }
        UpdateState::Ready { version } => Some(t!("settings.update.noteReady", version = version)),
        UpdateState::Failed { version } => {
            Some(t!("settings.update.noteFailed", version = version))
        }
    }
}

/// Every state the row draws, with the name its sample images use.
#[cfg(any(test, feature = "test-support"))]
fn update_states() -> Vec<(&'static str, UpdateState)> {
    use UpdateState::*;
    vec![
        ("idle", Idle { checked: false }),
        ("up-to-date", Idle { checked: true }),
        ("checking", Checking),
        ("unreachable", Unreachable),
        ("downloading", Downloading { version: "1.2.0".into() }),
        ("ready", Ready { version: "1.2.0".into() }),
        ("restarting", Restarting { version: "1.2.0".into() }),
        ("failed", Failed { version: "1.2.0".into() }),
        ("disabled", Disabled),
    ]
}

/// Update states and the longest assistant status in the real General page.
#[cfg(feature = "test-support")]
pub fn samples(
    cx: &mut gpui_kit::HeadlessAppContext,
    app: &App,
    render: &dyn Fn(&mut gpui_kit::HeadlessAppContext, gpui_kit::AnyWindowHandle, &str),
) {
    let original = app.shared().model().settings.agent_access;
    app.shared().model().settings.agent_access = true;
    let (window, view) = super::samples::open(cx, app, 680., 480.);
    let (general, update) = cx.update(|cx| {
        let general = view.read(cx).general.clone();
        (general.clone(), general.read(cx).update.clone())
    });
    cx.update(|cx| {
        general.update(cx, |general, cx| {
            general.status = Some(AgentStatus {
                on: true,
                agents: vec!["Claude Code", "Codex", "OpenCode"],
                error: None,
            });
            cx.notify();
        });
    });
    for (tag, locale) in [("en", Locale::En), ("zh-CN", Locale::ZhCn), ("ja", Locale::Ja)] {
        super::samples::locale(cx, app, locale);
        for (name, state) in update_states() {
            update.update(cx, |update, cx| {
                update.preview =
                    Some(UpdateView { current: env!("CARGO_PKG_VERSION").into(), state });
                cx.notify();
            });
            super::samples::themes(
                cx,
                app,
                window,
                &format!("settings-update-{name}-{tag}"),
                render,
            );
        }
    }
    app.shared().model().settings.agent_access = original;
    super::samples::locale(cx, app, Locale::En);
    cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_a_label() {
        for (name, state) in update_states() {
            assert!(!update_label(&state).is_empty(), "{name}");
        }
    }

    // Each state names itself, so a mistaken arm shows up here.
    #[test]
    fn every_state_has_its_own_label() {
        let labels: Vec<_> =
            update_states().into_iter().map(|(name, state)| (name, update_label(&state))).collect();
        for (index, (name, label)) in labels.iter().enumerate() {
            for (other, other_label) in &labels[index + 1..] {
                assert_ne!(label, other_label, "{name} and {other} read the same");
            }
        }
    }

    // Only a copy that never checked has nothing to add under the version.
    #[test]
    fn every_other_state_has_a_note() {
        for (name, state) in update_states() {
            let quiet = matches!(
                state,
                UpdateState::Idle { .. } | UpdateState::Checking | UpdateState::Restarting { .. }
            );
            assert_eq!(update_note(&state).is_none(), quiet, "{name}");
        }
    }

    // Every state that names a release carries the version into its line.
    #[test]
    fn notes_about_a_release_name_it() {
        for (name, state) in update_states() {
            let Some(note) = update_note(&state) else {
                continue;
            };
            match &state {
                UpdateState::Downloading { .. }
                | UpdateState::Ready { .. }
                | UpdateState::Failed { .. } => {
                    assert!(note.contains("1.2.0"), "{name}: {note}");
                }
                _ => {}
            }
        }
    }

    #[test]
    fn agent_names_read_as_a_list_in_each_language() {
        let three = ["Claude Code", "Codex", "OpenCode"];
        assert_eq!(agent_list(&three, Locale::En), "Claude Code, Codex, and OpenCode");
        assert_eq!(agent_list(&three[..2], Locale::En), "Claude Code and Codex");
        assert_eq!(agent_list(&three[..1], Locale::En), "Claude Code");
        assert_eq!(agent_list(&three, Locale::ZhCn), "Claude Code、Codex和OpenCode");
        assert_eq!(agent_list(&three[..2], Locale::ZhCn), "Claude Code和Codex");
        assert_eq!(agent_list(&three, Locale::Ja), "Claude Code、Codex、OpenCode");
        assert_eq!(agent_list(&[], Locale::En), "");
    }
}
