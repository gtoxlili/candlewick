//! Only the camera changes the expensive texture. Each cross section
//! follows a line through the chosen point and travels as a GPUI path.
use super::*;
use optics::XY;

struct Cross {
    pair: Pair,
    axis: Axis,
    phase: f32,
    locked: bool,
}

fn sight(g: &mut Plate, r: &Record, proj: Projection, p: Palette, cross: &Cross) {
    let Cross { pair: s, axis, phase, locked } = *cross;
    let line = axis.through(s);
    let base = proj.at(s, 0.);
    let a = proj.base(s.from);
    let b = proj.base(s.to);
    let ink = if axis == Axis::To { p.glow } else { p.brass };
    let Some(z) = r.relief.height(s) else {
        g.stroke([a, base, b], 1., ink.opacity(0.65));
        g.stroke([(base.0 - 4., base.1 - 4.), (base.0 + 4., base.1 + 4.)], 1.6, ink);
        g.stroke([(base.0 - 4., base.1 + 4.), (base.0 + 4., base.1 - 4.)], 1.6, ink);
        return;
    };
    let center = proj.at(s, z);
    let [low, high] = line.limits(r.bars.len());
    let root = line.index(s);
    let traversed = 1. - (1. - phase).powi(3);
    let first = root - ((root - line.index(low)) as f32 * traversed).round() as usize;
    let last = root + ((line.index(high) - root) as f32 * traversed).round() as usize;
    let mut row = Vec::new();
    let mut prev = None;
    let stroke = |g: &mut Plate, points: &mut Vec<XY>| {
        if points.len() > 1 {
            g.stroke(points.iter().copied(), 3.6, p.background.alpha(0.68));
            g.stroke(points.iter().copied(), 1.31, ink.opacity(0.88));
        }
        points.clear();
    };
    g.stroke([proj.at(low, 0.), proj.at(high, 0.)], 0.89, ink.opacity(0.43));
    for q in r.cut(line) {
        let index = line.index(q);
        if index < first || index > last {
            continue;
        }
        if prev.is_some_and(|i| i + 1 != index) {
            stroke(g, &mut row);
        }
        let pos = proj.at(q, r.relief.height(q).unwrap());
        row.push(pos);
        if phase < 1. && index != root && (index == first || index == last) {
            g.sparkle(pos, 6., ink.opacity((1. - phase) * 0.87));
        }
        prev = Some(index);
    }
    stroke(g, &mut row);
    g.shape([a, base, b], ink.alpha(0.092));
    g.stroke([a, base, b], 0.96, ink.opacity(0.86));
    g.stroke([a, b], 1.45, ink.opacity(0.91));
    for (pt, ink) in [(a, p.brass), (b, p.glow)] {
        g.bloom(pt, 7., ink.opacity(0.78));
        g.dot(pt, 2.2, ink);
        g.dot(pt, 1., p.background);
    }
    if (center.1 - base.1).abs() > 2. {
        g.fill(
            base.0 - 1.6,
            center.1.min(base.1),
            3.2,
            (center.1 - base.1).abs(),
            p.background.opacity(0.41),
        );
        g.fill(base.0 - 0.62, center.1.min(base.1), 1.24, (center.1 - base.1).abs(), ink);
        g.dot(base, 2.45, ink);
    }
    g.bloom(center, 12., ink.opacity(0.9));
    g.dot(center, 5.14, p.background.opacity(0.92));
    g.arc(center, 4.5, (0., std::f32::consts::TAU), 1.35, ink);
    if locked {
        g.sparkle(center, 4., ink);
    } else {
        g.dot(center, 2.4, ink);
    }
}

impl Panel {
    fn hit(&self, point: Point<Pixels>) -> Option<Pair> {
        let (area, space) = self.area.get()?;
        let x = f32::from(point.x - area.left());
        let y = f32::from(point.y - area.top());
        let record = self.source.record.as_ref()?;
        space.pick(&record.relief, x, y)
    }

    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if e.button == MouseButton::Right {
            if e.click_count >= 2 {
                self.turn = REST;
                self.drag = None;
                cx.notify();
            } else {
                self.drag = Some(Drag::Turn(f32::from(e.position.x), self.turn));
            }
            return;
        }
        if let Some(point) = self.hit(e.position) {
            if e.click_count >= 2 {
                self.pick(point, true, cx);
                self.link(cx);
            } else {
                let pin = !self.locked || self.selected != Some(point);
                self.pick(point, pin, cx);
                self.drag = Some(Drag::Row(self.axis.through(point)));
            }
        } else if self.locked {
            self.release(cx);
        }
    }

    fn motion(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        match (self.drag, e.pressed_button) {
            (Some(Drag::Turn(at, angle)), Some(MouseButton::Right)) => {
                let yaw = (angle + (f32::from(e.position.x) - at) * 0.006).clamp(-1., 1.);
                if self.turn != yaw && !self.planar() {
                    self.turn = yaw;
                    cx.notify();
                }
            }
            (Some(Drag::Row(line)), Some(MouseButton::Left)) => {
                if let Some((area, space)) = self.area.get()
                    && let Some(r) = &self.source.record
                {
                    let x = f32::from(e.position.x - area.left());
                    let next = line.nearest(r.bars.len(), x, |q| space.at(q, 0.).0);
                    self.pick(next, true, cx);
                }
            }
            (_, None) => {
                self.drag = None;
                if !self.locked
                    && let Some(next) = self.hit(e.position)
                {
                    self.pick(next, false, cx);
                }
            }
            _ => (),
        }
    }

    pub(super) fn up_button(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag = None;
    }

    pub(super) fn plot(
        &self,
        r: Rc<Record>,
        selection: Pair,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tilt = self.tilt.frame(w, cx);
        let pose = Pose { tilt, turn: self.turn, up: prism::rgb(p.up), down: prism::rgb(p.down) };
        let canvas = self.glass.clone();
        let area = self.area.clone();
        let cross = Cross {
            pair: selection,
            axis: self.axis,
            phase: self.trace.map_or(1., |reveal| reveal.phase(315., w, cx)),
            locked: self.locked,
        };
        let figure = optics::plate(move |g, _| {
            let projection = Projection::new(g.w, g.h, &r.relief, pose.tilt, pose.turn);
            area.set(Some((g.bounds, projection)));
            canvas.horizon(g, r.relief.clone(), p, pose);
            sight(g, &r, projection, p, &cross);
        });
        div()
            .id("horizon-sheet")
            .test_support()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .relative()
            .cursor(if matches!(self.drag, Some(Drag::Turn(..))) {
                CursorStyle::ClosedHand
            } else if matches!(self.drag, Some(Drag::Row(_))) {
                CursorStyle::ResizeLeftRight
            } else {
                CursorStyle::Crosshair
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::up_button))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::up_button))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up_button))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::up_button))
            .on_mouse_move(cx.listener(Self::motion))
            .child(figure.absolute().inset_0())
    }
}
