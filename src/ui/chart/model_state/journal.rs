//! One writer for ui.json. The last chart to close may have been the
//! first one opened. A window publishes only the preference it touched,
//! and a committed edit goes to all charts of the same instrument.
use super::{ChartModel, ChartPrefs};
use crate::ui::{chart::analysis::Edition, prefs::UiPrefs};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EntityId, Global, Subscription, Task, WeakEntity,
};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

struct Library(Entity<Journal>);
impl Global for Library {}

pub(super) struct Journal {
    path: Option<PathBuf>,
    data: UiPrefs,
    open: BTreeMap<String, WeakEntity<Sheet>>,
    dirty: bool,
    pending: Option<Task<()>>,
}

/// The last reference goes away with the last chart of the instrument.
/// A cold reopen gets the stored strokes without a retained undo stack.
struct Sheet {
    edition: Edition,
    writer: Option<EntityId>,
}

pub(super) struct Binding {
    sheet: Entity<Sheet>,
    _updates: Subscription,
}

impl Journal {
    pub(super) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(library) = cx.try_global::<Library>() {
            return library.0.clone();
        }
        let path = crate::app::config_dir().join("ui.json");
        let journal = cx.new(|cx| Self::open(path, cx));
        cx.set_global(Library(journal.clone()));
        journal
    }

    fn open(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let (path, data) = match UiPrefs::load(&path) {
            Ok(data) => (Some(path), data),
            Err(e) => {
                // Do not replace an unreadable file with an empty chart.
                log::warn!("UI preferences could not be read. Keeping the file untouched: {e}");
                (None, UiPrefs::default())
            }
        };
        cx.on_app_quit(|this, _| {
            this.pending.take();
            this.flush();
            async {}
        })
        .detach();
        Self { path, data, open: BTreeMap::new(), dirty: false, pending: None }
    }

    pub(super) fn view(&self) -> ChartPrefs {
        // Opening one window does not clone the other instruments' drawings.
        let p = &self.data.chart;
        ChartPrefs {
            interval: p.interval,
            modes: p.modes.clone(),
            tab: p.tab,
            book_step: p.book_step,
            bars: p.bars,
            indicators: p.indicators.clone(),
            drawings: BTreeMap::new(),
        }
    }

    fn sheet(&mut self, id: &str, cx: &mut Context<Self>) -> Entity<Sheet> {
        if let Some(sheet) = self.open.get(id).and_then(WeakEntity::upgrade) {
            return sheet;
        }
        self.open.retain(|_, weak| weak.upgrade().is_some());
        let drawings = self.data.chart.drawings.get(id).cloned().unwrap_or_default();
        let sheet = cx.new(|_| Sheet { edition: Edition::initial(drawings), writer: None });
        self.open.insert(id.to_owned(), sheet.downgrade());
        sheet
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        if self.path.is_none() {
            return;
        }
        let timer = cx.background_executor().timer(Duration::from_millis(500));
        self.pending = Some(cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |this, _| this.flush());
        }));
    }

    fn flush(&mut self) {
        if self.dirty
            && let Some(path) = &self.path
        {
            match self.data.save(path) {
                Ok(()) => self.dirty = false,
                Err(e) => log::warn!("saving UI preferences: {e}"),
            }
        }
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        self.flush();
    }
}

impl ChartModel {
    pub(super) fn prefer(&mut self, cx: &mut Context<Self>, edit: impl Fn(&mut ChartPrefs)) {
        edit(&mut self.prefs);
        if let Some(book) = &self.journal {
            book.update(cx, |book, cx| {
                edit(&mut book.data.chart);
                book.schedule(cx);
            });
        }
    }

    pub(super) fn bind_drawings(&mut self, cx: &mut Context<Self>) {
        self.binding = None;
        let (Some(book), Some(id)) = (&self.journal, &self.instrument_id) else { return };
        let sheet = book.update(cx, |book, cx| book.sheet(id, cx));
        self.analysis.open(&sheet.read(cx).edition);
        let updates = cx.observe(&sheet, |this, sheet, cx| {
            let source = sheet.read(cx);
            if source.writer != Some(cx.entity_id()) {
                this.analysis.receive(&source.edition);
                this.analysis_changed(cx);
            }
        });
        self.binding = Some(Binding { sheet, _updates: updates });
    }

    pub(super) fn publish_drawings(&self, cx: &mut Context<Self>) {
        let (Some(book), Some(binding), Some(id)) =
            (&self.journal, &self.binding, &self.instrument_id)
        else {
            return;
        };
        let writer = cx.entity_id();
        binding.sheet.update(cx, |sheet, cx| {
            sheet.edition = self.analysis.edition();
            sheet.writer = Some(writer);
            cx.notify();
        });
        book.update(cx, |book, cx| {
            let drawings = &mut book.data.chart.drawings;
            if self.analysis.drawings.is_empty() {
                drawings.remove(id);
            } else {
                drawings.insert(id.clone(), self.analysis.drawings.clone());
            }
            book.schedule(cx);
        });
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn join_journal(&mut self, cx: &mut Context<Self>) {
        self.journal = Some(Journal::shared(cx));
        self.bind_drawings(cx);
        cx.notify();
    }
}
