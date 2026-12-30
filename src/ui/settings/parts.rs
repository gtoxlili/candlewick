//! Shared settings layout and controls.

use crate::{api, app::App, model::Settings, ui::theme::Palette};
use gpui_kit::{Div, IntoElement, ParentElement, SharedString, Styled, base::StyledExt, div, px};

/// A labeled settings section.
pub fn section(title: impl Into<SharedString>, app: &App, cx: &gpui_kit::App) -> Div {
    let p = Palette::current(app, cx);
    div().flex().flex_col().gap_2().child(
        div()
            .px_1()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().rounded_full().size(px(5.)).bg(p.glow))
            .child(
                div()
                    .text_size(px(13.))
                    .font_semibold()
                    .text_color(p.foreground)
                    .child(title.into()),
            ),
    )
}

/// A bordered group of settings rows.
pub fn group(app: &App, cx: &gpui_kit::App) -> Div {
    let p = Palette::current(app, cx);
    div().flex().flex_col().flex_shrink_0().rounded(px(9.)).bg(crate::ui::optics::gradient(
        104.,
        p.fill,
        p.panel.opacity(0.54),
    ))
}

/// Apply a settings change and return the saved settings or its displayable error.
pub fn update_settings(app: &App, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let mut settings = api::get_settings(app);
    change(&mut settings);
    api::save_settings(app, settings).map_err(|error| error.to_string())
}

/// An error message in a Kit alert.
pub fn problem(
    id: impl Into<gpui_kit::ElementId>,
    message: impl Into<SharedString>,
) -> impl IntoElement {
    use gpui_kit::component::{Sizable, alert::Alert};
    Alert::error(id, message.into()).small()
}

/// A row containing a label and a switch.
pub fn switch_row(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(&bool, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> Div {
    use gpui_kit::component::{Disableable, switch::Switch};
    let label = label.into();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_3()
        .py_2()
        .min_h(px(40.))
        .child(div().min_w_0().whitespace_normal().child(label.clone()))
        .child(
            Switch::new(id)
                .accessibility_label(label)
                .checked(checked)
                .disabled(disabled)
                .on_change(on_change),
        )
}

/// A row containing a label and a picker.
pub fn picker_row(label: impl Into<SharedString>, picker: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_3()
        .py_2()
        .min_h(px(40.))
        .child(div().flex_1().min_w_0().whitespace_normal().child(label.into()))
        .child(div().flex_shrink_0().child(picker))
}

/// One labeled credential input, with its masking configured by the owner.
pub struct CredentialInput {
    pub label: SharedString,
    pub state: gpui_kit::Entity<gpui_kit::component::input::InputState>,
}

/// A link to an outside page, offered beside the editor's actions.
pub struct CredentialLink {
    pub label: SharedString,
    pub url: String,
}

/// A credential action called on the UI thread.
pub type CredentialAction = Box<dyn Fn(&mut gpui_kit::Window, &mut gpui_kit::App)>;
/// A credential save action receiving values in field order.
pub type CredentialSave = Box<dyn Fn(Vec<String>, &mut gpui_kit::Window, &mut gpui_kit::App)>;

/// A controlled credential editor; the owner supplies inputs and save/remove actions.
pub struct CredentialField {
    pub id: &'static str,
    pub service: SharedString,
    pub label: SharedString,
    pub saved: Option<SharedString>,
    pub editing: bool,
    pub busy: bool,
    pub inputs: Vec<CredentialInput>,
    pub error: Option<SharedString>,
    /// A link shown at the left of the editing actions, if any.
    pub link: Option<CredentialLink>,
    pub on_edit: CredentialAction,
    pub on_cancel: CredentialAction,
    pub on_save: CredentialSave,
    pub on_remove: CredentialAction,
}

impl CredentialField {
    /// Render the saved credential or its edit form.
    pub fn render(self, app: &App, cx: &gpui_kit::App) -> Div {
        use gpui_kit::component::{
            Disableable, WindowExt as _,
            button::{Button, ButtonVariant, ButtonVariants as _},
            input::Input,
            spinner::Spinner,
        };
        let p = Palette::current(app, cx);
        let mut result = div().flex().flex_col().gap_2().px_3().py_2();
        if self.editing {
            let mut complete = true;
            for input in &self.inputs {
                if input.state.read(cx).value().trim().is_empty() {
                    complete = false;
                }
            }
            let states: Vec<_> = self.inputs.iter().map(|input| input.state.clone()).collect();
            // The same row as when closed, so the name stays in sight while
            // the form is open: several credentials share one form.
            let mut header = div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().whitespace_nowrap().child(self.label));
            if let Some(saved) = self.saved {
                header = header.child(
                    crate::ui::tabular(div())
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(p.muted)
                        .text_xs()
                        .child(saved),
                );
            }
            result = result.child(header);
            for input in self.inputs {
                let label = input.label;
                result = result.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.muted)
                                .whitespace_nowrap()
                                .child(label.clone()),
                        )
                        .child(Input::new(&input.state).aria_label(label).disabled(self.busy)),
                );
            }
            let cancel = self.on_cancel;
            let save = self.on_save;
            let link = self.link.map(|link| {
                let url = link.url;
                Button::new((self.id, 5usize))
                    .label(link.label)
                    .link()
                    .compact()
                    .on_click(move |_, _, _| crate::platform::open_url(&url))
            });
            let mut save_button =
                Button::new((self.id, 1usize)).primary().label(t!("settings.save"));
            if self.busy {
                save_button = save_button.icon(Spinner::new()).loading(true);
            }
            let incomplete = !complete;
            let mut actions = div().flex().items_center().gap_2();
            if let Some(link) = link {
                actions = actions.child(link).child(div().flex_1());
            } else {
                actions = actions.justify_end();
            }
            result = result.child(
                actions
                    .child(
                        Button::new((self.id, 0usize))
                            .label(t!("settings.cancel"))
                            .disabled(self.busy)
                            .on_click(move |_, window, cx| cancel(window, cx)),
                    )
                    .child(save_button.disabled(self.busy || incomplete).on_click(
                        move |_, window, cx| {
                            let values = states
                                .iter()
                                .map(|state| state.read(cx).value().to_string())
                                .collect();
                            save(values, window, cx);
                        },
                    )),
            );
        } else {
            let edit = self.on_edit;
            let remove = std::rc::Rc::new(self.on_remove);
            let service = self.service;
            let configured = self.saved.is_some();
            let saved = self.saved.unwrap_or_else(|| t!("settings.holdings.notSet").into());
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().whitespace_nowrap().child(self.label))
                .child(
                    crate::ui::tabular(div())
                        .flex_1()
                        .min_w_0()
                        .text_color(p.muted)
                        .text_xs()
                        .child(saved),
                )
                .child(
                    Button::new((self.id, 2usize))
                        .label(if configured { t!("settings.replace") } else { t!("settings.add") })
                        .disabled(self.busy)
                        .on_click(move |_, window, cx| edit(window, cx)),
                );
            if configured {
                row = row.child(
                    Button::new((self.id, 3usize))
                        .label(t!("settings.remove"))
                        .disabled(self.busy)
                        .on_click(move |_, w, cx| {
                            let action = remove.clone();
                            let title = t!("settings.removeKey", source = service.clone());
                            w.open_alert_dialog(cx, move |dialog, _, _| {
                                let action = action.clone();
                                dialog
                                    .confirm()
                                    .title(title.clone())
                                    .description(t!("settings.removalNote"))
                                    .ok_text(t!("settings.remove"))
                                    .ok_variant(ButtonVariant::Danger)
                                    .cancel_text(t!("settings.cancel"))
                                    .on_ok(move |_, w, cx| {
                                        action(w, cx);
                                        true
                                    })
                            });
                        }),
                );
            }
            result = result.child(row);
        }
        if let Some(error) = self.error {
            result = result.child(problem((self.id, 4usize), error));
        }
        result
    }
}

/// Visible where native integrations would otherwise be offered.
pub fn preview(app: &App, cx: &gpui_kit::App) -> Div {
    let p = Palette::current(app, cx);
    group(app, cx)
        .p_3()
        .gap_2()
        .child(
            div()
                .text_size(px(13.))
                .font_semibold()
                .text_color(p.glow)
                .child(t!("settings.preview.title")),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(p.muted)
                .whitespace_normal()
                .child(t!("settings.preview.note")),
        )
}
