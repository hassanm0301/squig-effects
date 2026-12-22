// SPDX-License-Identifier: GPL-3.0-or-later
//! The graph as a picture for other programs.

use crate::action::Action;
use crate::equalize::local_path;
use crate::graph::{Axes, Key, Line, Stroke};
use crate::session::{Session, Tone};
use crate::text::{self, Text};
use squig_core::plot::Plot;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

const WIDTH: f64 = 1200.0;
const MARGIN: f64 = 24.0;
/// Left, top, width and height of the plot.
const AREA: [f64; 4] = [56.0, MARGIN, WIDTH - 56.0 - MARGIN, 500.0];
const ROW: f64 = 24.0;
const LABEL_WIDTH: f64 = 40.0;
/// Longest name that fits into half the width.
const NAME: usize = 64;

const BACKGROUND: &str = "#141618";
const TEXT: &str = "#fcfcfc";
const MUTED: &str = "#a1a9b1";

/// Turns an SVG picture into a PNG file.
pub type Render = fn(svg: &str, file: &Path) -> io::Result<()>;

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            c if c.is_control() => {}
            c => escaped.push(c),
        }
    }
    escaped
}

fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let start: String = text.chars().take(limit - 1).collect();
    format!("{}…", start.trim_end())
}

/// The part of a line between two points that is inside the plot. Not every program can cut lines by itself.
fn inside(plot: &Plot, a: (f64, f64), b: (f64, f64)) -> Option<[(f64, f64); 2]> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    let edges = [
        (-dx, a.0 - plot.left),
        (dx, plot.left + plot.width - a.0),
        (-dy, a.1 - plot.top),
        (dy, plot.top + plot.height - a.1),
    ];
    for (step, room) in edges {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            from = from.max(room / step);
        } else {
            to = to.min(room / step);
        }
    }
    let at = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    (from <= to).then(|| [at(from), at(to)])
}

/// The drawing commands for a line, without what is outside of the plot.
fn path(plot: &Plot, points: &[(f64, f64)]) -> String {
    let mut path = String::new();
    let mut last = None;
    for pair in points.windows(2) {
        let Some([a, b]) = inside(plot, pair[0], pair[1]) else {
            last = None;
            continue;
        };
        if last != Some(a) {
            let _ = write!(path, "M{:.1} {:.1}", a.0, a.1);
        }
        let _ = write!(path, "L{:.1} {:.1}", b.0, b.1);
        last = Some(b);
    }
    path
}

fn stroke(line: &Line) -> &'static str {
    match line.stroke {
        Stroke::Solid => r#"stroke-width="2.4""#,
        Stroke::Dashed => r#"stroke-width="1.8" stroke-dasharray="8 4""#,
        Stroke::Dotted => r#"stroke-width="1.8" stroke-dasharray="2 4""#,
    }
}

/// Draws lines with their axes, their names and where they come from.
pub fn svg(lines: &[Line], plot: &Plot, credits: &[String]) -> String {
    let axes = Axes::new(plot, LABEL_WIDTH);
    let (right, bottom) = (plot.left + plot.width, plot.top + plot.height);
    let mut body = String::new();
    for tick in &axes.x {
        let opacity = if tick.major { 0.25 } else { 0.1 };
        let x = tick.at.round();
        let _ = writeln!(
            body,
            r#"<path d="M{x} {}V{bottom}" stroke="{TEXT}" stroke-opacity="{opacity}"/>"#,
            plot.top
        );
        if !tick.label.is_empty() {
            let _ = writeln!(
                body,
                r#"<text x="{x}" y="{}" fill="{MUTED}" font-size="13" text-anchor="middle">{}</text>"#,
                bottom + 20.0,
                tick.label
            );
        }
    }
    for tick in &axes.y {
        let opacity = if tick.major { 0.16 } else { 0.06 };
        let y = tick.at.round();
        let _ = writeln!(
            body,
            r#"<path d="M{} {y}H{right}" stroke="{TEXT}" stroke-opacity="{opacity}"/>"#,
            plot.left
        );
        if !tick.label.is_empty() {
            let _ = writeln!(
                body,
                r#"<text x="{}" y="{}" fill="{MUTED}" font-size="13" text-anchor="end">{}</text>"#,
                plot.left - 8.0,
                y + 4.5,
                tick.label
            );
        }
    }
    for line in lines {
        let _ = writeln!(
            body,
            r#"<path d="{}" fill="none" stroke="{}" stroke-linejoin="round" {}/>"#,
            path(plot, &plot.line(line.curve.levels())),
            line.color,
            stroke(line)
        );
    }

    // One entry for each headphone or target, in two columns.
    let mut named: Vec<Vec<&Line>> = Vec::new();
    for line in lines {
        match named.iter_mut().find(|group| group[0].key == line.key) {
            Some(group) => group.push(line),
            None => named.push(vec![line]),
        }
    }
    let top = bottom + 52.0;
    let column = (WIDTH - 2.0 * MARGIN) / 2.0;
    let rows = named.len().div_ceil(2);
    for (index, group) in named.iter().enumerate() {
        let line = group[0];
        let x = MARGIN + column * (index / rows.max(1)) as f64;
        let y = top + ROW * (index % rows.max(1)) as f64;
        // Left and right have different colours. Broken lines are too short to be divided.
        let colors = match line.stroke {
            Stroke::Solid => &group[..group.len().min(4)],
            _ => &group[..1],
        };
        let length = 32.0 / colors.len() as f64;
        for (n, part) in colors.iter().enumerate() {
            let _ = writeln!(
                body,
                r#"<path d="M{} {}h{length}" fill="none" stroke="{}" {}/>"#,
                x + length * n as f64,
                y - 5.0,
                part.color,
                stroke(line)
            );
        }
        let _ = writeln!(
            body,
            r#"<text x="{}" y="{y}" fill="{TEXT}" font-size="15">{}</text>"#,
            x + 42.0,
            escape(&shorten(&line.title, NAME))
        );
    }
    let mut y = top + ROW * rows as f64;
    for credit in credits {
        y += 6.0;
        let _ = writeln!(
            body,
            r#"<text x="{MARGIN}" y="{y}" fill="{MUTED}" font-size="13">{}</text>"#,
            escape(&shorten(credit, 2 * NAME))
        );
        y += 14.0;
    }
    let height = (y + MARGIN - 10.0).round();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" viewBox="0 0 {WIDTH} {height}" font-family="sans-serif">
<rect width="{WIDTH}" height="{height}" fill="{BACKGROUND}"/>
{body}</svg>
"#
    )
}

impl Session {
    /// The graph as it is shown now, with a remark below it.
    fn picture(&self, note: &str) -> String {
        let mut plot = self.plot();
        [plot.left, plot.top, plot.width, plot.height] = AREA;
        let mut credits: Vec<String> = Vec::new();
        if !note.is_empty() {
            credits.push(note.to_owned());
        }
        let editor = self.editor.iter().map(|editor| &editor.parent);
        let on_page = |key: Key| self.graph.lines.iter().any(|line| line.key == key);
        for item in self
            .graph
            .items
            .iter()
            .chain(editor)
            .filter(|i| !i.is_own())
        {
            let repo = &item.repo.repo;
            let address = repo.url.as_str().trim_start_matches("https://");
            let credit = match repo.url.scheme() {
                "http" | "https" => format!("{}: {}", repo.name, address.trim_end_matches('/')),
                _ => continue,
            };
            if on_page(item.key) && !credits.contains(&credit) {
                credits.push(credit);
            }
        }
        svg(&self.graph.lines, &plot, &credits)
    }

    /// Writes the graph to an SVG or PNG file, as its name says.
    pub(crate) fn export_image(&mut self, file: &str, note: &str) {
        let path = local_path(file);
        let picture = self.picture(note);
        let ending = path.extension().and_then(|e| e.to_str());
        let result = if ending.is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            std::fs::write(&path, picture)
        } else {
            (self.render)(&picture, &path)
        };
        let name = path.display().to_string();
        match result {
            Ok(()) => self.say(Tone::Good, Text::with(text::IMAGE_SAVED, &[&name])),
            Err(error) => {
                let text = Text::with(text::FILE_ERROR, &[&name, &error.to_string()]);
                let again = Action::ExportImage {
                    file: file.to_owned(),
                    note: note.to_owned(),
                };
                self.say_with(Tone::Error, text, None, Some((text::TRY_AGAIN, again)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Look;
    use squig_core::plot::{Scale, Zoom};
    use squig_core::{Curve, Normalization};

    fn plot(zoom: Zoom) -> Plot {
        let look = Look {
            smoothing: 5.0,
            normalization: Normalization::Db(60.0),
            scale: Scale::Db40,
            zoom,
        };
        let [left, top, width, height] = AREA;
        Plot {
            left,
            top,
            width,
            height,
            freq: look.zoom.range(),
            level: look.scale.range(60.0),
        }
    }

    #[test]
    fn stays_inside_the_plot() {
        let plot = plot(Zoom::Bass);
        // Far above, inside, far below.
        let steep = Curve::flat(60.0).map(|f, v| v + 40.0 * (90.0 / f).log2());
        let points = plot.line(steep.levels());
        let text = path(&plot, &points);
        assert!(!text.is_empty());
        for pair in text.split(['M', 'L']).filter(|p| !p.is_empty()) {
            let (x, y) = pair.split_once(' ').unwrap();
            let (x, y): (f64, f64) = (x.parse().unwrap(), y.parse().unwrap());
            assert!(x >= plot.left - 0.1 && x <= plot.left + plot.width + 0.1);
            assert!(y >= plot.top - 0.1 && y <= plot.top + plot.height + 0.1);
        }
        assert_eq!(text.matches('M').count(), 1);
    }

    #[test]
    fn writes_names_safely() {
        let name = format!("A & B <\"C\"> {}", "long ".repeat(40));
        let line = Line::new(1, name, "#00aaff".to_owned(), Curve::flat(60.0));
        let text = svg(&[line], &plot(Zoom::Full), &["Site & Co: a.org".to_owned()]);
        assert!(text.contains("A &amp; B &lt;&quot;C&quot;&gt; long"));
        assert!(text.contains("…</text>"));
        assert!(text.contains("Site &amp; Co: a.org"));
        assert!(!text.contains("B <"));
    }
}
