// "5 miles in km", "72f to c", "15% of 80"

// kind, how much of the base unit, how to write it, names
const UNITS: &[(u8, f64, &str, &str)] = &[
    (0, 0.001, "mm", "mm millimeter millimetre"),
    (0, 0.01, "cm", "cm centimeter centimetre"),
    (0, 1.0, "m", "m meter metre"),
    (0, 1000.0, "km", "km kilometer kilometre"),
    (0, 0.0254, "in", "in inch inches \""),
    (0, 0.3048, "ft", "ft foot feet '"),
    (0, 0.9144, "yd", "yd yard"),
    (0, 1609.344, "mi", "mi mile"),
    (0, 1852.0, "nmi", "nmi"),
    (1, 0.001, "mg", "mg milligram"),
    (1, 1.0, "g", "g gram"),
    (1, 1000.0, "kg", "kg kilo kilogram"),
    (1, 1.0e6, "t", "t ton tonne"),
    (1, 28.349523125, "oz", "oz ounce"),
    (1, 453.59237, "lb", "lb lbs pound"),
    (1, 6350.29318, "st", "st stone"),
    (2, 0.001, "ml", "ml milliliter millilitre"),
    (2, 1.0, "l", "l liter litre"),
    (2, 0.00492892159375, "tsp", "tsp teaspoon"),
    (2, 0.01478676478125, "tbsp", "tbsp tablespoon"),
    (2, 0.0295735295625, "fl oz", "floz fluidounce"),
    (2, 0.2365882365, "cups", "cup"),
    (2, 0.473176473, "pt", "pt pint"),
    (2, 0.946352946, "qt", "qt quart"),
    (2, 3.785411784, "gal", "gal gallon"),
    (3, 1.0, "bytes", "byte b"),
    (3, 1.0e3, "KB", "kb kilobyte"),
    (3, 1.0e6, "MB", "mb megabyte"),
    (3, 1.0e9, "GB", "gb gigabyte"),
    (3, 1.0e12, "TB", "tb terabyte"),
    (3, 1024.0, "KiB", "kib"),
    (3, 1048576.0, "MiB", "mib"),
    (3, 1073741824.0, "GiB", "gib"),
    (3, 1099511627776.0, "TiB", "tib"),
    (3, 125.0, "kbit", "kbit"),
    (3, 125.0e3, "Mbit", "mbit megabit"),
    (3, 125.0e6, "Gbit", "gbit gigabit"),
    (4, 0.001, "ms", "ms millisecond"),
    (4, 1.0, "s", "s sec second"),
    (4, 60.0, "min", "min minute"),
    (4, 3600.0, "h", "h hr hour"),
    (4, 86400.0, "days", "d day"),
    (4, 604800.0, "weeks", "week wk"),
    (4, 31536000.0, "years", "year yr"),
    (5, 1.0, "m/s", "m/s mps meterspersecond"),
    (5, 1.0 / 3.6, "km/h", "km/h kmh kph kilometersperhour"),
    (5, 0.44704, "mph", "mph mi/h milesperhour"),
    (5, 1852.0 / 3600.0, "kn", "kn knot"),
    (6, 1.0, "m²", "m2 m² sqm squaremeter squaremetre"),
    (6, 1.0e6, "km²", "km2 km² sqkm squarekilometer"),
    (6, 0.09290304, "ft²", "ft2 ft² sqft squarefeet squarefoot"),
    (6, 4046.8564224, "acres", "acre"),
    (6, 1.0e4, "ha", "ha hectare"),
    (6, 2589988.110336, "mi²", "mi2 mi² sqmi squaremile"),
    // degrees are worked out apart
    (7, 0.0, "°C", "c °c celsius"),
    (7, 1.0, "°F", "f °f fahrenheit"),
    (7, 2.0, "K", "k kelvin"),
];

fn unit(s: &str) -> Option<&'static (u8, f64, &'static str, &'static str)> {
    let find = |s: &str| UNITS.iter().find(|u| u.3.split(' ').any(|n| n == s));
    find(s).or_else(|| s.strip_suffix('s').and_then(find)).or_else(|| s.strip_prefix("degrees").and_then(find))
}

// reads "1,5" and "1.5"
fn number(s: &str) -> Option<(f64, &str)> {
    let s = s.trim_start();
    let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || matches!(c, '.' | ',') || *i == 0 && *c == '-')).map(|c| c.0).unwrap_or(s.len());
    Some((s[..end].replace(',', ".").parse().ok()?, s[end..].trim_start()))
}

fn neat(v: f64) -> String {
    let a = v.abs();
    let n = if a >= 1000.0 { 1 } else if a >= 100.0 { 2 } else if a >= 1.0 { 3 } else if a == 0.0 { 0 } else { (2 - a.log10().floor() as i32).clamp(3, 9) as usize };
    let s = format!("{v:.n$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.into() }
}

// the answer and its unit
pub fn work(s: &str) -> Option<(String, &'static str)> {
    let low = s.trim().to_lowercase();
    let (v, rest) = number(&low)?;
    // parts of a hundred
    if let Some(r) = rest.strip_prefix('%').or(rest.strip_prefix("percent")) {
        let (n, end) = number(r.trim_start().strip_prefix("of ")?)?;
        return end.is_empty().then(|| (neat(n * v / 100.0), ""));
    }
    if let Some(r) = rest.strip_prefix(['+', '-']) {
        let (p, end) = number(r)?;
        let p = if rest.starts_with('-') { -p } else { p };
        return (end == "%").then(|| (neat(v * (1.0 + p / 100.0)), ""));
    }
    let w: Vec<&str> = rest.split_whitespace().collect();
    // "10 in in cm" is fine too
    let i = (1..w.len().saturating_sub(1)).rev().find(|i| matches!(w[*i], "in" | "to" | "into" | "as" | "="))?;
    let (a, b) = (unit(&w[..i].concat())?, unit(&w[i + 1..].concat())?);
    if a.0 != b.0 {
        return None;
    }
    let out = if a.0 == 7 {
        let c = match a.1 as u8 {
            0 => v,
            1 => (v - 32.0) / 1.8,
            _ => v - 273.15,
        };
        match b.1 as u8 {
            0 => c,
            1 => c * 1.8 + 32.0,
            _ => c + 273.15,
        }
    } else {
        v * a.1 / b.1
    };
    out.is_finite().then(|| (neat(out), b.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers() {
        let w = |s| work(s).map(|(a, u)| format!("{a} {u}").trim().to_string());
        for (q, a) in [
            ("5 miles in km", "8.047 km"),
            ("5mi to km", "8.047 km"),
            ("72f to c", "22.222 °C"),
            ("-40 °F in °C", "-40 °C"),
            ("100 degrees celsius to f", "212 °F"),
            ("10 in to cm", "25.4 cm"),
            ("10 in in cm", "25.4 cm"),
            ("5 cm in in", "1.969 in"),
            ("6 feet in m", "1.829 m"),
            ("150 lbs in kg", "68.039 kg"),
            ("1,5 l in cups", "6.34 cups"),
            ("1 tb in gb", "1000 GB"),
            ("16 gib to gb", "17.18 GB"),
            ("90 min in hours", "1.5 h"),
            ("100 km/h in mph", "62.137 mph"),
            ("60 miles per hour to km/h", "96.561 km/h"),
            ("50 square meters in sqft", "538.2 ft²"),
            ("2 fl oz in ml", "59.147 ml"),
            ("1 mm in km", "0.000001 km"),
            ("15% of 80", "12"),
            ("80 + 15%", "92"),
            ("80-25%", "60"),
        ] {
            assert_eq!(w(q).as_deref(), Some(a), "{q}");
        }
        for q in ["5 miles in kg", "in km", "notepad", "7zip", "5 apples in km", "10 in cm", "5 + 3", "", "%", "3d print"] {
            assert_eq!(w(q), None, "{q}");
        }
    }
}
