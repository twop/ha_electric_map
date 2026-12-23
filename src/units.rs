//! Formatting and parsing of lengths in project units.

use crate::model::Units;

impl Units {
    /// Default snapping step for drawing.
    pub fn snap_step(self) -> f64 {
        match self {
            Units::Inches => 1.0,
            Units::Millimeters => 10.0,
        }
    }

    /// Major grid spacing (1 ft / 1 m).
    pub fn grid_step(self) -> f64 {
        match self {
            Units::Inches => 12.0,
            Units::Millimeters => 1000.0,
        }
    }

    /// How many project units make one inch (symbol and default sizes are designed in inches).
    pub fn per_inch(self) -> f64 {
        match self {
            Units::Inches => 1.0,
            Units::Millimeters => 25.4,
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Units::Inches => "in",
            Units::Millimeters => "mm",
        }
    }

    /// Human readable length, e.g. `12' 6 1/2"` or `4.25 m`.
    pub fn format(self, v: f64) -> String {
        match self {
            Units::Inches => format_feet_inches(v),
            Units::Millimeters => {
                if v.abs() >= 1000.0 {
                    format!("{} m", trim_num(v / 1000.0, 3))
                } else {
                    format!("{} mm", trim_num(v, 1))
                }
            }
        }
    }

    /// Parses user input into project units. Accepts plain numbers (project units) and:
    /// - inches: `12'`, `12' 6"`, `12'6`, `6"`, `6 1/2"`, `12' 6 1/2"`, `-3"`
    /// - mm: `4200`, `4200mm`, `420cm`, `4.2m`
    pub fn parse(self, s: &str) -> Option<f64> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        match self {
            Units::Inches => parse_feet_inches(s),
            Units::Millimeters => parse_metric(s),
        }
    }
}

/// Formats a number with at most `decimals` decimals and no trailing zeros.
pub fn trim_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    if s == "-0" { "0".into() } else { s }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn format_feet_inches(v: f64) -> String {
    let neg = v < 0.0;
    // Round to 1/16".
    let sixteenths = (v.abs() * 16.0).round() as u64;
    let feet = sixteenths / (12 * 16);
    let rem = sixteenths % (12 * 16);
    let inches = rem / 16;
    let frac = (rem % 16) as u32;
    let mut inch_part = inches.to_string();
    if frac != 0 {
        let g = gcd(frac, 16);
        let frac_s = format!("{}/{}", frac / g, 16 / g);
        inch_part = if inches == 0 {
            frac_s
        } else {
            format!("{inches} {frac_s}")
        };
    }
    let body = match (feet, inches, frac) {
        (0, _, _) => format!("{inch_part}\""),
        (f, 0, 0) => format!("{f}'"),
        (f, _, _) => format!("{f}' {inch_part}\""),
    };
    if neg && sixteenths != 0 {
        format!("-{body}")
    } else {
        body
    }
}

/// Parses `6`, `6.5`, `1/2`, `6 1/2` into a number.
fn parse_mixed(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return Some(0.0);
    }
    let mut total = 0.0;
    for part in s.split_whitespace() {
        total += if let Some((n, d)) = part.split_once('/') {
            let d: f64 = d.trim().parse().ok()?;
            if d == 0.0 {
                return None;
            }
            n.trim().parse::<f64>().ok()? / d
        } else {
            part.parse::<f64>().ok()?
        };
    }
    Some(total)
}

fn parse_feet_inches(s: &str) -> Option<f64> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, s),
    };
    let s = s
        .replace(['′', '’'], "'")
        .replace(['″', '”'], "\"")
        .replace("''", "\"");
    let v = if let Some((ft, rest)) = s.split_once('\'') {
        let ft = parse_mixed(ft)?;
        let rest = rest.trim().trim_start_matches('-').trim();
        let rest = rest.strip_suffix('"').unwrap_or(rest);
        ft * 12.0 + parse_mixed(rest)?
    } else {
        let s = s.trim();
        let s = s
            .strip_suffix('"')
            .or_else(|| s.strip_suffix("in"))
            .unwrap_or(s);
        if s.trim().is_empty() {
            return None;
        }
        parse_mixed(s)?
    };
    Some(if neg { -v } else { v })
}

fn parse_metric(s: &str) -> Option<f64> {
    let s = s.replace(',', ".").to_lowercase();
    let s = s.trim();
    let (num, mul) = if let Some(n) = s.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix("cm") {
        (n, 10.0)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 1000.0)
    } else {
        (s, 1.0)
    };
    num.trim().parse::<f64>().ok().map(|v| v * mul)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_inches() {
        let u = Units::Inches;
        assert_eq!(u.format(0.0), "0\"");
        assert_eq!(u.format(6.0), "6\"");
        assert_eq!(u.format(12.0), "1'");
        assert_eq!(u.format(150.0), "12' 6\"");
        assert_eq!(u.format(150.5), "12' 6 1/2\"");
        assert_eq!(u.format(0.25), "1/4\"");
        assert_eq!(u.format(480.0), "40'");
        assert_eq!(u.format(-18.0), "-1' 6\"");
    }

    #[test]
    fn parse_inches() {
        let u = Units::Inches;
        assert_eq!(u.parse("150"), Some(150.0));
        assert_eq!(u.parse("150.5"), Some(150.5));
        assert_eq!(u.parse("12'"), Some(144.0));
        assert_eq!(u.parse("12' 6\""), Some(150.0));
        assert_eq!(u.parse("12'6"), Some(150.0));
        assert_eq!(u.parse("12'-6\""), Some(150.0));
        assert_eq!(u.parse("6 1/2\""), Some(6.5));
        assert_eq!(u.parse("12' 6 1/2\""), Some(150.5));
        assert_eq!(u.parse("-3\""), Some(-3.0));
        assert_eq!(u.parse("abc"), None);
        assert_eq!(u.parse(""), None);
        for v in [0.0, 3.0, 12.0, 150.5, 1000.25] {
            assert_eq!(u.parse(&u.format(v)), Some(v), "round trip {v}");
        }
    }

    #[test]
    fn metric() {
        let u = Units::Millimeters;
        assert_eq!(u.format(4250.0), "4.25 m");
        assert_eq!(u.format(600.0), "600 mm");
        assert_eq!(u.parse("4.2m"), Some(4200.0));
        assert_eq!(u.parse("42 cm"), Some(420.0));
        assert_eq!(u.parse("4200"), Some(4200.0));
        assert_eq!(u.parse("4200mm"), Some(4200.0));
    }
}
