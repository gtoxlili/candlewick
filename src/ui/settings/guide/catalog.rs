//! Logical keys make the same reference readable forwards by page and
//! backwards by key. Names are localized when the reference is opened.
use super::*;

pub(super) struct Section {
    pub tab: usize,
    pub name: &'static str,
    pub rows: Vec<(Binding, &'static str)>,
}

#[derive(Clone, Copy)]
pub(super) enum Binding {
    Press(&'static str),
    Hold(&'static str),
    Gesture(&'static str),
    Digits,
}
impl Binding {
    pub fn caption(self) -> String {
        match self {
            Self::Press(sequence) => {
                sequence.split_ascii_whitespace().map(cap).collect::<Vec<_>>().join("   ")
            }
            Self::Hold(k) => format!("{}  {}", t!("guide.press"), cap(k)),
            Self::Gesture(label) => label.to_owned(),
            Self::Digits => format!("{} … 9", cap(primary!("1"))),
        }
    }
    pub fn find(self, name: &str) -> Option<&'static str> {
        match self {
            Self::Press(keys) | Self::Hold(keys) => keys
                .split_ascii_whitespace()
                .filter_map(|code| code.rsplit('-').next())
                .find(|v| *v == name),
            Self::Digits => {
                ["1", "2", "3", "4", "5", "6", "7", "8", "9"].into_iter().find(|v| *v == name)
            }
            Self::Gesture(_) => None,
        }
    }
    pub fn single(self) -> Option<&'static str> {
        match self {
            Self::Press(code) | Self::Hold(code) if !code.contains(' ') => code.rsplit('-').next(),
            _ => None,
        }
    }
}

pub(super) fn sections() -> Vec<Section> {
    use Binding::*;
    vec![
        Section {
            tab: 0,
            name: t!("guide.workspace"),
            rows: vec![
                (Press("/"), t!("guide.map")),
                (Press(primary!("/")), t!("guide.title")),
                (Press(primary!("k")), t!("workspace.search")),
                (Press(primary!("n")), t!("workspace.openInNewWindow")),
                (Press(crate::platform::window::TOGGLE_SIDEBAR), t!("guide.sidebar")),
                (
                    Press(if cfg!(target_os = "macos") { "cmd-[ cmd-]" } else { "ctrl-[ ctrl-]" }),
                    t!("guide.history"),
                ),
                (Digits, t!("guide.jump")),
                (Press("alt-up alt-down"), t!("guide.move")),
                (Press(primary!("shift-r")), t!("recap.title")),
                (Press(primary!("shift-c")), t!("study.title")),
                (Press(primary!("shift-m")), t!("watch.market")),
                (Press(primary!("0")), t!("workspace.holdings")),
                (Press(primary!("shift-a")), t!("watch.alarm")),
            ],
        },
        Section {
            tab: 0,
            name: t!("workspace.search"),
            rows: vec![
                (Press("up down"), t!("guide.select")),
                (Press("enter"), t!("guide.enter")),
                (Press(primary!("enter")), t!("workspace.openInNewWindow")),
                (Press("alt-enter"), t!("workspace.addToWatchlist")),
            ],
        },
        Section {
            tab: 1,
            name: t!("guide.bar"),
            rows: vec![
                (Press("/"), t!("guide.map")),
                (Press("up down"), t!("guide.select")),
                (Press("enter"), t!("guide.enter")),
                (Press("d"), t!("guide.rewind")),
                (Press("w"), t!("rack.pull")),
                (Press("i"), t!("dial.title")),
                (Press("z"), t!("minute.pull")),
                (Press("a"), t!("aim.open")),
                (Press("b"), t!("guide.quickMove")),
                (Press("left right"), t!("guide.since")),
                (Press("left right"), t!("guide.pin")),
                (Press("r"), t!("recap.title")),
                (Press("p"), t!("guide.wallet")),
                (Press("f"), t!("guide.desktop")),
                (Press("t"), t!("hours.title")),
                (Hold("v"), t!("map.peek")),
                (Gesture(t!("guide.drag")), t!("watch.rotate")),
            ],
        },
        Section {
            tab: 1,
            name: t!("rack.title"),
            rows: vec![
                (Gesture(t!("guide.drag")), t!("rack.choose")),
                (Press("left right"), t!("map.choose")),
                (Press("up down"), t!("map.step")),
                (Press("r"), t!("scan.update")),
                (Press("enter"), t!("rack.use")),
                (Press("w"), t!("map.back")),
            ],
        },
        Section {
            tab: 1,
            name: t!("dial.title"),
            rows: vec![
                (Press("left right"), t!("map.step")),
                (Press("up down"), t!("map.choose")),
                (Press("h l"), t!("minute.maxMin")),
                (Press("[ ]"), t!("minute.zoom")),
                (Press("space"), t!("minute.all")),
                (Press("r"), t!("scan.update")),
                (Press("g"), t!("dial.pin")),
                (Press("enter"), t!("map.openChart")),
                (Press("i"), t!("map.back")),
            ],
        },
        Section {
            tab: 1,
            name: t!("monitor.create"),
            rows: vec![
                (Gesture(t!("guide.drag")), t!("aim.drag")),
                (Press("up down"), t!("aim.steps")),
                (Press("shift-up shift-down"), t!("aim.fine")),
                (Press("[ ]"), t!("aim.radius")),
                (Press("r"), t!("aim.reset")),
                (Press("h l"), t!("aim.extremes")),
                (Press("e"), t!("aim.focus")),
                (Press("enter"), t!("monitor.create")),
                (Press("a"), t!("map.back")),
            ],
        },
        Section {
            tab: 1,
            name: t!("guide.quickBook"),
            rows: vec![
                (Press("up down enter"), t!("guide.trace")),
                (Hold("space"), t!("guide.unfold")),
                (Press("r"), t!("changes.title")),
                (Press("p"), t!("map.back")),
            ],
        },
        Section {
            tab: 1,
            name: t!("minute.title"),
            rows: vec![
                (Press("left right"), t!("minute.step")),
                (Press("h l"), t!("minute.maxMin")),
                (Press("c"), t!("minute.sharedHint")),
                (Press("[ ]"), t!("minute.zoom")),
                (Press("space"), t!("minute.all")),
                (Press("r"), t!("map.refresh")),
                (Press("enter"), t!("minute.hold")),
                (Press("z"), t!("map.back")),
            ],
        },
        Section {
            tab: 1,
            name: t!("map.past"),
            rows: vec![
                (Press("[ ]"), t!("map.bars")),
                (Hold("space"), t!("guide.reverse")),
                (Gesture(t!("guide.drag")), t!("guide.historySpan")),
                (Press("left right"), t!("map.start")),
                (Press("shift-left shift-right"), t!("map.end")),
                (Press("h l"), t!("guide.maxClose")),
                (Press("r"), t!("map.refresh")),
                (Press("enter"), t!("map.openChart")),
                (Press("d"), t!("map.back")),
            ],
        },
        Section {
            tab: 1,
            name: t!("guide.float"),
            rows: vec![
                (Gesture(t!("guide.shiftPoint")), t!("guide.compareClock")),
                (Press("left right"), t!("map.step")),
                (Press("h l"), t!("guide.highLow")),
                (Press("r"), t!("guide.rebase")),
                (Press("enter"), t!("map.openChart")),
                (Press("escape"), t!("guide.dismiss")),
            ],
        },
        Section {
            tab: 2,
            name: t!("study.title"),
            rows: vec![
                (Gesture(t!("guide.shiftClick")), t!("guide.compareSide")),
                (Press(primary!("j")), t!("guide.stage")),
                (Press(primary!("shift-enter")), t!("guide.launch")),
                (Hold("space"), t!("guide.flat")),
                (Press("left right enter"), t!("guide.zero")),
                (Press("t"), t!("guide.shared")),
                (Press("escape"), t!("guide.revert")),
            ],
        },
        Section {
            tab: 2,
            name: t!("chart.ruler.title"),
            rows: vec![
                (Gesture(t!("guide.shiftPoint")), t!("guide.sameBar")),
                (Gesture(t!("map.shiftDrag")), t!("guide.shiftSpan")),
                (Gesture(t!("map.click")), t!("chart.ruler.focus")),
                (Press("g"), t!("bookmark.link")),
                (Press("escape"), t!("guide.clearLink")),
            ],
        },
        Section {
            tab: 3,
            name: t!("guide.chart"),
            rows: vec![
                (Hold("space"), t!("guide.distribution")),
                (Press("up down"), t!("guide.inspect")),
                (Press("v"), t!("chart.turnover.title")),
                (Press("l"), t!("chart.calibration.log")),
                (Press("0"), t!("chart.calibration.start")),
                (Press("q"), t!("chart.activity.switch")),
                (Press("j"), t!("chart.activity.pin")),
                (Press("[ ]"), t!("chart.activity.step")),
                (Press("p"), t!("holdings.manual.here")),
                (Press("w"), t!("chart.horizon.title")),
                (Press("x"), t!("chart.sheet.title")),
                (Press("z"), t!("chart.exposure.title")),
                (Press("t"), t!("guide.dates")),
                (Press("s"), t!("guide.sessions")),
                (Press("s"), t!("gold.title")),
                (Gesture(t!("guide.rightClick")), t!("guide.alarm")),
                (Gesture(t!("map.dragUp")), t!("guide.depth")),
                (Gesture(t!("map.dragLeft")), t!("guide.quantity")),
                (Press("r"), t!("guide.retry")),
            ],
        },
        Section {
            tab: 3,
            name: t!("chart.horizon.title"),
            rows: vec![
                (Press("a b"), t!("chart.horizon.pivot")),
                (Press("d"), t!("chart.horizon.along")),
                (Press("left right"), t!("chart.horizon.moveBy")),
                (Press("up down"), t!("chart.horizon.resize")),
                (Press("h l"), t!("chart.horizon.seek")),
                (Hold("space"), t!("chart.horizon.flat")),
                (Press("g"), t!("chart.horizon.link")),
                (Press("w"), t!("map.backChart")),
            ],
        },
        Section {
            tab: 3,
            name: t!("guide.drawing"),
            rows: vec![
                (Press("alt-v"), t!("chart.tool.cursor")),
                (Press("alt-h"), t!("chart.tool.level")),
                (Press("alt-t"), t!("chart.tool.trend")),
                (Press("alt-f"), t!("chart.tool.fib")),
                (Press("alt-m"), t!("chart.tool.measure")),
                (Hold("alt"), t!("guide.unsnap")),
                (Press(primary!("z")), t!("appMenu.undo")),
                (Press(primary!("shift-z")), t!("appMenu.redo")),
                (Press("backspace"), t!("guide.erase")),
            ],
        },
        Section {
            tab: 3,
            name: t!("chart.turnover.title"),
            rows: vec![
                (Gesture(t!("guide.drag")), t!("guide.cashDrag")),
                (Hold("space"), t!("chart.turnover.equal")),
                (Press("h"), t!("chart.turnover.shortest")),
                (Press("["), t!("guide.cashQuarter")),
                (Press("]"), t!("guide.cashThree")),
                (Press("m"), t!("map.largest")),
                (Press("left right"), t!("map.move")),
                (Press("shift-left shift-right"), t!("map.extend")),
                (Press("enter"), t!("guide.cashZoom")),
                (Press("g"), t!("map.locate")),
                (Press("v"), t!("map.backChart")),
            ],
        },
        Section {
            tab: 3,
            name: t!("gold.title"),
            rows: vec![
                (Hold("space"), t!("guide.minutes")),
                (Press("t"), t!("guide.sync")),
                (Press("h l"), t!("guide.goldExtrema")),
                (Press("m"), t!("map.largest")),
                (Press("up down"), t!("map.time")),
                (Press("left right"), t!("map.minuteTrade")),
                (Press("enter"), t!("guide.oneDay")),
                (Press("r"), t!("trial.refresh")),
                (Press("s"), t!("map.backChart")),
            ],
        },
        Section {
            tab: 4,
            name: t!("workspace.holdings"),
            rows: vec![
                (Press(primary!("0")), t!("workspace.holdings")),
                (Hold("space"), t!("guide.unfold")),
                (Press("up down enter"), t!("guide.trace")),
                (Press("r"), t!("changes.title")),
                (Press("s"), t!("trial.title")),
            ],
        },
        Section {
            tab: 4,
            name: t!("changes.title"),
            rows: vec![
                (Press("r"), t!("map.updateEnd")),
                (Press("[ ]"), t!("guide.earlierValue")),
                (Press("left right up down"), t!("guide.attribution")),
                (Hold("space"), t!("map.flat")),
            ],
        },
        Section {
            tab: 4,
            name: t!("trial.title"),
            rows: vec![
                (Press("left right"), t!("trial.input")),
                (Press("shift-left shift-right"), t!("map.smallMove")),
                (Press("[ ]"), t!("map.extent")),
                (Press("m"), t!("map.mirror")),
                (Press("0"), t!("map.reset")),
                (Press("up down enter"), t!("guide.inTrial")),
                (Press("shift-enter"), t!("map.solo")),
                (Hold("space"), t!("map.flat")),
                (Press("r"), t!("trial.refresh")),
                (Press("s"), t!("map.close")),
            ],
        },
        Section {
            tab: 5,
            name: t!("watch.market"),
            rows: vec![
                (Hold("space"), t!("guide.candles")),
                (Hold("h"), t!("map.onPeak")),
                (Hold("l"), t!("map.onFloor")),
                (Gesture(t!("guide.drag")), t!("guide.interval")),
                (Press("v"), t!("guide.since")),
                (Press("b"), t!("guide.burst")),
                (Press("x"), t!("board.title")),
                (Press("y"), t!("scan.title")),
                (Press("z"), t!("breadth.shared")),
                (Press("[ ]"), t!("breadth.step")),
                (Press("f"), t!("map.keep")),
                (Press("t"), t!("hours.title")),
                (Press("c"), t!("study.title")),
                (Press("r"), t!("recap.title")),
            ],
        },
        Section {
            tab: 5,
            name: t!("scan.title"),
            rows: vec![
                (Gesture(t!("guide.drag")), t!("scan.open")),
                (Press("up down"), t!("scan.nudge")),
                (Press("left right"), t!("map.choose")),
                (Press("0"), t!("scan.zero")),
                (Press("1"), t!("scan.nextNow")),
                (Press("2"), t!("scan.nextPast")),
                (Press("a"), t!("scan.notify")),
                (Press("r"), t!("scan.update")),
                (Press("y"), t!("map.back")),
            ],
        },
        Section {
            tab: 5,
            name: t!("recap.title"),
            rows: vec![
                (Press("[ ]"), t!("guide.earlier")),
                (Press("up down"), t!("guide.select")),
                (Press("h l"), t!("guide.highLow")),
                (Hold("space"), t!("guide.unwrap")),
            ],
        },
        Section {
            tab: 5,
            name: t!("hours.title"),
            rows: vec![
                (Gesture(t!("guide.drag")), t!("guide.clockDrag")),
                (Press("up down"), t!("map.venue")),
                (Press("left right"), t!("map.wind")),
                (Press("shift-left shift-right"), t!("map.minute")),
                (Press("[ ]"), t!("map.time")),
                (Press("z"), t!("map.zone")),
                (Press("n"), t!("map.next")),
                (Press("h"), t!("hours.special")),
                (Press("shift-h"), t!("hours.prior")),
                (Press("space"), t!("map.now")),
                (Press("0"), t!("map.restore")),
                (Press("t"), t!("map.close")),
            ],
        },
        Section {
            tab: 5,
            name: t!("watch.alarm"),
            rows: vec![
                (Press("a"), t!("map.newAlert")),
                (Gesture(t!("guide.drag")), t!("guide.reminders")),
                (Press("up down enter"), t!("guide.alertChart")),
            ],
        },
    ]
}
