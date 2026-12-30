//! Shorten a formatted measurement only when it actually overflows, never
//! part of its unit, sign, or exponent. Do not feed this text back to math.

/// A number with optional %, or a unit separated by a space. The input
/// already has its market or currency precision. Prefer losing separators
/// and padding over digits. A rounded replacement is explicitly marked.
pub(super) fn shorter(full: &str, mut fits: impl FnMut(&str) -> bool) -> Option<String> {
    let (number, suffix) = full.split_at(full.find([' ', '%']).unwrap_or(full.len()));
    let (sign, digits) = number.split_at(
        number.chars().next().filter(|c| matches!(c, '+' | '−' | '-')).map_or(0, char::len_utf8),
    );
    let raw = digits.replace(',', "");
    let v = raw.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.)?;
    let plain = format!("{sign}{raw}{suffix}");
    if plain != full && fits(&plain) {
        return Some(plain);
    }
    let exact = format!("{sign}{v}{suffix}");
    if exact != plain && fits(&exact) {
        return Some(exact);
    }
    let exp = format!("{sign}{v:e}{suffix}");
    if fits(&exp) {
        return Some(exp);
    }
    if v >= 10_000_000. && suffix != "%" {
        let compact = format!("≈{sign}{}{suffix}", crate::format::compact(v));
        if fits(&compact) {
            return Some(compact);
        }
    }
    // Only displayed digits are shortened. In particular a tiny debt may
    // not become zero, and 0.1e-7 may not lose the exponent.
    let order = v.log10().floor() as i32;
    for decimals in (0..=8).rev() {
        if (-3..=6).contains(&order) {
            let places = (decimals - order).max(0) as usize;
            let fixed = format!("≈{sign}{v:.places$}{suffix}");
            if fits(&fixed) {
                return Some(fixed);
            }
        }
        let places = decimals as usize;
        let sci = format!("≈{sign}{v:.places$e}{suffix}");
        if fits(&sci) {
            return Some(sci);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_lose_sign_scale_or_unit() {
        let short = |s, n| shorter(s, |t| t.chars().count() <= n);
        assert_eq!(short("−1,342.00", 8).as_deref(), Some("−1342.00"));
        assert_eq!(short("−1,342.00", 6).as_deref(), Some("−1342"));
        assert_eq!(short("+0.000000000003 USD", 10).as_deref(), Some("+3e-12 USD"));
        assert_eq!(short("−0.0000123456789%", 9).as_deref(), Some("≈−1.2e-5%"));
        assert_eq!(short("0.432198751234", 7).as_deref(), Some("≈0.4322"));
        assert_eq!(short("1.2325e-123 BTC", 11).as_deref(), Some("≈1e-123 BTC"));
        assert!(short("999 BTC", 3).is_none());
        assert!(short("—", 1).is_none());
    }
}
