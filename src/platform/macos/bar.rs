//! The menu bar status item and its native dropdown.
//!
//! Everything here runs on the main thread: `bar::request_render` schedules
//! one pass there per burst of updates, and that pass only touches AppKit for
//! strings that changed.

use crate::app::App;

use std::{cell::RefCell, error::Error, io::Cursor};

use objc2::{AnyThread, MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSAttributedStringNSStringDrawing, NSColor,
    NSFont, NSFontAttributeName, NSFontWeightRegular, NSForegroundColorAttributeName, NSMenu,
    NSMenuItem, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSStatusItem,
    NSTextAlignment, NSTextTab,
};
use objc2_foundation::{NSArray, NSDictionary, NSMutableAttributedString, NSRange, NSString};
use tray_icon::{
    Icon, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{ContextMenu, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

use super::ticker;
use crate::{
    bar::{self, Action, Holdings, Row, Shape, Slot, SyncedMenu, SyncedShape, Ticker, View},
    i18n::Locale,
    model::{ColorScheme, Instrument},
};

const ID_HOLDINGS: &str = "holdings";
/// Any row of the holdings submenu: all of them open the window.
const ID_HOLDINGS_ROW: &str = "holdings-row";
const ID_SETTINGS: &str = "settings";
const ID_SEARCH: &str = "search";
const ID_EMPTY: &str = "empty";
const ID_UPDATE: &str = "update";
const ID_CHECK_UPDATE: &str = "check-update";
const ID_QUIT: &str = "quit";
const INSTRUMENT_PREFIX: &str = "instrument:";
/// A row of the synced watchlist's submenu: opens that instrument's chart.
const SYNCED_PREFIX: &str = "synced:";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn template_icon() -> Result<Icon> {
    let decoder =
        png::Decoder::new(Cursor::new(include_bytes!("../../../icons/tray-template.png")));
    let mut reader = decoder.read_info()?;
    let mut rgba = vec![0; reader.output_buffer_size().ok_or("invalid tray icon dimensions")?];
    let frame = reader.next_frame(&mut rgba)?;
    rgba.truncate(frame.buffer_size());
    Ok(Icon::from_rgba(rgba, frame.width, frame.height)?)
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Installs the process-wide native event handlers before the event loop starts.
pub fn install_event_handlers() {
    MenuEvent::set_event_handler(Some(|event| {
        let app = APP.with_borrow(Clone::clone);
        if let Some(app) = app {
            on_menu_event(&app, event);
        }
    }));
    TrayIconEvent::set_event_handler(Some(|event| {
        if let TrayIconEvent::Click { button_state: MouseButtonState::Down, .. } = event {
            let app = APP.with_borrow(Clone::clone);
            if let Some(app) = app {
                bar::menu_opening(&app);
            }
        }
    }));
}

struct Ui {
    tray: TrayIcon,
    icon: Icon,
    /// The menu exists even when tray-icon detaches it from the status item.
    menu: Option<Retained<NSMenu>>,
    /// The holdings submenu, while the layout has one.
    submenu: Option<Retained<NSMenu>>,
    /// The synced watchlist's submenu and its groups', while the layout has
    /// them.
    synced_menu: Option<Retained<NSMenu>>,
    synced_groups: Vec<Retained<NSMenu>>,
    status_item: Option<Retained<NSStatusItem>>,
    fonts: Fonts,
    /// What the current menu was built for; a change rebuilds it. `None`
    /// until the first build, so even an empty list gets a menu.
    layout: Option<Layout>,
    /// Column widths in points, for the dropdown and for the submenu. They
    /// only grow while the layout stays the same, so an open menu never
    /// shifts as prices tick.
    columns: Table,
    sub_columns: Table,
    synced_columns: Table,
    scheme: ColorScheme,
    /// As applied to the menu: the holdings, the watchlist's rows, the
    /// synced watchlist.
    holdings: Option<Holdings>,
    rows: Vec<Row>,
    synced: Option<SyncedMenu>,
    /// `None` until applied to the current menu.
    caption: Option<String>,
    /// What the status item shows: `None` is the template icon. `Some(None)`
    /// only before the first render, so that one always applies.
    ticker: Option<Option<Ticker>>,
}

struct Fonts {
    /// The menu font with tabular digits, so prices line up digit by digit.
    row: Retained<NSFont>,
    caption: Retained<NSFont>,
}

#[derive(Debug, Clone, PartialEq)]
struct Layout {
    watchlist: Vec<Instrument>,
    /// The offered update.
    update: Option<String>,
    /// A holdings row with this submenu leads the menu, with a separator
    /// after it.
    holdings: Option<Shape>,
    /// A row whose submenu has a row for each of these instruments, then a
    /// submenu for each of these groups, follows the watchlist.
    synced: Option<SyncedShape>,
    /// What the fixed items say.
    locale: Locale,
}

impl Layout {
    /// The menu index of watchlist row `index`; the status caption follows
    /// the last row.
    fn row(&self, index: usize) -> isize {
        (index + if self.holdings.is_some() { 2 } else { 0 }) as isize
    }

    /// The menu index of the synced watchlist's row: after the watchlist's
    /// rows and caption, or the line saying it is empty.
    fn synced_row(&self) -> isize {
        self.row(self.watchlist.len().max(1)) + isize::from(!self.watchlist.is_empty())
    }
}

/// Where the synced watchlist's submenu puts its first group and its
/// caption: after its rows (and a separator when groups follow them), and
/// after the groups (and a separator when anything is above it).
fn synced_slots(rows: usize, groups: usize) -> (usize, usize) {
    let first_group = rows + usize::from(rows > 0 && groups > 0);
    (first_group, first_group + groups + usize::from(rows + groups > 0))
}

/// Column widths and the tab stops that right-align them.
struct Table {
    columns: Columns,
    tabs: Retained<NSMutableParagraphStyle>,
}

impl Table {
    fn new() -> Self {
        Self { columns: Columns::default(), tabs: NSMutableParagraphStyle::new() }
    }

    /// Widens the columns to `rows`; true if any did (the rows need
    /// restyling with the new stops).
    fn fit<'a>(&mut self, rows: impl Iterator<Item = &'a Row>, font: &NSFont) -> bool {
        let mut columns = self.columns;
        for row in rows {
            columns = columns.fit(row, font);
        }
        if columns == self.columns {
            return false;
        }
        self.columns = columns;
        self.tabs = tab_stops(columns, font.pointSize());
        true
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Columns {
    label: f64,
    price: f64,
    change: f64,
}

/// Hides the Dock icon until a window opens. An app whose Info.plist says
/// `LSUIElement` starts as an accessory, and the system answers `false` to
/// setting the policy a process already has, so the policy it ends up with is
/// what counts, not the answer.
fn become_accessory(mtm: MainThreadMarker) -> Result<()> {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    if app.activationPolicy() != NSApplicationActivationPolicy::Accessory {
        return Err("cannot set accessory activation policy".into());
    }
    Ok(())
}

/// Creates the status item and hides the Dock icon until a window opens.
/// Must run on the main thread.
pub fn create(app: &App) -> Result<()> {
    let mtm = MainThreadMarker::new().expect("tray is created on the main thread");
    become_accessory(mtm)?;
    let icon = template_icon()?;
    let tray = TrayIconBuilder::new()
        .with_icon(icon.clone())
        .with_icon_as_template(true)
        .with_tooltip("Candlewick")
        .with_menu_on_left_click(true)
        .build()?;

    let menu_font_size = NSFont::menuFontOfSize(0.0).pointSize();
    // SAFETY: reading an immutable AppKit constant.
    let regular = unsafe { NSFontWeightRegular };
    let status_item = tray.ns_status_item().inspect(|item| use_tabular_digits(item));
    UI.set(Some(Ui {
        tray,
        icon,
        menu: None,
        submenu: None,
        synced_menu: None,
        synced_groups: Vec::new(),
        status_item,
        fonts: Fonts {
            row: NSFont::monospacedDigitSystemFontOfSize_weight(menu_font_size, regular),
            caption: NSFont::menuFontOfSize(NSFont::smallSystemFontSize()),
        },
        layout: None,
        columns: Table::new(),
        sub_columns: Table::new(),
        synced_columns: Table::new(),
        scheme: ColorScheme::default(),
        holdings: None,
        rows: Vec::new(),
        synced: None,
        caption: None,
        ticker: None,
    }));
    APP.set(Some(app.clone()));
    render(app);
    Ok(())
}

/// Queues a render on the main thread; false if the event loop is gone.
pub fn schedule_render(app: &App) -> bool {
    let handle = app.clone();
    app.on_main(move || render(&handle))
}

/// Removes the status item on the main thread.
pub fn shutdown() {
    APP.set(None);
    UI.set(None);
}

fn render(app: &App) {
    let view = bar::view(app);
    UI.with_borrow_mut(|ui| {
        if let Some(ui) = ui
            && let Err(e) = ui.apply(view)
        {
            log::error!("tray update failed: {e}");
        }
    });
}

impl Ui {
    fn apply(&mut self, view: View) -> Result<()> {
        let mtm = MainThreadMarker::new().expect("tray renders on the main thread");
        let layout = Layout {
            watchlist: view.watchlist,
            update: view.update,
            holdings: view.holdings.as_ref().map(Holdings::shape),
            synced: view.synced.as_ref().map(SyncedMenu::shape),
            locale: view.locale,
        };
        if self.layout.as_ref() != Some(&layout) {
            log::debug!("menu rebuilt for {} instruments", layout.watchlist.len());
            let menu = build_menu(&layout, view.holdings.as_ref())?;
            // SAFETY: muda returns its live NSMenu on macOS. Retain it on
            // the main thread before transferring the menu to tray-icon.
            self.menu = unsafe { Retained::retain(menu.ns_menu().cast::<NSMenu>()) };
            self.submenu = match &view.holdings {
                Some(holdings) => {
                    let submenu =
                        self.menu.as_ref().and_then(|m| m.itemAtIndex(0)).and_then(|i| i.submenu());
                    if let Some(submenu) = &submenu {
                        add_headers(submenu, holdings, mtm);
                    }
                    submenu
                }
                None => None,
            };
            self.synced_menu = match layout.synced {
                Some(_) => self
                    .menu
                    .as_ref()
                    .and_then(|m| m.itemAtIndex(layout.synced_row()))
                    .and_then(|i| i.submenu()),
                None => None,
            };
            self.synced_groups = match (&layout.synced, &self.synced_menu) {
                (Some((rows, groups)), Some(submenu)) => {
                    let (first, _) = synced_slots(rows.len(), groups.len());
                    (first..first + groups.len())
                        .filter_map(|index| submenu.itemAtIndex(index as isize)?.submenu())
                        .collect()
                }
                _ => Vec::new(),
            };
            self.tray.set_menu(Some(Box::new(menu)));
            self.layout = Some(layout);
            self.columns = Table::new();
            self.sub_columns = Table::new();
            self.synced_columns = Table::new();
            self.holdings = None;
            self.rows.clear();
            self.synced = None;
            self.caption = None;
        }
        let menu = self.menu.clone().expect("the tray menu has been built");
        let layout = self.layout.clone().expect("the tray menu has been built");

        let scheme_changed = self.scheme != view.scheme;
        self.scheme = view.scheme;

        // The dropdown's rows: the total, then the watchlist's.
        let total_changed =
            view.holdings.as_ref().map(|h| &h.total) != self.holdings.as_ref().map(|h| &h.total);
        let changed_rows = view
            .rows
            .iter()
            .enumerate()
            .filter(|(index, row)| self.rows.get(*index) != Some(row))
            .map(|(_, row)| row);
        let widened = self.columns.fit(
            view.holdings.iter().filter(|_| total_changed).map(|h| &h.total).chain(changed_rows),
            &self.fonts.row,
        );
        let restyle_all = scheme_changed || widened;
        if let Some(holdings) = &view.holdings
            && (restyle_all || total_changed)
            && let Some(item) = menu.itemAtIndex(0)
        {
            item.setAttributedTitle(Some(&styled_row(
                &holdings.total,
                &self.fonts.row,
                &self.columns.tabs,
                self.scheme,
            )));
        }
        for (index, row) in view.rows.iter().enumerate() {
            if !restyle_all && self.rows.get(index) == Some(row) {
                continue;
            }
            if let Some(item) = menu.itemAtIndex(layout.row(index)) {
                log::trace!("row {index}: {row:?}");
                item.setAttributedTitle(Some(&styled_row(
                    row,
                    &self.fonts.row,
                    &self.columns.tabs,
                    self.scheme,
                )));
            }
        }
        self.rows = view.rows;

        // The holdings submenu, slot by slot. The layout matched, so the
        // applied holdings (if any) have the same slots.
        if let (Some(holdings), Some(submenu)) = (&view.holdings, &self.submenu) {
            let slots = holdings.slots();
            let applied: Vec<Option<Slot>> = match &self.holdings {
                Some(applied) => applied.slots().into_iter().map(Some).collect(),
                None => vec![None; slots.len()],
            };
            let changed: Vec<bool> = slots
                .iter()
                .zip(&applied)
                .map(|(slot, before)| Some(slot) != before.as_ref())
                .collect();
            let widened = self.sub_columns.fit(
                slots.iter().zip(&changed).filter_map(|(slot, changed)| match slot {
                    Slot::Row(row) if *changed => Some(*row),
                    _ => None,
                }),
                &self.fonts.row,
            );
            let restyle_sub = scheme_changed || widened;
            for (index, (slot, changed)) in slots.iter().zip(changed).enumerate() {
                let index = index as isize;
                match slot {
                    Slot::Row(row) if restyle_sub || changed => {
                        if let Some(item) = submenu.itemAtIndex(index) {
                            item.setAttributedTitle(Some(&styled_row(
                                row,
                                &self.fonts.row,
                                &self.sub_columns.tabs,
                                self.scheme,
                            )));
                        }
                    }
                    Slot::Caption(text) if changed => {
                        set_caption(submenu, index, text, &self.fonts.caption);
                    }
                    _ => {}
                }
            }
        }
        self.holdings = view.holdings;

        // The synced watchlist's submenu: its rows and its groups', one
        // table for all, then its caption. The layout matched, so the applied
        // rows (if any) are the same ones.
        if let (Some(synced), Some(submenu)) = (&view.synced, &self.synced_menu) {
            let applied = self.synced.as_ref();
            // Each row with its menu, its index there, and as last applied.
            let mut slots: Vec<(&NSMenu, usize, &Row, Option<&Row>)> = synced
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    (&**submenu, index, row, applied.and_then(|a| a.rows.get(index)))
                })
                .collect();
            for ((group, menu), number) in synced.groups.iter().zip(&self.synced_groups).zip(0..) {
                let before = applied.and_then(|a| a.groups.get(number));
                slots.extend(group.rows.iter().enumerate().map(|(index, row)| {
                    (&**menu, index, row, before.and_then(|b| b.rows.get(index)))
                }));
            }
            let widened = self.synced_columns.fit(
                slots.iter().filter(|(.., row, before)| Some(*row) != *before).map(|s| s.2),
                &self.fonts.row,
            );
            let restyle = scheme_changed || widened;
            for (menu, index, row, before) in slots {
                if (restyle || Some(row) != before)
                    && let Some(item) = menu.itemAtIndex(index as isize)
                {
                    item.setAttributedTitle(Some(&styled_row(
                        row,
                        &self.fonts.row,
                        &self.synced_columns.tabs,
                        self.scheme,
                    )));
                }
            }
            if applied.map(|a| &a.caption) != Some(&synced.caption) {
                let (_, at) = synced_slots(synced.rows.len(), synced.groups.len());
                set_caption(submenu, at as isize, &synced.caption, &self.fonts.caption);
            }
        }
        self.synced = view.synced;

        let count = layout.watchlist.len();
        if count > 0 && self.caption.as_ref() != Some(&view.caption) {
            log::debug!("caption: {:?}", view.caption);
            set_caption(&menu, layout.row(count), &view.caption, &self.fonts.caption);
            self.caption = Some(view.caption);
        }

        // The drawn block also carries the trend colors.
        let redraw = scheme_changed && view.ticker.as_ref().is_some_and(|t| t.two_rows);
        if redraw || self.ticker.as_ref() != Some(&view.ticker) {
            self.show(view.ticker.as_ref(), mtm)?;
            self.ticker = Some(view.ticker);
        }
        Ok(())
    }

    fn show(&self, ticker: Option<&Ticker>, mtm: MainThreadMarker) -> Result<()> {
        match ticker {
            None => {
                self.tray.set_title(Some(""));
                self.tray.set_icon_with_as_template(Some(self.icon.clone()), true)?;
            }
            Some(ticker) if ticker.two_rows => {
                log::trace!("ticker: {ticker:?}");
                if let Some(button) = self.status_item.as_ref().and_then(|item| item.button(mtm)) {
                    button.setImage(Some(&ticker::image(ticker, self.scheme)));
                }
                // After the image: the title setter also fits the click target
                // to the button, whose width the image just changed.
                self.tray.set_title(Some(""));
            }
            Some(ticker) => {
                log::trace!("ticker: {ticker:?}");
                // Coming from the icon or the drawn block: clear the image
                // (the icon setter clears whatever the button holds).
                let was_text = matches!(&self.ticker, Some(Some(shown)) if !shown.two_rows);
                if !was_text {
                    self.tray.set_icon(None)?;
                }
                self.tray.set_title(Some(&ticker.line()));
            }
        }
        Ok(())
    }
}

/// `BTC/USDT ⇥ 84,002.01 ⇥ −0.24%` with right-aligned tab stops; a signed
/// value and the change take their trend colors.
fn styled_row(
    row: &Row,
    font: &NSFont,
    tabs: &NSMutableParagraphStyle,
    scheme: ColorScheme,
) -> Retained<NSMutableAttributedString> {
    let (value, value_direction) = &row.value;
    let mut text = format!("{}{}\t{value}", row.name, row.detail);
    let value_at = utf16_len(&text) - utf16_len(value);
    let mut session_at = None;
    if let Some((change, _)) = &row.change {
        text.push('\t');
        if let Some(session) = row.session {
            session_at = Some(utf16_len(&text));
            text.push_str(session);
            text.push(' ');
        }
        text.push_str(change);
    }
    let string = attributed(&text, font);
    let color = |at: usize, len: usize, color: &NSColor| {
        // SAFETY: NSColor for the foreground color key.
        unsafe {
            string.addAttribute_value_range(
                NSForegroundColorAttributeName,
                color,
                NSRange::new(at, len),
            );
        }
    };
    color(utf16_len(&row.name), utf16_len(&row.detail), &NSColor::secondaryLabelColor());
    if let (Some(at), Some(session)) = (session_at, row.session) {
        color(at, utf16_len(session), &NSColor::secondaryLabelColor());
    }
    // SAFETY: an NSParagraphStyle for the paragraph style key.
    unsafe {
        string.addAttribute_value_range(
            NSParagraphStyleAttributeName,
            tabs,
            NSRange::new(0, utf16_len(&text)),
        );
    }
    if let Some(trend) = ticker::trend_color(*value_direction, scheme) {
        color(value_at, utf16_len(value), &trend);
    }
    if let Some((change, direction)) = &row.change
        && let Some(trend) = ticker::trend_color(*direction, scheme)
    {
        let len = utf16_len(change);
        color(utf16_len(&text) - len, len, &trend);
    }
    string
}

impl Columns {
    fn fit(self, row: &Row, font: &NSFont) -> Self {
        let change = row.change.as_ref().map_or(0.0, |(change, _)| {
            let session = row.session.map(|s| format!("{s} ")).unwrap_or_default();
            text_width(&format!("{session}{change}"), font)
        });
        Self {
            label: self.label.max(text_width(&format!("{}{}", row.name, row.detail), font)),
            price: self.price.max(text_width(&row.value.0, font)),
            change: self.change.max(change),
        }
    }
}

/// Tabular digits keep the status item from changing width every tick.
fn use_tabular_digits(item: &NSStatusItem) {
    let Some(button) = MainThreadMarker::new().and_then(|mtm| item.button(mtm)) else {
        return;
    };
    let size = NSFont::menuBarFontOfSize(0.0).pointSize();
    // SAFETY: reading an immutable AppKit constant.
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular });
    button.setFont(Some(&font));
}

/// Right-aligned stops at the end of the price and change columns.
fn tab_stops(columns: Columns, font_size: f64) -> Retained<NSMutableParagraphStyle> {
    let price_end = columns.label + font_size * 2.0 + columns.price;
    let change_end = price_end + font_size * 1.2 + columns.change;
    let stops: Vec<Retained<NSTextTab>> = [price_end, change_end]
        .into_iter()
        .map(|location| {
            // SAFETY: an empty options dictionary is valid.
            unsafe {
                NSTextTab::initWithTextAlignment_location_options(
                    NSTextTab::alloc(),
                    NSTextAlignment::Right,
                    location.ceil(),
                    &NSDictionary::new(),
                )
            }
        })
        .collect();
    let style = NSMutableParagraphStyle::new();
    style.setTabStops(Some(&NSArray::from_retained_slice(&stops)));
    style
}

/// A small dimmed line, shown only when there is text (under the watchlist
/// rows while a feed is not live; at the end of the holdings submenu);
/// hidden items take no space.
fn set_caption(menu: &NSMenu, index: isize, text: &str, font: &NSFont) {
    let Some(item) = menu.itemAtIndex(index) else {
        return;
    };
    item.setHidden(text.is_empty());
    if text.is_empty() {
        return;
    }
    let string = attributed(text, font);
    // SAFETY: NSColor for the foreground color key.
    unsafe {
        string.addAttribute_value_range(
            NSForegroundColorAttributeName,
            &NSColor::secondaryLabelColor(),
            NSRange::new(0, utf16_len(text)),
        );
    }
    item.setAttributedTitle(Some(&string));
}

fn attributed(text: &str, font: &NSFont) -> Retained<NSMutableAttributedString> {
    let string = NSMutableAttributedString::initWithString(
        NSMutableAttributedString::alloc(),
        &NSString::from_str(text),
    );
    // SAFETY: NSFont for the font key.
    unsafe {
        string.addAttribute_value_range(
            NSFontAttributeName,
            font,
            NSRange::new(0, utf16_len(text)),
        );
    }
    string
}

fn text_width(text: &str, font: &NSFont) -> f64 {
    attributed(text, font).size().width
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn build_menu(layout: &Layout, holdings: Option<&Holdings>) -> Result<Menu> {
    let Layout { watchlist, update, synced, .. } = layout;
    let menu = Menu::new();
    if let Some(holdings) = holdings {
        // The row and its submenu's rows are styled by `apply`; the section
        // headers are AppKit's own, added by `add_headers`.
        let items: Vec<Box<dyn IsMenuItem>> = holdings
            .slots()
            .into_iter()
            .filter_map(|slot| -> Option<Box<dyn IsMenuItem>> {
                Some(match slot {
                    Slot::Open => Box::new(MenuItem::with_id(
                        ID_HOLDINGS,
                        t!("tray.viewHoldings"),
                        true,
                        None,
                    )),
                    Slot::Separator => Box::new(PredefinedMenuItem::separator()),
                    Slot::Header(_) => return None,
                    Slot::Caption(_) => {
                        Box::new(MenuItem::with_id("holdings-caption", "", false, None))
                    }
                    Slot::Row(_) => Box::new(MenuItem::with_id(ID_HOLDINGS_ROW, "", true, None)),
                })
            })
            .collect();
        let refs: Vec<&dyn IsMenuItem> = items.iter().map(|item| item.as_ref()).collect();
        let title = t!("common.holdings.total");
        menu.append(&Submenu::with_id_and_items("holdings-menu", title, true, &refs)?)?;
        menu.append(&PredefinedMenuItem::separator())?;
    }
    if watchlist.is_empty() {
        menu.append(&MenuItem::with_id(ID_EMPTY, t!("tray.emptyWatchlist"), true, None))?;
    } else {
        for instrument in watchlist {
            let id = format!("{INSTRUMENT_PREFIX}{}", instrument.id());
            menu.append(&MenuItem::with_id(id, instrument.pair_label(), true, None))?;
        }
        // Status caption, styled and shown/hidden natively by `set_caption`.
        menu.append(&MenuItem::with_id("status", "", false, None))?;
    }
    if let Some((ids, groups)) = synced {
        // Rows and caption styled by `apply`, laid out as `synced_slots` says.
        let row = |id: &String| -> Box<dyn IsMenuItem> {
            Box::new(MenuItem::with_id(format!("{SYNCED_PREFIX}{id}"), "", true, None))
        };
        let mut items: Vec<Box<dyn IsMenuItem>> = ids.iter().map(row).collect();
        if !ids.is_empty() && !groups.is_empty() {
            items.push(Box::new(PredefinedMenuItem::separator()));
        }
        for (name, ids) in groups {
            let rows: Vec<Box<dyn IsMenuItem>> = ids.iter().map(row).collect();
            let refs: Vec<&dyn IsMenuItem> = rows.iter().map(|item| item.as_ref()).collect();
            items.push(Box::new(Submenu::with_items(name, true, &refs)?));
        }
        if !ids.is_empty() || !groups.is_empty() {
            items.push(Box::new(PredefinedMenuItem::separator()));
        }
        items.push(Box::new(MenuItem::with_id("synced-caption", "", false, None)));
        let refs: Vec<&dyn IsMenuItem> = items.iter().map(|item| item.as_ref()).collect();
        let title = t!("tray.thsWatchlist");
        menu.append(&Submenu::with_id_and_items("synced-menu", title, true, &refs)?)?;
    }
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id(ID_SEARCH, t!("tray.search"), true, None))?;
    if let Some(version) = update {
        let title = t!("tray.update", version = version);
        menu.append(&MenuItem::with_id(ID_UPDATE, title, true, None))?;
    } else {
        menu.append(&MenuItem::with_id(ID_CHECK_UPDATE, t!("tray.checkUpdate"), true, None))?;
    }
    // No key equivalents: AppKit reserves a shortcut column on every row, which
    // would leave a wide empty band to the right of the prices.
    menu.append(&MenuItem::with_id(ID_SETTINGS, t!("tray.settings"), true, None))?;
    menu.append(&MenuItem::with_id(ID_QUIT, t!("tray.quit"), true, None))?;
    Ok(menu)
}

/// Inserts the section headers (Accounts, Assets, Positions) where the
/// slots put them, in order, so every slot ends up at its index.
fn add_headers(submenu: &NSMenu, holdings: &Holdings, mtm: MainThreadMarker) {
    for (index, slot) in holdings.slots().into_iter().enumerate() {
        if let Slot::Header(section) = slot {
            let title = NSString::from_str(section.title());
            let header = NSMenuItem::sectionHeaderWithTitle(&title, mtm);
            submenu.insertItem_atIndex(&header, index as isize);
        }
    }
}

fn on_menu_event(app: &App, event: MenuEvent) {
    let action = match event.id().as_ref() {
        ID_HOLDINGS | ID_HOLDINGS_ROW => Action::Holdings,
        ID_SETTINGS => Action::Settings,
        ID_SEARCH | ID_EMPTY => Action::Search,
        ID_UPDATE => Action::Update,
        ID_CHECK_UPDATE => Action::CheckUpdate,
        ID_QUIT => Action::Quit,
        id => match id.strip_prefix(INSTRUMENT_PREFIX).or_else(|| id.strip_prefix(SYNCED_PREFIX)) {
            Some(instrument) => Action::Chart(instrument.to_owned()),
            None => return,
        },
    };
    bar::perform(app, action);
}

#[cfg(feature = "test-support")]
#[path = "bar_tests.rs"]
pub(crate) mod tests;
