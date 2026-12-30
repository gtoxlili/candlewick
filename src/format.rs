//! Number and time formatting for the bar and the windows.
//!
//! Prices, amounts and the clock read the same in every language, as trading
//! screens write them; what is said in words (compact units, durations,
//! dates) takes the language the app speaks now.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    calendar::{Civil, local},
    i18n::{self, Locale},
};

/// Decimals for a price: the pair's tick precision when known, otherwise
/// about six significant digits.
pub fn decimals(price: f64, tick_decimals: Option<u8>) -> usize {
    if let Some(d) = tick_decimals {
        return usize::from(d);
    }
    if !price.is_finite() || price <= 0.0 {
        return 2;
    }
    // A thinly traded token can be quoted below 10^-18. The chart
    // and alert step use this exponent too, even when the printed
    // mantissa fits in just six places. Keep its power of ten finite.
    let int_digits = price.log10().floor() as i32 + 1;
    (6 - int_digits).clamp(2, 307) as usize
}

/// The menu bar has little room: whole units once a price reaches 1,000.
pub fn compact_decimals(price: f64, tick_decimals: Option<u8>) -> usize {
    if price >= 1000.0 { 0 } else { decimals(price, tick_decimals) }
}

/// A single reading. For a shared axis or a run of prices, compute
/// `decimals` once for the series and pass it to `price` instead.
pub fn quote(value: f64, tick: Option<u8>) -> String {
    price(value, decimals(value, tick))
}

/// Group thousands and keep the tick digits. Move the decimal point
/// when more than twelve places include a long run of leading zeros,
/// or when even a fixed-point 18-place label would be insufficient.
pub fn price(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return "—".into();
    }
    if decimals > 18 || (decimals > 12 && value != 0. && value.abs() < 1e-7) {
        if value == 0. {
            return "0".into();
        }
        let precision = value.abs().log10().floor() as i32 + decimals.min(350) as i32;
        return if (0..=15).contains(&precision) {
            format!("{:.*e}", precision as usize, value)
        } else {
            format!("{value:e}")
        };
    }
    let raw = format!("{:.*}", decimals, value.abs());
    let (int, frac) = raw.split_once('.').unwrap_or((raw.as_str(), ""));
    let mut out = String::with_capacity(raw.len() + int.len() / 3 + 1);
    if value.is_sign_negative() && raw.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        out.push('-');
    }
    for (i, digit) in int.char_indices() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Accept the app's grouped notation. Never turn a mistyped decimal comma
/// such as "1,25" into 125. Signs and limits belong to the input field.
pub fn parse_number(text: &str) -> Option<f64> {
    let raw = text.trim();
    if raw.contains(',') {
        let whole = raw.split('.').next()?;
        let mut groups = whole.split(',');
        let first = groups.next()?;
        if !(1..=3).contains(&first.len())
            || !first.bytes().all(|d| d.is_ascii_digit())
            || groups.any(|part| part.len() != 3 || !part.bytes().all(|d| d.is_ascii_digit()))
            || raw[whole.len()..].contains(',')
        {
            return None;
        }
    }
    raw.replace(',', "").parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A user-entered alert is a comparison threshold, not a trade rounded
/// to the nearest tick. Keep the venue's usual padding and any additional
/// digits needed to represent the actual comparison value.
pub fn threshold(value: f64, tick: Option<u8>) -> String {
    let exact = value.to_string();
    let places = exact.split_once('.').map_or(0, |(_, frac)| frac.len());
    if places > 18 || tick.is_some_and(|d| d > 18) || value.abs() >= 1e18 {
        return format!("{value:e}");
    }
    price(value, decimals(value, tick).max(places))
}

/// An amount held: show subunits below 10⁻⁸, fewer places as they grow,
/// none trailing: `1.5`, `0.00012345`, `12,345.67`.
pub fn amount(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude > 0. && magnitude < 1e-8 {
        return number(value);
    }
    let decimals = if magnitude >= 1000.0 {
        2
    } else if magnitude >= 1.0 {
        4
    } else {
        8
    };
    let text = price(value, decimals);
    match text.split_once('.') {
        Some((int, frac)) => {
            let frac = frac.trim_end_matches('0');
            if frac.is_empty() { int.to_owned() } else { format!("{int}.{frac}") }
        }
        None => text,
    }
}

/// Up to twelve significant digits, keeping tiny positive quotes visible.
pub fn number(x: f64) -> String {
    if x == 0. || !x.is_finite() {
        return amount(x);
    }
    let places = (11. - x.abs().log10().floor()).max(0.) as usize;
    if places > 18 || x.abs() >= 1e15 {
        let mut mantissa = format!("{x:.11e}");
        if let Some(at) = mantissa.find('e') {
            let end = mantissa[..at].trim_end_matches('0').trim_end_matches('.').len();
            mantissa.replace_range(end..at, "");
        }
        return mantissa;
    }
    let mut value = price(x, places);
    if value.contains('.') {
        while value.ends_with('0') {
            value.pop();
        }
        if value.ends_with('.') {
            value.pop();
        }
    }
    value
}

/// Actual settlement units can be much smaller than one cent.
pub fn signed_number(value: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    format!("{}{}", if value < 0. { "−" } else { "+" }, number(value.abs()))
}

/// A signed amount with fixed decimals, signed as it rounds: `+12.34`,
/// `−0.41`, `0.00`.
pub fn signed(value: f64, decimals: usize) -> String {
    let text = price(value.abs(), decimals);
    let nonzero = text.bytes().any(|b| b.is_ascii_digit() && b != b'0');
    match (nonzero, value < 0.0) {
        (false, _) => text,
        (true, false) => format!("+{text}"),
        (true, true) => format!("\u{2212}{text}"),
    }
}

/// Compact units as the language counts: `12345` → `1.23万` (zh, ja),
/// `12.35K` (en). At most two decimals, none trailing.
pub fn compact(value: f64) -> String {
    compact_in(value, i18n::current())
}

fn compact_in(value: f64, locale: Locale) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-∞" } else { "∞" }.to_owned();
    }
    if value != 0. && value.abs() < 0.01 {
        return if value.abs() < 0.00001 {
            format!("{value:.2e}")
        } else {
            price(value, (-value.abs().log10().floor()) as usize + 2)
        };
    }
    static EN: [(f64, &str); 5] = [(1.0, ""), (1e3, "K"), (1e6, "M"), (1e9, "B"), (1e12, "T")];
    static ZH_CN: [(f64, &str); 4] = [(1.0, ""), (1e4, "万"), (1e8, "亿"), (1e12, "万亿")];
    static JA: [(f64, &str); 5] = [(1.0, ""), (1e4, "万"), (1e8, "億"), (1e12, "兆"), (1e16, "京")];
    let units: &[(f64, &str)] = match locale {
        Locale::En => &EN,
        Locale::ZhCn => &ZH_CN,
        Locale::Ja => &JA,
    };
    let magnitude = value.abs();
    let mut index = units.iter().rposition(|(factor, _)| magnitude >= *factor).unwrap_or(0);
    let text = loop {
        let scaled = magnitude / units[index].0;
        let rounded = rounded_decimal(scaled, 2, usize::MAX);
        let reached: f64 = rounded.parse().unwrap_or(scaled);
        // Rounding can carry into the next unit: 999.999K is 1M, not 1,000K.
        if let Some((next, _)) = units.get(index + 1)
            && reached >= next / units[index].0
        {
            index += 1;
            continue;
        }
        break group_thousands(&rounded, 5);
    };
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{text}{}", units[index].1)
}

/// Order-book and trade sizes: compact when huge, fewer decimals as they grow.
pub fn qty(value: f64) -> String {
    qty_in(value, i18n::current())
}

fn qty_in(value: f64, locale: Locale) -> String {
    let magnitude = value.abs();
    if magnitude >= 100_000.0 {
        return compact_in(value, locale);
    }
    let decimals = if magnitude >= 1000.0 {
        2
    } else if magnitude >= 1.0 {
        4
    } else if magnitude > 0. && magnitude < 0.00001 {
        return format!("{value:.2e}");
    } else {
        5
    };
    price(value, decimals)
}

/// Share counts in a book, quote strip or tape: whole numbers below 100,000,
/// compact above.
pub fn shares(value: f64) -> String {
    shares_in(value, i18n::current())
}

fn shares_in(value: f64, locale: Locale) -> String {
    let magnitude = value.abs();
    if magnitude >= 100_000.0 {
        return compact_in(value, locale);
    }
    if (value - value.round()).abs() < 1e-6 {
        return price(value.round(), 0);
    }
    qty_in(value, locale)
}

/// Epoch milliseconds as the local wall clock, `14:03:27`.
pub fn clock(ms: f64) -> String {
    let secs = (ms / 1000.0).floor() as i64;
    let (hour, minute, second) = local_time(secs);
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// Local wall time of a millisecond-stamped observation.
pub(crate) fn clock_ms(ms: u64) -> String {
    format!("{}.{:03}", clock(ms as f64), ms % 1000)
}

/// A stretch of time in words, rounded to its largest unit: `45 seconds`,
/// `15分钟`, `1.5 時間`.
pub fn duration(secs: f64) -> String {
    duration_in(secs, i18n::current())
}

fn duration_in(secs: f64, locale: Locale) -> String {
    let (value, unit) = if secs < MINUTE {
        (secs.round(), Unit::Second)
    } else if secs < HOUR {
        ((secs / MINUTE).round(), Unit::Minute)
    } else if secs < 2.0 * DAY {
        (tenths(secs / HOUR), Unit::Hour)
    } else {
        (tenths(secs / DAY), Unit::Day)
    };
    let number = rounded_decimal(value.abs(), 1, 4);
    let number = if value < 0.0 { format!("-{number}") } else { number };
    match locale {
        Locale::En => {
            let word = match (unit, value == 1.0) {
                (Unit::Second, true) => "second",
                (Unit::Second, false) => "seconds",
                (Unit::Minute, true) => "minute",
                (Unit::Minute, false) => "minutes",
                (Unit::Hour, true) => "hour",
                (Unit::Hour, false) => "hours",
                (Unit::Day, true) => "day",
                (Unit::Day, false) => "days",
            };
            format!("{number} {word}")
        }
        Locale::ZhCn => {
            let word = match unit {
                Unit::Second => "秒钟",
                Unit::Minute => "分钟",
                Unit::Hour => "小时",
                Unit::Day => "天",
            };
            format!("{number}{word}")
        }
        Locale::Ja => {
            let word = match unit {
                Unit::Second => "秒",
                Unit::Minute => "分",
                Unit::Hour => "時間",
                Unit::Day => "日",
            };
            format!("{number} {word}")
        }
    }
}

/// Round to one decimal below ten, to whole units from ten up.
fn tenths(value: f64) -> f64 {
    if value < 10.0 { (value * 10.0).round() / 10.0 } else { value.round() }
}

/// A stretch between two epoch seconds, the language's way: clock times
/// within a day or two, dates beyond. `14:00 – 15:30`, `5/3 22:00 – 5/4
/// 01:30`, `May 3 – 9`; times have seconds below ten minutes, dates have
/// years outside this one.
pub fn range(from: f64, to: f64) -> String {
    let now =
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64);
    range_in(from, to, i18n::current(), now)
}

fn range_in(from: f64, to: f64, locale: Locale, now: i64) -> String {
    let a = local(from.floor() as i64);
    let b = local(to.floor() as i64);
    let span = to - from;
    if span < 2.0 * DAY {
        let today = local(now);
        let dated = !a.same_date(today) || !b.same_date(today);
        let seconds = span < 10.0 * MINUTE;
        if dated { dated_clock(a, b, seconds, locale) } else { clock_range(a, b, seconds, locale) }
    } else {
        let this_year = local(now).year;
        let with_years = a.year != this_year || b.year != this_year;
        dates(a, b, with_years, locale)
    }
}

fn clock_range(a: Civil, b: Civil, seconds: bool, locale: Locale) -> String {
    if a == b {
        return clock_text(a, seconds, locale);
    }
    let (first, second) = (clock_text(a, seconds, locale), clock_text(b, seconds, locale));
    match locale {
        Locale::En => format!("{first}\u{2009}\u{2013}\u{2009}{second}"),
        Locale::ZhCn => {
            if seconds {
                format!("{first} \u{2013} {second}")
            } else {
                format!("{first}\u{2013}{second}")
            }
        }
        Locale::Ja => format!("{first}\u{ff5e}{second}"),
    }
}

fn clock_text(time: Civil, seconds: bool, locale: Locale) -> String {
    match (locale, seconds) {
        (Locale::Ja, false) => format!("{}時{:02}分", time.hour, time.minute),
        (_, false) => format!("{:02}:{:02}", time.hour, time.minute),
        (_, true) => format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second),
    }
}

fn dated_clock(a: Civil, b: Civil, seconds: bool, locale: Locale) -> String {
    let with_year = a.year != b.year;
    if a.same_date(b) {
        let clock = clock_range(a, b, seconds, locale);
        return match locale {
            Locale::En => format!("{}, {clock}", english_date(a, with_year)),
            Locale::ZhCn => format!("{} {clock}", numeric_date(a, with_year, false)),
            Locale::Ja => format!("{} {clock}", numeric_date(a, with_year, false)),
        };
    }
    // With both dates shown, Japanese writes plain clock digits rather than
    // its 時/分 form.
    let dated_time = |time: Civil| {
        if locale == Locale::Ja && !seconds {
            format!("{}:{:02}", time.hour, time.minute)
        } else {
            clock_text(time, seconds, locale)
        }
    };
    let (time_a, time_b) = (dated_time(a), dated_time(b));
    match locale {
        Locale::En => format!(
            "{}, {time_a}\u{2009}\u{2013}\u{2009}{}, {time_b}",
            english_date(a, with_year),
            english_date(b, with_year),
        ),
        Locale::ZhCn => format!(
            "{} {time_a} \u{2013} {} {time_b}",
            numeric_date(a, with_year, false),
            numeric_date(b, with_year, false),
        ),
        Locale::Ja => format!(
            "{} {time_a}\u{ff5e}{} {time_b}",
            numeric_date(a, with_year, false),
            numeric_date(b, with_year, false),
        ),
    }
}

fn dates(a: Civil, b: Civil, with_years: bool, locale: Locale) -> String {
    match locale {
        Locale::En => {
            let same_year = a.year == b.year;
            let same_month = same_year && a.month == b.month;
            let body = if same_month {
                format!("{} {}\u{2009}\u{2013}\u{2009}{}", month_name(a.month), a.day, b.day)
            } else if same_year {
                format!(
                    "{} {}\u{2009}\u{2013}\u{2009}{} {}",
                    month_name(a.month),
                    a.day,
                    month_name(b.month),
                    b.day,
                )
            } else {
                format!(
                    "{} {}, {}\u{2009}\u{2013}\u{2009}{} {}, {}",
                    month_name(a.month),
                    a.day,
                    a.year,
                    month_name(b.month),
                    b.day,
                    b.year,
                )
            };
            if with_years && same_year { format!("{body}, {}", a.year) } else { body }
        }
        Locale::ZhCn => format!(
            "{} \u{2013} {}",
            numeric_date(a, with_years, false),
            numeric_date(b, with_years, false),
        ),
        Locale::Ja => format!(
            "{}\u{ff5e}{}",
            numeric_date(a, with_years, true),
            numeric_date(b, with_years, true),
        ),
    }
}

fn english_date(time: Civil, with_year: bool) -> String {
    if with_year {
        format!("{} {}, {}", month_name(time.month), time.day, time.year)
    } else {
        format!("{} {}", month_name(time.month), time.day)
    }
}

/// `5/3`, `2025/12/30`; Japanese dates in a range pad month and day.
fn numeric_date(time: Civil, with_year: bool, pad: bool) -> String {
    let (month, day) = if pad {
        (format!("{:02}", time.month), format!("{:02}", time.day))
    } else {
        (time.month.to_string(), time.day.to_string())
    };
    if with_year { format!("{}/{month}/{day}", time.year) } else { format!("{month}/{day}") }
}

fn month_name(month: u32) -> &'static str {
    const MONTHS: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    MONTHS[month.clamp(1, 12) as usize - 1]
}

const MINUTE: f64 = 60.0;
const HOUR: f64 = 3600.0;
const DAY: f64 = 86_400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
}

fn local_time(secs: i64) -> (u32, u32, u32) {
    let time = local(secs);
    (time.hour, time.minute, time.second)
}

/// `value` rounded half away from zero to `places` decimals, with no
/// trailing zeros, and thousands grouped once the integer part is at least
/// `from` digits long.
fn rounded_decimal(value: f64, places: usize, from: usize) -> String {
    let text = format!("{value}");
    let (int, frac) = text.split_once('.').unwrap_or((text.as_str(), ""));
    let point = int.len();
    let keep = point + places;
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    if digits.len() > keep {
        let carry = digits[keep] >= 5;
        digits.truncate(keep);
        if carry {
            let mut i = digits.len();
            loop {
                if i == 0 {
                    digits.insert(0, 1);
                    break;
                }
                i -= 1;
                if digits[i] == 9 {
                    digits[i] = 0;
                } else {
                    digits[i] += 1;
                    break;
                }
            }
        }
    } else {
        digits.resize(keep, 0);
    }
    let point = digits.len().saturating_sub(places);
    let mut int: String = digits[..point].iter().map(|d| char::from(b'0' + d)).collect();
    let mut frac: String = digits[point..].iter().map(|d| char::from(b'0' + d)).collect();
    while frac.ends_with('0') {
        frac.pop();
    }
    if int.is_empty() {
        int.push('0');
    }
    let text = if frac.is_empty() { int } else { format!("{int}.{frac}") };
    group_thousands(&text, from)
}

fn group_thousands(text: &str, from: usize) -> String {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    if int.len() < from {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + int.len() / 3);
    for (i, digit) in int.char_indices() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Percent change from the named reference. Missing references have no return.
pub fn change_pct(last: f64, open: f64) -> Option<f64> {
    if !open.is_finite() || open <= 0. || !last.is_finite() {
        return None;
    }
    let pct = (last - open) / open * 100.;
    pct.is_finite().then_some(pct)
}

/// Direction of a change after rounding to the two decimals we display, so a
/// `0.00%` row is never colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Flat,
}

pub fn direction(pct: f64) -> Direction {
    let hundredths = (pct * 100.0).round();
    if hundredths > 0.0 {
        Direction::Up
    } else if hundredths < 0.0 {
        Direction::Down
    } else {
        Direction::Flat
    }
}

/// `+1.23%`, `−0.41%` (U+2212, same width as `+`), `0.00%`.
pub fn change_signed(pct: f64) -> String {
    match direction(pct) {
        Direction::Up => format!("+{:.2}%", pct),
        Direction::Down => format!("\u{2212}{:.2}%", -pct),
        Direction::Flat => "0.00%".to_owned(),
    }
}

/// A deliberately selected interval can be only a tick long. Keep at
/// least two significant digits even when its change would be displayed
/// as zero on the status bar. Match `Palette::measured` in detail views.
pub(crate) fn measured_pct(v: f64) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    let n = measurement_decimals(v);
    if n > 7 {
        let sign = if v < 0. { "−" } else { "+" };
        format!("{sign}{:.1e}%", v.abs())
    } else {
        format!("{}%", signed(v, n))
    }
}
/// Respect the normal display precision except below one display unit.
/// A nonzero liability smaller than one yen or one cent is still a liability.
pub(crate) fn measured_value(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return "—".to_owned();
    }
    if v == 0. || v.abs() >= 10f64.powi(-(decimals as i32)) {
        return price(v, decimals);
    }
    let needed = measurement_decimals(v).max(decimals);
    if needed > 10 {
        return format!("{v:.1e}");
    }
    price(v, needed)
}

/// Changes read from a ruler can be finer than the default price precision
/// (for example, after inverting a pair). Never flag a coloured zero.
pub(crate) fn measured_delta(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return "—".to_owned();
    }
    let abs = measured_value(v.abs(), decimals);
    if v == 0. {
        abs
    } else {
        let sign = if v < 0. { "−" } else { "+" };
        format!("{sign}{abs}")
    }
}

pub(crate) fn measurement_decimals(v: f64) -> usize {
    if v.abs() >= 0.1 || v == 0. { 2 } else { 1 + (-v.abs().log10().floor()) as usize }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_intervals_keep_the_smallest_moves_visible() {
        assert_eq!(measured_pct(-0.), "0.00%");
        assert_eq!(measured_pct(0.02142), "+0.021%");
        assert_eq!(measured_pct(-0.00014), "−0.00014%");
        assert_eq!(measured_pct(-0.000000022), "−2.2e-8%");
        assert_eq!(measured_pct(2.1399), "+2.14%");
        assert_eq!(measured_pct(f64::NAN), "—");
        assert_eq!(number(6.6321e-11), "6.6321e-11");
        assert_eq!(number(-1e-10), "-1e-10");
        assert_eq!(number(1.12345678901e18), "1.12345678901e18");
        assert_eq!(measured_value(-0.003423, 2), "-0.0034");
        assert_eq!(measured_value(-0.457, 0), "-0.46");
        assert_eq!(measured_value(-1.5e-12, 0), "-1.5e-12");
        assert_eq!(measured_value(0., 0), "0");
        assert_eq!(measured_delta(0., 2), "0.00");
        assert_eq!(measured_delta(-0.00013, 2), "−0.00013");
        assert_eq!(measured_delta(0.000000000015, 2), "+1.5e-11");
        assert_eq!(measured_delta(11.1556871, 4), "+11.1557");
        assert_eq!(measured_delta(0.000000000015, 12), "+0.000000000015");
    }

    // Expected strings follow what Binance's own UI shows for these pairs.
    #[test]
    fn groups_thousands_and_keeps_tick_decimals() {
        assert_eq!(price(84049.95, 2), "84,049.95");
        assert_eq!(price(3412.1, 2), "3,412.10");
        assert_eq!(price(182.33, 2), "182.33");
        assert_eq!(price(1_234_567.0, 0), "1,234,567");
        assert_eq!(price(0.00001234, 8), "0.00001234");
    }

    // The menu bar drops decimals from 1,000 up; below that the tick precision stays.
    #[test]
    fn compact_prices_drop_decimals_from_one_thousand() {
        assert_eq!(price(84049.95, compact_decimals(84049.95, Some(2))), "84,050");
        assert_eq!(price(999.5, compact_decimals(999.5, Some(2))), "999.50");
        assert_eq!(price(2.4531, compact_decimals(2.4531, Some(4))), "2.4531");
    }

    // Without tick info we aim for ~6 significant digits, never fewer than 2 decimals.
    #[test]
    fn fallback_decimals_track_magnitude() {
        assert_eq!(decimals(84049.95, None), 2);
        assert_eq!(decimals(182.33, None), 3);
        assert_eq!(decimals(0.00001234, None), 10);
        assert_eq!(decimals(0.00000000123, None), 14);
        assert_eq!(decimals(0.0, None), 2);
    }

    #[test]
    fn quotes_do_not_fall_to_zero_before_the_first_display_tick() {
        for n in [1.23456e-19, 6.43e-84, 1e-301, f64::MIN_POSITIVE, f64::from_bits(1)] {
            let places = decimals(n, None);
            assert!(10f64.powi(-(places as i32)).is_normal());
            let mark = price(n, places);
            if places < 307 {
                assert!(mark.len() <= 14, "{mark}");
            }
            assert_eq!(parse_number(&mark), Some(n), "{mark}");
            assert_eq!(parse_number(&threshold(n, Some(4))), Some(n));
        }
        assert_eq!(price(2.54e-27, decimals(2.54e-27, None)), "2.54000e-27");
        assert_eq!(price(0., 24), "0");
        assert_eq!(price(1.23e-17, 19), "1.23e-17");
        assert_eq!(quote(9.86712e-12, None), "9.86712e-12");
        assert_eq!(quote(9.86712e-12, Some(14)), "9.87e-12");
        assert_eq!(quote(0.0000123178, None), "0.0000123178");
        assert_eq!(quote(1.12345e-8, None), "1.12345e-8");
        assert_eq!(quote(0.00000001, Some(8)), "0.00000001");
        assert_eq!(decimals(0.0095, Some(2)), 2);
        assert_eq!(amount(1.2e-25), "1.2e-25");
        assert_eq!(amount(-3e-13), "-3e-13");
    }

    // Held amounts read like the holdings window shows them: no trailing
    // zeros, more decimals the smaller they are.
    #[test]
    fn amounts_drop_trailing_zeros() {
        assert_eq!(amount(1.5), "1.5");
        assert_eq!(amount(0.00012345), "0.00012345");
        assert_eq!(amount(12345.678), "12,345.68");
        assert_eq!(amount(10.0), "10");
    }

    #[test]
    fn signed_amounts_show_the_rounding_sign() {
        assert_eq!(signed(12.345, 2), "+12.35");
        assert_eq!(signed(-0.41, 2), "\u{2212}0.41");
        assert_eq!(signed(0.0, 2), "0.00");
        assert_eq!(signed(-0.004, 2), "0.00");
        assert_eq!(signed(0.0001234, 6), "+0.000123");
    }

    // The compact unit is the language's: thousands in English, ten
    // thousands in Chinese and Japanese.
    #[test]
    fn compact_units_follow_the_language() {
        for (value, en, zh_cn, ja) in [
            (999.0, "999", "999", "999"),
            (1000.0, "1K", "1000", "1000"),
            (1234.0, "1.23K", "1234", "1234"),
            (12345.0, "12.35K", "1.23万", "1.23万"),
            (99999.0, "100K", "10万", "10万"),
            (999999.0, "1M", "100万", "100万"),
            (12_345_678.0, "12.35M", "1234.57万", "1234.57万"),
            (99_999_999.0, "100M", "1亿", "1億"),
            (123_456_789.0, "123.46M", "1.23亿", "1.23億"),
            (1e9, "1B", "10亿", "10億"),
            (1.234e12, "1.23T", "1.23万亿", "1.23兆"),
            (1e16, "10,000T", "10,000万亿", "1京"),
            (-12345.0, "-12.35K", "-1.23万", "-1.23万"),
            (1.005, "1.01", "1.01", "1.01"),
            (0.00256, "0.00256", "0.00256", "0.00256"),
        ] {
            assert_eq!(compact_in(value, Locale::En), en, "{value}");
            assert_eq!(compact_in(value, Locale::ZhCn), zh_cn, "{value}");
            assert_eq!(compact_in(value, Locale::Ja), ja, "{value}");
        }
    }

    #[test]
    fn quantities_shrink_to_compact_units() {
        for (value, en, zh_cn) in [
            (0.0, "0.00000", "0.00000"),
            (0.00012345, "0.00012", "0.00012"),
            (0.00000002, "2.00e-8", "2.00e-8"),
            (1.23456, "1.2346", "1.2346"),
            (1234.567, "1,234.57", "1,234.57"),
            (99999.0, "99,999.00", "99,999.00"),
            (100_000.0, "100K", "10万"),
            (123_456.0, "123.46K", "12.35万"),
        ] {
            assert_eq!(qty_in(value, Locale::En), en, "{value}");
            assert_eq!(qty_in(value, Locale::ZhCn), zh_cn, "{value}");
        }
        for (value, en, zh_cn) in [
            (0.0, "0", "0"),
            (52.0, "52", "52"),
            (1250.0, "1,250", "1,250"),
            (99999.0, "99,999", "99,999"),
            (100_000.0, "100K", "10万"),
            (123_456.0, "123.46K", "12.35万"),
            (1.5, "1.5000", "1.5000"),
        ] {
            assert_eq!(shares_in(value, Locale::En), en, "{value}");
            assert_eq!(shares_in(value, Locale::ZhCn), zh_cn, "{value}");
        }
    }

    #[test]
    fn durations_take_the_largest_unit() {
        for (secs, en, zh_cn, ja) in [
            (45.0, "45 seconds", "45秒钟", "45 秒"),
            (60.0, "1 minute", "1分钟", "1 分"),
            (90.0, "2 minutes", "2分钟", "2 分"),
            (5400.0, "1.5 hours", "1.5小时", "1.5 時間"),
            (172_440.0, "48 hours", "48小时", "48 時間"),
            (172_800.0, "2 days", "2天", "2 日"),
            (216_000.0, "2.5 days", "2.5天", "2.5 日"),
        ] {
            assert_eq!(duration_in(secs, Locale::En), en, "{secs}");
            assert_eq!(duration_in(secs, Locale::ZhCn), zh_cn, "{secs}");
            assert_eq!(duration_in(secs, Locale::Ja), ja, "{secs}");
        }
    }

    // Times within a day or two read as clock times, dates beyond; the
    // language chooses the separators and order.
    #[test]
    fn ranges_follow_the_language() {
        let now = local_epoch(2026, 6, 15, 12, 0, 0) as i64;
        let today = |hour, minute, second| local_epoch(2026, 6, 15, hour, minute, second);
        for (from, to, en, zh_cn, ja) in [
            (
                today(14, 0, 0),
                today(15, 30, 0),
                "14:00\u{2009}\u{2013}\u{2009}15:30",
                "14:00\u{2013}15:30",
                "14時00分\u{ff5e}15時30分",
            ),
            (
                today(14, 0, 5),
                today(14, 0, 9),
                "14:00:05\u{2009}\u{2013}\u{2009}14:00:09",
                "14:00:05 \u{2013} 14:00:09",
                "14:00:05\u{ff5e}14:00:09",
            ),
            (
                local_epoch(2026, 5, 3, 14, 0, 0),
                local_epoch(2026, 5, 3, 15, 30, 0),
                "May 3, 14:00\u{2009}\u{2013}\u{2009}15:30",
                "5/3 14:00\u{2013}15:30",
                "5/3 14時00分\u{ff5e}15時30分",
            ),
            (
                local_epoch(2026, 6, 14, 22, 0, 0),
                local_epoch(2026, 6, 15, 1, 30, 0),
                "Jun 14, 22:00\u{2009}\u{2013}\u{2009}Jun 15, 01:30",
                "6/14 22:00 \u{2013} 6/15 01:30",
                "6/14 22:00\u{ff5e}6/15 1:30",
            ),
            (
                local_epoch(2025, 12, 31, 22, 0, 0),
                local_epoch(2026, 1, 1, 1, 30, 0),
                "Dec 31, 2025, 22:00\u{2009}\u{2013}\u{2009}Jan 1, 2026, 01:30",
                "2025/12/31 22:00 \u{2013} 2026/1/1 01:30",
                "2025/12/31 22:00\u{ff5e}2026/1/1 1:30",
            ),
            (
                local_epoch(2026, 5, 3, 0, 0, 0),
                local_epoch(2026, 5, 9, 0, 0, 0),
                "May 3\u{2009}\u{2013}\u{2009}9",
                "5/3 \u{2013} 5/9",
                "05/03\u{ff5e}05/09",
            ),
            (
                local_epoch(2026, 5, 3, 0, 0, 0),
                local_epoch(2026, 6, 9, 0, 0, 0),
                "May 3\u{2009}\u{2013}\u{2009}Jun 9",
                "5/3 \u{2013} 6/9",
                "05/03\u{ff5e}06/09",
            ),
            (
                local_epoch(2025, 12, 30, 0, 0, 0),
                local_epoch(2026, 1, 2, 0, 0, 0),
                "Dec 30, 2025\u{2009}\u{2013}\u{2009}Jan 2, 2026",
                "2025/12/30 \u{2013} 2026/1/2",
                "2025/12/30\u{ff5e}2026/01/02",
            ),
            (
                local_epoch(2025, 5, 3, 0, 0, 0),
                local_epoch(2025, 5, 9, 0, 0, 0),
                "May 3\u{2009}\u{2013}\u{2009}9, 2025",
                "2025/5/3 \u{2013} 2025/5/9",
                "2025/05/03\u{ff5e}2025/05/09",
            ),
        ] {
            assert_eq!(range_in(from, to, Locale::En, now), en);
            assert_eq!(range_in(from, to, Locale::ZhCn, now), zh_cn);
            assert_eq!(range_in(from, to, Locale::Ja, now), ja);
        }
    }

    // The local clock agrees with the C runtime on the current time zone.
    #[test]
    fn clock_is_local_time() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
        let (hour, _, _) = local_time(now);
        assert!((0..24).contains(&hour));
        assert_eq!(clock(0.0).len(), 8);
    }

    // A change that rounds to zero must read as flat, not "−0.00%".
    #[test]
    fn change_rounding_decides_direction() {
        assert_eq!(change_signed(1.234), "+1.23%");
        assert_eq!(change_signed(-0.41), "\u{2212}0.41%");
        assert_eq!(change_signed(-0.004), "0.00%");
        assert_eq!(change_pct(110.0, 100.0), Some(10.0));
        assert_eq!(change_pct(1.0, 0.0), None);
    }

    /// Epoch seconds of a local wall-clock time, through the same C runtime.
    fn local_epoch(year: i32, month: i32, day: i32, hour: i32, minute: i32, second: i32) -> f64 {
        let mut tm = [0i32; 16];
        tm[0] = second;
        tm[1] = minute;
        tm[2] = hour;
        tm[3] = day;
        tm[4] = month - 1;
        tm[5] = year - 1900;
        tm[8] = -1;
        let secs = {
            #[cfg(unix)]
            {
                unsafe extern "C" {
                    fn mktime(out: *mut i32) -> i64;
                }
                // SAFETY: `tm` is larger than `struct tm` on every supported Unix.
                unsafe { mktime(tm.as_mut_ptr()) }
            }
            #[cfg(windows)]
            {
                unsafe extern "C" {
                    fn _mktime64(out: *mut i32) -> i64;
                }
                // SAFETY: `tm` is larger than the CRT's `struct tm`.
                unsafe { _mktime64(tm.as_mut_ptr()) }
            }
        };
        secs as f64
    }
}
