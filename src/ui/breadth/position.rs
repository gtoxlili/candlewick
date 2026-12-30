//! History stores identifiers and time coordinates, never a frozen feed
//! or another hour of quotes. Re-enter the interval only while the endpoint
//! receipts are still present on the same local tape.
use super::*;

pub(in crate::ui) struct Position {
    id: String,
    basis: Basis,
    align: Origin,
    locked: bool,
    bars: bool,
    probe: Option<u64>,
    endpoints: Option<(u64, u64)>,
}

impl Overview {
    pub(in crate::ui) fn position(&self) -> Option<Position> {
        let row = self.watch.rows.get(self.selected)?;
        Some(Position {
            id: row.id.clone(),
            basis: self.basis,
            align: self.align,
            locked: self.locked,
            bars: self.bars,
            probe: self.probe,
            endpoints: self.section.quotes[self.selected].and_then(|m| m.observed),
        })
    }

    pub(in crate::ui) fn restore(&mut self, pos: Position, cx: &mut Context<Self>) {
        let Some(index) = self.watch.rows.iter().position(|row| row.id == pos.id) else { return };
        self.selected = index;
        self.bars = pos.bars;
        self.open = Tween::fixed(f32::from(!self.bars), cx);
        self.locked = pos.locked;
        self.align = pos.align;
        self.basis = match pos.basis {
            Basis::Since if self.watch.last_look.is_some() => Basis::Since,
            Basis::Cut(a, b)
                if self.timeline.from <= a && b <= self.timeline.now && pos.endpoints.is_some() =>
            {
                Basis::Cut(a, b)
            }
            _ => Basis::Source,
        };
        self.section = Section::new(&self.watch, self.basis, self.align);
        if self.section.sweep.is_some() {
            if self.section.quotes[index].and_then(|m| m.observed) == pos.endpoints {
                self.probe = pos.probe;
                self.locked |= pos.probe.is_some();
            } else {
                self.basis = Basis::Source;
                self.section = Section::new(&self.watch, self.basis, self.align);
            }
        }
        cx.notify();
    }
}
