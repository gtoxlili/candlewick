//! Optional selection and machine-readable observations at the exact
//! frame being captured. Filtering skips readback, not input or layout.
use super::*;
use gpui_kit::{ElementId, Pixels, base::test_support};
use serde_json::{Value, json};
use std::path::PathBuf;

thread_local! {
    static CANVAS: std::cell::RefCell<Option<Vec<Value>>> =
        const { std::cell::RefCell::new(None) };
}

/// Shaped Plate labels take a different path from Kit text elements.
/// Observe the line actually sent to GPUI, including any compact notation.
pub(in crate::ui) fn label(
    w: &mut Window,
    line: &gpui_kit::ShapedLine,
    rect_on_screen: Bounds<Pixels>,
    font: f32,
    changed: bool,
) {
    CANVAS.with_borrow_mut(|list| {
        let Some(list) = list else { return };
        let guard = w.content_mask().bounds.intersect(&Bounds::new(Default::default(), w.viewport_size()));
        let clip = rect_on_screen.intersect(&guard);
        let visible = clip.size.width > px(0.) && clip.size.height > px(0.);
        let id = w.with_global_id(ElementId::Name("label".into()), |id, _| path(&id[..id.len()-1]));
        list.push(json!({
           "path":id,"text":line.text.as_ref(),"font":font,"bounds":rect(rect_on_screen),
           "mask":rect(guard),"visible":visible,"changed":changed,
           "clipped": visible && (clip.size.width+px(0.5)<rect_on_screen.size.width || clip.size.height+px(0.5)<rect_on_screen.size.height)
        }));
    });
}

#[derive(Default)]
pub(super) struct Capture {
    select: Vec<(String, bool, bool)>,
    inspect: bool,
    output: Option<PathBuf>,
    count: usize,
}

impl Capture {
    pub(super) fn new() -> Self {
        let list = std::env::var("CANDLEWICK_SHOT").unwrap_or_default();
        let inspect = std::env::var_os("CANDLEWICK_INSPECT").is_some();
        let output = std::env::var_os("CANDLEWICK_RENDER_DIR").map(PathBuf::from);
        assert!(output.is_some() || !inspect, "set CANDLEWICK_RENDER_DIR for frame inspection");
        let mut select = Vec::new();
        if !list.is_empty() {
            for name in list.split(',').map(str::trim) {
                let prefix = name.ends_with('*');
                let key = name.strip_suffix('*').unwrap_or(name);
                assert!(!name.is_empty() && !key.contains('*'), "expected a frame name or prefix*");
                select.push((key.to_owned(), prefix, false));
            }
        }
        Self { select, inspect, output, count: 0 }
    }
    fn wants(&mut self, name: &str) -> bool {
        let mut show = self.select.is_empty();
        for (pattern, prefix, seen) in &mut self.select {
            if name == pattern || (*prefix && name.starts_with(pattern.as_str())) {
                *seen = true;
                show = true;
            }
        }
        show
    }
    pub(super) fn finish(&self) {
        let missing = self
            .select
            .iter()
            .filter_map(|(key, _, seen)| (!seen).then_some(key))
            .collect::<Vec<_>>();
        assert!(missing.is_empty(), "no matching frames: {missing:?}");
        if self.output.is_some() {
            println!(
                "studio: {} frame(s){}",
                self.count,
                if self.inspect { " with layout observations" } else { "" }
            );
        }
    }
    pub(super) fn frame(
        &mut self,
        cx: &mut HeadlessAppContext,
        window: AnyWindowHandle,
        name: &str,
    ) {
        assert!(
            !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
            "invalid capture name {name:?}"
        );
        let show = self.wants(name);
        let inspect = self.inspect && show;
        let layout = cx
            .update_window(window, |_, w, cx| {
                if inspect {
                    CANVAS.set(Some(Vec::new()));
                }
                w.render_frame(cx);
                inspect.then(|| snapshot(w))
            })
            .unwrap();
        if !show {
            return;
        }
        self.count += 1;
        let image = cx.capture_screenshot(window).expect("offscreen renderer");
        assert!(image.width() > 0 && image.height() > 0);
        if let Some(dir) = &self.output {
            image.save(dir.join(format!("{name}.png"))).unwrap();
            if let Some(mut state) = layout {
                state["image"] = json!([image.width(), image.height()]);
                std::fs::write(
                    dir.join(format!("{name}.json")),
                    serde_json::to_vec_pretty(&state).unwrap(),
                )
                .unwrap();
            }
        }
    }
}

fn rect(b: Bounds<Pixels>) -> [f32; 4] {
    [b.left(), b.top(), b.size.width, b.size.height].map(f32::from)
}
fn path(ids: &[ElementId]) -> Vec<String> {
    ids.iter().map(ToString::to_string).collect()
}
pub(super) fn tree(w: &Window) -> Option<Value> {
    w.debug_a11y_tree_json().map(|s| serde_json::from_str(&s).expect("GPUI accessibility tree"))
}

pub(super) fn snapshot(w: &Window) -> Value {
    let mut elements = test_support::snapshots(w);
    elements.sort_by_cached_key(|el| path(el.path()));
    let elements = elements
        .into_iter()
        .map(|el| {
            let focused = el.try_focused();
            let mut row = json!({
                "path":path(el.path()),"bounds":rect(el.bounds()),"visible":el.visible(),
                "role":el.role().map(|r|format!("{r:?}")),"label":el.label(),
                "description":el.description(),"value":el.value(),"number":el.numeric_value(),
                "disabled":el.disabled(),"checked":el.checked(),"expanded":el.expanded(),
                "selected":el.selected(),"focused":focused.as_ref().ok().copied().flatten(),
                "focusError":focused.err(),
            });
            row.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            row
        })
        .collect::<Vec<_>>();
    let texts = test_support::texts(w)
        .into_iter()
        .map(|el| {
            json!({
                "path":path(el.path()),"bounds":rect(el.bounds()),"visible":el.visible(),
                "text":el.text(),"alternative":el.is_alternative()
            })
        })
        .collect::<Vec<_>>();
    let size = w.viewport_size();
    let tree = tree(w);
    let labels = CANVAS.take().unwrap_or_default();
    json!({
        "size":[f32::from(size.width),f32::from(size.height)],
        "scale":w.scale_factor(),
        "elements":elements,
        "texts":texts,
        "canvas":labels,
        "accessibility":tree
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_exact_shot_and_a_series_can_both_match_the_same_frame() {
        let mut c = Capture {
            select: vec![("a-".into(), true, false), ("a-1".into(), false, false)],
            ..Default::default()
        };
        assert!(!c.wants("aaa"));
        assert!(c.wants("a-1"));
        assert!(c.wants("a-2"));
        c.finish();
    }
}
