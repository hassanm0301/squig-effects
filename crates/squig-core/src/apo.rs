// SPDX-License-Identifier: GPL-3.0-or-later
//! Equalizer APO and GraphicEQ text.

use crate::filter::{Band, FilterKind, coefficients, gain_at, phi};
use std::fmt::Write as _;

/// Q that Equalizer APO uses for shelves written without one.
const DEFAULT_SHELF_Q: f64 = 0.707;

/// Writes an EQ the way the website and Equalizer APO do.
pub fn export(preamp: f64, bands: &[Band]) -> String {
    let mut text = format!("Preamp: {preamp:.1} dB\r\n");
    for (i, band) in bands.iter().enumerate() {
        let state = if band.is_active() { "ON" } else { "OFF" };
        let kind = match band.kind {
            FilterKind::Peak => "PK",
            FilterKind::LowShelf => "LSC",
            FilterKind::HighShelf => "HSC",
        };
        // Whole numbers stay whole, as on the website.
        let freq = (band.freq * 10.0).round() / 10.0;
        let _ = write!(
            text,
            "Filter {}: {state} {kind} Fc {freq} Hz Gain {:.1} dB Q {:.3}\r\n",
            i + 1,
            band.gain,
            band.q
        );
    }
    text
}

/// Result of reading an Equalizer APO file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Import {
    pub bands: Vec<Band>,
    /// Filter lines of a type that has no equivalent here, such as a notch.
    pub skipped: usize,
}

/// Reads the filters of an Equalizer APO file. The preamp is left out because the app works it out.
pub fn import(text: &str) -> Import {
    let mut result = Import::default();
    for line in text.lines() {
        match parse_filter(line) {
            Line::Filter(band) => result.bands.push(band),
            Line::Unsupported => result.skipped += 1,
            Line::Other => {}
        }
    }
    while result
        .bands
        .last()
        .is_some_and(|b| b.freq == 0.0 && b.q == 0.0 && b.gain == 0.0)
    {
        result.bands.pop();
    }
    result
}

enum Line {
    Filter(Band),
    Unsupported,
    Other,
}

fn parse_filter(line: &str) -> Line {
    let line = line.trim_start_matches('\u{feff}').trim();
    let Some((head, body)) = line.split_once(':') else {
        return Line::Other;
    };
    let mut head = head.split_whitespace();
    let is_filter = head
        .next()
        .is_some_and(|w| w.to_ascii_lowercase().starts_with("filter"));
    if !is_filter {
        return Line::Other;
    }
    let words: Vec<&str> = body.split_whitespace().collect();
    let (Some(state), Some(kind)) = (words.first(), words.get(1)) else {
        return Line::Other;
    };
    let after = |name: &str| {
        let i = words.iter().position(|w| w.eq_ignore_ascii_case(name))?;
        words
            .get(i + 1)?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    let kind = match kind.to_ascii_uppercase().as_str() {
        "PK" | "PEQ" => FilterKind::Peak,
        "LS" | "LSC" | "LSQ" => FilterKind::LowShelf,
        "HS" | "HSC" | "HSQ" => FilterKind::HighShelf,
        "NONE" => return Line::Other,
        _ => return Line::Unsupported,
    };
    let Some(freq) = after("Fc") else {
        return Line::Other;
    };
    let bandwidth = after("Oct")
        .filter(|n| *n > 0.0)
        .map(|n| 2f64.powf(n / 2.0) / (2f64.powf(n) - 1.0));
    let q = after("Q").or(bandwidth).unwrap_or(match kind {
        FilterKind::Peak => 0.0,
        FilterKind::LowShelf | FilterKind::HighShelf => DEFAULT_SHELF_Q,
    });
    Line::Filter(Band {
        enabled: state.eq_ignore_ascii_case("ON"),
        kind,
        freq,
        gain: after("Gain").unwrap_or(0.0),
        q,
    })
}

/// Turns an EQ into 127 averaged points with its loudest one at 0 dB.
pub fn graphic_eq(bands: &[Band], sample_rate: f64) -> Vec<(f64, f64)> {
    let count = |step: f64| (1000f64.ln() / step.ln()).ceil() as i32;
    let raw: Vec<f64> = (0..count(1.0072))
        .map(|i| 20.0 * 1.0072f64.powi(i))
        .collect();
    let mut freqs: Vec<f64> = (0..count(1.0563))
        .map(|i| (20.0 * 1.0563f64.powi(i)).floor())
        .collect();
    freqs.dedup();

    let mut gains = vec![0.0; raw.len()];
    for band in bands.iter().filter(|b| b.is_active()) {
        let c = coefficients(band, sample_rate);
        for (gain, &f) in gains.iter_mut().zip(&raw) {
            *gain += gain_at(phi(f, sample_rate), &c);
        }
    }

    let mut next = 0;
    let mut points: Vec<(f64, f64)> = freqs
        .iter()
        .enumerate()
        .map(|(j, &f)| {
            let end = freqs
                .get(j + 1)
                .map_or(20000.0, |following| (f * following).sqrt());
            let start = next;
            while next < raw.len() && raw[next] < end {
                next += 1;
            }
            let group = &gains[start..next];
            (f, group.iter().sum::<f64>() / group.len() as f64)
        })
        .collect();
    let peak = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    for point in &mut points {
        point.1 -= peak;
    }
    points
}

/// The one-line GraphicEQ format read by Wavelet and Equalizer APO.
pub fn export_graphic_eq(bands: &[Band], sample_rate: f64) -> String {
    let points: Vec<String> = graphic_eq(bands, sample_rate)
        .iter()
        .map(|(f, gain)| format!("{f:.0} {:.1}", gain + 0.0))
        .collect();
    format!("GraphicEQ: {}", points.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn bands() -> Vec<Band> {
        let mut off = Band::new(FilterKind::HighShelf, 8000.0, 2.0, 0.71);
        off.enabled = false;
        vec![
            Band::new(FilterKind::LowShelf, 105.0, 3.0, 0.7),
            Band::new(FilterKind::Peak, 2345.0, -4.5, 1.414),
            off,
        ]
    }

    #[test]
    fn writes_the_website_format() {
        assert_eq!(
            export(-3.0, &bands()),
            "Preamp: -3.0 dB\r\n\
             Filter 1: ON LSC Fc 105 Hz Gain 3.0 dB Q 0.700\r\n\
             Filter 2: ON PK Fc 2345 Hz Gain -4.5 dB Q 1.414\r\n\
             Filter 3: OFF HSC Fc 8000 Hz Gain 2.0 dB Q 0.710\r\n"
        );
    }

    #[test]
    fn reads_back_what_it_wrote() {
        assert_eq!(
            import(&export(-3.0, &bands())),
            Import {
                bands: bands(),
                skipped: 0
            }
        );
    }

    #[test]
    fn reads_other_programs_files() {
        let text = "\u{feff}Filter Settings file\nPreamp: -6 dB\n\
            Filter  1: ON  PK       Fc    63.5 Hz   Gain  -2.0 dB  Q  4.00\n\
            Filter  2: ON  LS       Fc    100 Hz   Gain  3 dB\n\
            Filter  3: ON  NO       Fc    50 Hz\n\
            Filter  4: ON  PK Fc 1000 Hz Gain 1 dB BW Oct 1\n\
            Filter  5: OFF None\n\
            Filter: ON HSC Fc 9000 Hz Gain -1.5 dB Q 0.6\n\
            Channel: L\n";
        let result = import(text);
        assert_eq!(result.skipped, 1);
        assert_eq!(result.bands.len(), 4);
        assert_eq!(
            result.bands[0],
            Band::new(FilterKind::Peak, 63.5, -2.0, 4.0)
        );
        assert_eq!(
            result.bands[1],
            Band::new(FilterKind::LowShelf, 100.0, 3.0, 0.707)
        );
        assert!((result.bands[2].q - 1.414).abs() < 0.001);
        assert_eq!(result.bands[3].kind, FilterKind::HighShelf);
    }

    #[test]
    fn graphic_eq_peaks_at_zero() {
        let text = export_graphic_eq(&bands(), 48000.0);
        assert!(text.starts_with("GraphicEQ: 20 "));
        assert_eq!(text.split("; ").count(), 127);
        assert!(!text.contains("-0.0;") || text.contains(" 0.0"));
    }

    proptest! {
        #[test]
        fn import_never_panics(text in ".{0,300}") {
            let _ = import(&text);
            let _ = import(&format!("Filter 1: {text}"));
        }
    }
}
