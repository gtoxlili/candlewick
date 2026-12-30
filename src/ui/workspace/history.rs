//! Remember how a person reached a chart. Never keep a detached view (and
//! therefore its stream, textures or observers) on a navigation stack.
use super::*;
use std::collections::VecDeque;

struct Visit {
    route: Route,
    moment: Option<Moment>,
}

enum Moment {
    Market(ui::breadth::Position),
    Changes(ui::changes::Position),
    Holdings(ui::holdings::Position),
}

#[derive(Default)]
pub(super) struct History(VecDeque<Visit>);
impl History {
    pub(super) fn last(&self) -> Option<&Route> {
        self.0.back().map(|v| &v.route)
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn push(&mut self, entry: Visit) {
        if self.0.len() == 128 {
            self.0.pop_front();
        }
        self.0.push_back(entry);
    }
}

impl Workspace {
    fn visit(&self, cx: &gpui_kit::App) -> Visit {
        let mut route = self.route.clone();
        let mut moment = None;
        match (&mut route, &self.detail) {
            (Route::Market, Detail::Market { view, .. }) => {
                moment = view.read(cx).position().map(Moment::Market);
            }
            (Route::Changes(start), Detail::Changes(view)) => {
                let position = view.read(cx).position();
                *start = position.map(|pos| pos.at);
                moment = position.map(Moment::Changes);
            }
            (Route::Portfolio | Route::Holding(_), Detail::Holdings { view, .. }) => {
                moment = Some(Moment::Holdings(view.read(cx).position()));
            }
            (Route::Hours(target), Detail::Hours { view, .. }) => *target = view.read(cx).target(),
            (Route::Instrument(_, mark), Detail::Chart(view)) => *mark = view.read(cx).bookmark(cx),
            (Route::Recap(target), Detail::Recap(view)) => *target = view.read(cx).position(),
            _ => {}
        }
        Visit { route, moment }
    }

    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.visit(cx);
        if same(&route, &previous.route) {
            return;
        }
        self.back.push(previous);
        self.forward.0.clear();
        self.route = route;
        self.apply(window, cx);
    }

    fn restore(&mut self, visit: Visit, window: &mut Window, cx: &mut Context<Self>) {
        // Navigation within Holdings uses one entity and its current
        // preferences. Only a recreated view needs its viewpoint back.
        let kept_holdings = matches!(self.detail, Detail::Holdings { .. });
        self.route = visit.route;
        self.apply(window, cx);
        match (visit.moment, &self.detail) {
            (Some(Moment::Market(position)), Detail::Market { view, .. }) => {
                view.update(cx, |v, cx| v.restore(position, cx));
            }
            (Some(Moment::Changes(position)), Detail::Changes(view)) => {
                view.update(cx, |v, cx| v.restore(position, cx));
            }
            (Some(Moment::Holdings(position)), Detail::Holdings { view, .. }) if !kept_holdings => {
                view.update(cx, |v, cx| v.restore(position, cx));
            }
            _ => {}
        }
    }

    pub(super) fn go_back(
        &mut self,
        _: &actions::Back,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(visit) = self.back.0.pop_back() {
            self.forward.push(self.visit(cx));
            self.restore(visit, window, cx);
        }
    }
    pub(super) fn go_forward(
        &mut self,
        _: &actions::Forward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(visit) = self.forward.0.pop_back() {
            self.back.push(self.visit(cx));
            self.restore(visit, window, cx);
        }
    }

    pub(super) fn new_window(
        &mut self,
        _: &actions::NewWindow,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = window::show_new(&self.app, self.visit(cx).route);
    }
}
