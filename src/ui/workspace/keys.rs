//! View-specific controls live with the state they describe. The workspace
//! contributes only the navigation commands it handles itself.
use super::*;
use ui::keymap::{Deck, Host, Input::*, Legend, State};

impl Host for Workspace {
    const TABS: bool = true;
    fn keymap(&mut self) -> &mut State {
        &mut self.keymap
    }

    fn allowed(&self, w: &Window, _: &gpui_kit::App) -> bool {
        Self::controls_allowed(w)
    }

    fn legend(&self, _: &Window, cx: &gpui_kit::App, global: bool) -> Legend {
        if !global {
            let mut deck = match &self.detail {
                Detail::Hours { .. } => clock(),
                Detail::Chart(view) => view.read(cx).commands(cx),
                Detail::Market { view, .. } => view.read(cx).commands(),
                Detail::Comparison(view) => view.read(cx).commands(),
                Detail::Recap(view) => view.read(cx).commands(),
                Detail::Alerts(view) => view.read(cx).commands(),
                Detail::Holdings { view, .. } => view.read(cx).commands(),
                Detail::Changes(view) => view.read(cx).commands(),
            };
            if deck.is_empty() {
                deck.add(Tap(primary!("k")), t!("workspace.search"));
                deck.add(Tap(primary!("shift-m")), t!("watch.market"));
                deck.add(Tap(primary!("0")), t!("workspace.holdings"));
            }
            return Legend::Keys(deck);
        }
        let mut deck = Deck::new(t!("guide.workspace"));
        deck.add(Tap(primary!("k")), t!("workspace.search"));
        deck.add(Tap(primary!("n")), t!("workspace.hintNewWindow"));
        deck.add(Tap(platform::window::TOGGLE_SIDEBAR), t!("guide.sidebar"));
        deck.add(Tap(primary!("shift-m")), t!("watch.market"));
        deck.add(Tap(primary!("0")), t!("workspace.holdings"));
        deck.add(Tap(primary!("shift-a")), t!("watch.alarm"));
        deck.add(Tap(primary!("shift-c")), t!("study.title"));
        deck.add(Tap(primary!("shift-r")), t!("recap.title"));
        deck.add(Tap(primary!("/")), t!("guide.title"));
        if !self.back.is_empty() {
            deck.add(Tap(primary!("[")), t!("workspace.back"));
        }
        if !self.forward.is_empty() {
            deck.add(Tap(primary!("]")), t!("workspace.forward"));
        }
        Legend::Keys(deck)
    }
}

impl Workspace {
    pub(super) fn controls_allowed(w: &Window) -> bool {
        if w.has_active_prompt() {
            return false;
        }
        let contexts = w.context_stack();
        matches!(
            contexts.iter().rev().filter_map(|c| c.primary()).next().map(|v| v.key.as_ref()),
            Some("Chart" | "Workspace" | "DataTable")
        )
    }
}

fn clock() -> Deck {
    let mut d = Deck::new(t!("hours.title"));
    d.add(Pair("up", "down"), t!("map.venue"));
    d.add(Pair("left", "right"), t!("map.wind"));
    d.add(Pair("shift-left", "shift-right"), t!("map.minute"));
    d.add(Pair("[", "]"), t!("map.time"));
    d.add(Tap("n"), t!("map.next"));
    d.add(Tap("h"), t!("map.holiday"));
    d.add(Tap("z"), t!("map.zone"));
    d.add(Tap("space"), t!("map.now"));
    d.add(Tap("0"), t!("map.restore"));
    d.add(Tap("t"), t!("map.close"));
    d
}
