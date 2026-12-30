//! Only the icons Candlewick and its Kit components display. The Lucide
//! license is in `assets/icons/LICENSE-LUCIDE`.

macro_rules! icons {
    ($($name:ident),* $(,)?) => {
        gpui_kit::assets::icon_assets!(pub Assets, [$($name),*]);

        #[cfg(test)]
        const ICONS: &[(&str, gpui_kit::assets::IconName)] = &[
            $((stringify!($name), gpui_kit::assets::IconName::$name)),*
        ];
    };
}

icons! {
    // Named by the chart view.
    ChartCandlestick,
    ChartNoAxesColumn,
    ChartLine,
    ChartNoAxesGantt,
    ChevronsUpDown,
    Eraser,
    ExternalLink,
    Link,
    Minus,
    MousePointer2,
    Ruler,
    Sigma,
    TrendingUp,
    Undo2,
    Redo2,

    // Named by the workspace: its title bar, sidebar, menus and alerts.
    AppWindow,
    ArrowLeft,
    ArrowRight,
    ArrowUpRight,
    Keyboard,
    Layers,
    ChartNoAxesCombined,
    RefreshCw,
    RotateCcw,
    Crosshair,
    RotateCcwClock,
    Clock,
    CalendarClock,
    SunMoon,
    Orbit,
    PictureInPicture2,
    UnfoldHorizontal,
    Bell,
    BellPlus,
    BellRing,
    Copy,
    PanelLeft,
    Pencil,
    Pin,
    PinOff,
    Settings,
    Star,
    StarFill,
    Wallet,

    // Drawn by GPUI Kit components the windows use: the select, text inputs,
    // title bar controls, alerts, buttons and spinner, plus the searchable
    // list and menu rows inside them.
    Asterisk,
    CaseSensitive,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    CircleCheck,
    CircleX,
    Close,
    Eye,
    EyeOff,
    Inbox,
    Info,
    Loader,
    Plus,
    Replace,
    Search,
    TriangleAlert,
    WindowClose,
    WindowMaximize,
    WindowMinimize,
    WindowRestore,
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    };

    use super::*;
    use gpui_kit::AssetSource as _;

    #[test]
    fn selected_icons_are_unique_and_loadable() {
        let paths = Assets.list("icons/").unwrap();
        let expected: BTreeSet<_> = ICONS.iter().map(|(_, icon)| icon.path()).collect();
        assert_eq!(expected.len(), ICONS.len());
        assert_eq!(paths.len(), expected.len());
        assert_eq!(paths.into_iter().collect::<BTreeSet<_>>(), expected);
        for path in expected {
            assert!(!Assets.load(&path).unwrap().unwrap().is_empty(), "{path}");
        }
    }

    #[test]
    fn icons_named_in_source_are_embedded() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        for dir in ["src", "tests"] {
            collect(&root.join(dir), &mut files);
        }
        let mut missing = Vec::new();
        for file in files {
            let source = fs::read_to_string(&file).expect("source file");
            for name in icon_names(&source) {
                if !ICONS.iter().any(|(embedded, _)| *embedded == name) {
                    missing.push(format!("{}: IconName::{name}", file.display()));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "icons missing from the selection in src/ui/assets.rs:\n{}",
            missing.join("\n")
        );
    }

    fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                collect(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }

    fn icon_names(source: &str) -> BTreeSet<&str> {
        const PREFIX: &str = "IconName::";
        let mut names = BTreeSet::new();
        let mut rest = source;
        while let Some(index) = rest.find(PREFIX) {
            rest = &rest[index + PREFIX.len()..];
            let len =
                rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            if len > 0 {
                names.insert(&rest[..len]);
            }
        }
        names
    }
}
