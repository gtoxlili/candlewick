use super::*;
use crate::ui::keymap::{Host, Input::*, Legend, Sheet, State};

impl Host for Glance {
    fn keymap(&mut self) -> &mut State {
        &mut self.keymap
    }
    fn allowed(&self, w: &Window, cx: &gpui_kit::App) -> bool {
        self.account.peek().is_none()
            && self.dragging.is_none()
            && !self.aim.as_ref().is_some_and(|v| v.busy(w, cx))
            && !self.minute.as_ref().is_some_and(|v| v.busy())
            && self.arm.is_none()
            && self.grip.is_none()
            && !self.rack.as_ref().is_some_and(|r| r.busy())
            && !self.dial.as_ref().is_some_and(|v| v.busy())
    }
    fn legend(&self, w: &Window, _: &gpui_kit::App, _: bool) -> Legend {
        let mut sheet = self.controls(w);
        self.space.resize(&mut sheet);
        if let Some(cue) = sheet.cues.iter_mut().find(|cue| cue.input == Tap("b")) {
            let pos = self.strip_bounds.get().center();
            if pos.x > px(0.) {
                cue.anchor = (f32::from(pos.x), f32::from(pos.y));
            }
        }
        sheet.arrange();
        Legend::Callouts(sheet)
    }
}
impl Glance {
    fn controls(&self, w: &Window) -> Sheet {
        let h = f32::from(w.viewport_size().height);
        let mut out = Sheet::new(t!("watch.panel"));
        out.top = h - 42.;
        let band = (h - 58.).max(255.);
        if self.rack.is_some() {
            out.title = t!("rack.title");
            out.cue(Tap("w"), t!("map.back"), (16., 63.), 150., (20., 20.));
            out.cue(Tap("r"), t!("scan.update"), (248., 63.), 170., (366., 20.));
            out.cue(Pair("up", "down"), t!("map.step"), (16., 153.), 179., (50., 205.));
            out.cue(Pair("left", "right"), t!("map.choose"), (221., 153.), 202., (340., 205.));
            out.cue(Tap("enter"), t!("map.pin"), (218., band - 15.), 204., (373., h - 19.));
            return out;
        }
        if self.aim.is_some() {
            out.title = t!("monitor.create");
            let y = 42. + self.space.lens;
            if self.watch.rows[self.active()].live_range().is_some() {
                out.cue(Pair("h", "l"), t!("aim.extremes"), (134., y + 67.), 204., (324., y + 51.));
            }
            out.cue(Tap("a"), t!("map.back"), (14., 67.), 156., (21., 22.));
            out.cue(Pair("up", "down"), t!("aim.steps"), (227., 67.), 196., (418., y * 0.58));
            out.cue(
                Pair("shift-up", "shift-down"),
                t!("aim.fine"),
                (119., y * 0.67),
                227.,
                (101., y * 0.48),
            );
            out.cue(Pair("[", "]"), t!("aim.radius"), (14., y + 27.), 172., (57., y + 13.));
            out.cue(Tap("r"), t!("aim.reset"), (222., y + 27.), 203., (128., y + 18.));
            out.cue(Tap("e"), t!("aim.focus"), (16., y + 106.), 177., (116., y + 85.));
            out.cue(Tap("enter"), t!("monitor.create"), (224., y + 106.), 197., (366., y + 85.));
            return out;
        }
        if self.hours.is_some() {
            out.title = t!("hours.title");
            out.cue(Tap("t"), t!("map.back"), (15., 65.), 161., (23., 22.));
            out.cue(Pair("up", "down"), t!("map.venue"), (233., 65.), 190., (318., 20.));
            out.cue(Tap("z"), t!("map.zone"), (15., band * 0.51), 149., (118., band * 0.38));
            out.cue(Tap("h"), t!("map.holiday"), (233., band * 0.51), 190., (301., band * 0.39));
            out.cue(Tap("n"), t!("map.next"), (15., band * 0.70), 182., (185., band * 0.63));
            out.cue(
                Pair("left", "right"),
                t!("map.wind"),
                (233., band * 0.7),
                190.,
                (220., band * 0.64),
            );
            out.cue(Tap("space"), t!("map.now"), (15., band - 6.), 161., (99., band - 40.));
            out.cue(Tap("enter"), t!("map.large"), (233., band - 6.), 190., (385., band - 45.));
            return out;
        }
        if let Some(reader) = &self.dial {
            out.title = t!("dial.title");
            out.cue(Tap("i"), t!("map.back"), (16., 63.), 150., (20., 20.));
            out.cue(Tap("r"), t!("scan.update"), (248., 63.), 170., (366., 20.));
            out.cue(Pair("left", "right"), t!("map.step"), (17., 132.), 184., (243., 122.));
            out.cue(Pair("h", "l"), t!("minute.maxMin"), (225., 132.), 200., (342., 175.));
            let bottom = 42. + self.space.lens;
            out.cue(Tap("space"), t!("minute.all"), (16., bottom + 36.), 168., (130., bottom));
            out.cue(
                Pair("[", "]"),
                t!("minute.zoom"),
                (220., bottom + 36.),
                202.,
                (328., bottom - 25.),
            );
            out.cue(Pair("up", "down"), t!("map.choose"), (16., band - 16.), 180., (79., band));
            if reader.can_pin() {
                out.cue(Tap("g"), t!("dial.pin"), (225., band - 16.), 190., (382., h - 23.));
            }
            return out;
        }
        if let Some(reader) = &self.minute {
            out.title = t!("minute.title");
            out.cue(Tap("z"), t!("map.back"), (15., 62.), 132., (21., 21.));
            out.cue(Tap("r"), t!("scan.update"), (248., 62.), 170., (364., 22.));
            out.cue(Pair("left", "right"), t!("minute.step"), (14., 142.), 202., (113., 111.));
            out.cue(Pair("h", "l"), t!("minute.maxMin"), (229., 142.), 195., (296., 110.));
            out.cue(
                Pair("[", "]"),
                t!("minute.zoom"),
                (14., band * 0.61),
                198.,
                (169., band * 0.65),
            );
            out.cue(Tap("space"), t!("minute.all"), (247., band * 0.61), 167., (223., band * 0.65));
            if reader.has_common() {
                out.cue(
                    Tap("c"),
                    t!("minute.shared"),
                    (100., band * 0.76),
                    212.,
                    (147., band * 0.68),
                );
            }
            out.cue(Pair("up", "down"), t!("map.choose"), (14., band - 25.), 180., (79., band));
            out.cue(Tap("enter"), t!("minute.hold"), (229., band - 25.), 188., (369., h - 21.));
            return out;
        }
        if let Some(view) = &self.rewind {
            out.title = t!("map.past");
            out.cue(Tap("d"), t!("map.back"), (16., 60.), 156., (21., 20.));
            if self.watch.rows.len() > 1 {
                out.cue(Pair("up", "down"), t!("map.choose"), (237., 60.), 186., (372., 22.));
            }
            out.cue(Pair("[", "]"), t!("map.bars"), (16., 143.), 182., (79., 106.));
            if !view.disconnected() {
                out.cue(Tap("r"), t!("map.refresh"), (237., 143.), 186., (332., 106.));
            }
            if !view.loaded() {
                out.cue(
                    Tap("enter"),
                    t!("map.openChart"),
                    (237., band - 16.),
                    186.,
                    (372., band - 52.),
                );
                return out;
            }
            out.cue(
                Pair("h", "l"),
                t!("map.highLow"),
                (16., band * 0.61),
                185.,
                (98., band * 0.48),
            );
            out.cue(
                Hold("space"),
                if view.back() { t!("map.swivel") } else { t!("map.reverse") },
                (227., band * 0.61),
                196.,
                (311., band * 0.48),
            );
            out.cue(
                Pair("left", "right"),
                t!("map.start"),
                (16., band - 49.),
                168.,
                (50., band - 94.),
            );
            out.cue(
                Pair("shift-left", "shift-right"),
                t!("map.end"),
                (211., band - 49.),
                212.,
                (375., band - 94.),
            );
            return out;
        }
        if self.wallet.visible {
            out.title = t!("workspace.holdings");
            out.cue(Tap("p"), t!("map.back"), (16., 65.), 182., (42., 21.));
            out.cue(Tap("r"), t!("changes.title"), (230., 65.), 193., (336., 21.));
            out.cue(
                Hold("space"),
                t!("map.straight"),
                (115., 254_f32.min(band * 0.57)),
                210.,
                (218., band * 0.34),
            );
            out.cue(
                Pair("up", "down"),
                t!("map.asset"),
                (16., band - 47.),
                190.,
                (52., band - 99.),
            );
            out.cue(Tap("enter"), t!("map.openItem"), (233., band - 47.), 190., (378., band - 99.));
            return out;
        }
        let search = Tap(primary!("k"));
        out.cue(Tap("t"), t!("hours.title"), (266., 62.), 157., (362., 22.));
        if self.watch.rows.is_empty() {
            let account = self.account.present();
            let (_, base) = self.space.empty(account);
            out.cue(search, t!("workspace.search"), (18., base - 72.), 153., (161., base));
            if account {
                let (what, label) = self.balance_cue();
                out.cue(what, label, (231., base - 38.), 192., (278., h - 74.));
            }
            return out;
        }
        let bottom = 42. + self.space.lens + self.space.trace;
        let d = 42. + self.space.lens * 0.77;
        let history = self.watch.last_look.is_some();
        let item = &self.watch.rows[self.active()];
        out.cue(Tap("enter"), t!("map.openChart"), (16., 84.), 139., (98., 54.));
        if !self.awaiting() {
            out.cue(Tap("d"), t!("map.past"), (265., d), 158., (383., 42. + self.space.lens - 11.));
            out.cue(
                Gesture(t!("guide.drag")),
                t!("map.spin"),
                (265., (d + 74.) * 0.5),
                158.,
                (344., (d + 250.) * 0.235),
            );
        }
        if !item.stale && item.quote.is_some() {
            out.cue(Tap("a"), t!("map.newAlert"), (265., d + 36.), 158., (418., d - 17.));
        }
        if item.minute {
            out.cue(Tap("z"), t!("minute.title"), (16., (d + 78.) * 0.5), 173., (143., 72.));
        }
        if self.target().is_some() {
            out.cue(Tap("f"), t!("map.keep"), (16., d), 170., (187., d * 0.68));
        }
        if item.has_trail() && !self.awaiting() {
            out.cue(
                Tap("i"),
                t!("dial.title"),
                (239., bottom - 12.),
                176.,
                (327., bottom - self.space.trace * 0.73),
            );
            let (input, text) = if self.pinned.is_some() {
                (Pair("left", "right"), t!("map.step"))
            } else {
                (Gesture(t!("map.click")), t!("map.pin"))
            };
            out.cue(
                input,
                text,
                (16., bottom - 12.),
                184.,
                (115., bottom - self.space.trace * 0.73),
            );
        }
        if history {
            out.cue(Tap("r"), t!("recap.title"), (122., 42.), 135., (335., 22.));
        }
        let extra = if self.account.present() {
            let (key, action) = self.balance_cue();
            out.cue(key, action, (16., bottom + 48.), 161., (35., bottom + 19.));
            49.
        } else {
            0.
        };
        let start = bottom + extra;
        if history && self.pinned.is_none() {
            out.cue(
                Pair("left", "right"),
                t!("map.since"),
                (224., start + 66.),
                199.,
                (394., start + 17.),
            );
        }
        if self.watch.rows.len() > 1 {
            if self.can_pull() {
                out.cue(Tap("w"), t!("rack.title"), (16., bottom + 20.), 185., (185., start + 17.));
            }
            if !self.awaiting() {
                out.cue(
                    Tap("b"),
                    if self.excursions() { t!("watch.excursion") } else { t!("watch.jump") },
                    (250., (start - 5.).max(bottom + 27.)),
                    173.,
                    (155., start + 18.),
                );
            }
            out.cue(
                Pair("up", "down"),
                t!("map.choose"),
                (16., (start + 88.).min(h - 64.)),
                184.,
                (45., start + 50.),
            );
            out.cue(search, t!("workspace.search"), (243., h - 74.), 180., (329., h - 51.));
        } else {
            out.cue(search, t!("workspace.search"), (16., start + 58.), 162., (122., start + 81.));
        }
        out
    }

    fn balance_cue(&self) -> (ui::keymap::Input, &'static str) {
        if self.account.covered() {
            (Hold("v"), t!("map.peek"))
        } else {
            (Tap("p"), t!("workspace.holdings"))
        }
    }
}
