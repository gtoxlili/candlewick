//! Keep complete watchlist rows on a short work area. The figure, its
//! numeric scale, the graph and the shortcuts all share these dimensions.
use super::*;

pub(super) const FRAME: f32 = 2.;
pub(super) const HEADER: f32 = 42.;
pub(super) const FOOTER: f32 = 49.;
pub(super) const VEIL: f32 = 39.;
pub(super) const SELECTOR: f32 = 36.;
const CHROME: f32 = FRAME + HEADER + SELECTOR + FOOTER;
const ACCOUNT: f32 = 49.;
const TRACE: f32 = 69.;

pub(super) fn height(count: usize, book: bool, account: bool) -> f32 {
    let primary = if count == 0 {
        if book { 448. } else { 350. }
    } else {
        CHROME + HEIGHT + TRACE + ROW * count.min(5) as f32
    };
    primary + if account { ACCOUNT } else { 0. }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Space {
    pub width: f32,
    pub height: f32,
    pub object: f32,
    pub leading: f32,
    pub lens: f32,
    pub trace: f32,
}
impl Space {
    pub fn fit(w: f32, h: f32, count: usize, account: bool) -> Self {
        let narrow = (WIDTH - w).max(0.);
        let leading = (195. - narrow * 0.404).max(143.);
        let available = h - CHROME - if account { ACCOUNT } else { 0. };
        let rows = ((available - HEIGHT - TRACE) / ROW)
            .ceil()
            .max(if available >= 284. { 2. } else { 1. })
            .min(count as f32);
        let total = (available - rows * ROW).clamp(184., HEIGHT + TRACE);
        let trace = (TRACE - (HEIGHT + TRACE - total) * 0.26).round().max(43.);
        Self {
            width: w,
            height: h,
            object: (286. - narrow * 1.13).max(135.),
            leading,
            lens: total - trace,
            trace,
        }
    }
    pub fn empty(self, account: bool) -> (f32, f32) {
        let room = self.height - (FRAME + HEADER + FOOTER) - if account { ACCOUNT } else { 0. };
        let mark = (room - 31.).clamp(135., 280.);
        let button = FRAME / 2. + HEADER + (room + mark) * 0.5;
        (mark, button)
    }
    pub fn compact(self) -> bool {
        self.lens < 187.
    }
    pub fn scale_top(self) -> f32 {
        let mid = self.lens * 0.5;
        (mid - candlewick_prism::Reading::axis(self.object, self.lens) - 21.).max(15.)
    }
    pub fn resize(self, out: &mut ui::keymap::Sheet) {
        if self.width >= WIDTH {
            return;
        }
        let factor = (self.width / WIDTH).max(0.68);
        for cue in &mut out.cues {
            cue.at.0 *= factor;
            cue.anchor.0 *= factor;
            cue.width *= factor;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserve_whole_rows_before_fitting_the_figure() {
        for n in 1..=30 {
            for book in [true, false] {
                let h = height(n, book, book);
                let s = Space::fit(440., h, n, book);
                assert_eq!(s.lens, HEIGHT);
                assert_eq!(s.trace, TRACE);
                for limit in (424..=700).step_by(2) {
                    let h = (limit as f32).min(h);
                    let s = Space::fit(388., h, n, book);
                    let remaining = h - CHROME - s.lens - s.trace - if book { ACCOUNT } else { 0. };
                    assert_eq!(remaining % ROW, 0., "{n} / {h} / {book}");
                    assert!(remaining >= ROW);
                }
            }
        }
    }
}
