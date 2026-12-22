// SPDX-License-Identifier: GPL-3.0-or-later
//! The curves on the graph and how they are drawn.

use crate::average::Average;
use crate::text::Text;
use serde::{Deserialize, Serialize};
use squig_core::color::curve_color;
use squig_core::curve::has_imbalance;
use squig_core::customize::Values;
use squig_core::grid::nearest_index;
use squig_core::labels::{self, Label};
use squig_core::plot::{Plot, Scale, Tick, Zoom};
use squig_core::smooth::Smoother;
use squig_core::{Band, Curve, Normalization, filter, grid};
use squig_repo::phonebook::{Phone, Samples};
use squig_repo::{Channel, OpenRepo, Variant};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Identifies a curve for as long as the app runs.
pub type Key = u32;

/// Key of the equalized curve. There is only one.
pub const EQ_KEY: Key = 0;

/// How close the pointer must be to a curve, in pixels.
const REACH: f64 = 30.0;

#[derive(Debug, Clone)]
pub enum Kind {
    Phone {
        phone: Phone,
        variant: usize,
    },
    Target,
    /// The range of sound that most people like, around the target that the item is named after.
    Bounds,
}

/// A target that is subtracted from a measurement.
#[derive(Debug, Clone)]
pub struct Compensation {
    pub name: String,
    /// Missing until it is loaded.
    pub curve: Option<Curve>,
}

/// What is drawn as a straight line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Baseline {
    Curve(Key),
    /// A target without its adjustments.
    Plain(Key),
}

impl Baseline {
    pub fn key(self) -> Key {
        match self {
            Self::Curve(key) | Self::Plain(key) => key,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Load {
    Loading,
    Ready(Vec<Channel>),
    Failed(Text),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Both,
    Average,
    Left,
    Right,
}

/// Which of several measurements of one headphone to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sample {
    Average,
    All,
    #[serde(untagged)]
    One(usize),
}

/// A headphone or target on the graph.
#[derive(Debug, Clone)]
pub struct Item {
    pub key: Key,
    pub kind: Kind,
    pub name: String,
    pub repo: Arc<OpenRepo>,
    /// Address of a target on this computer. Missing if the repo has the target.
    pub file: Option<String>,
    /// Number that the colour is made from. Negative for targets.
    pub color: i32,
    pub load: Load,
    /// Values of a target that can be adjusted.
    pub adjustments: Option<Values>,
    pub compensation: Option<Compensation>,
    pub side: Side,
    pub sample: Sample,
    pub offset: f64,
    pub hidden: bool,
    pub pinned: bool,
    /// Number of the newest request for the measurement.
    pub request: u32,
    prepared: Prepared,
}

/// What stays the same until the measurement, the smoothing or the normalisation changes.
#[derive(Debug, Clone, Default)]
struct Prepared {
    channels: Vec<Measured>,
    norm: f64,
    imbalance: bool,
    /// The target without its adjustments, at the level where it would be drawn.
    plain: Option<Curve>,
}

/// The smoothed samples of one side: -1 is left, 1 is right, 0 is neither.
#[derive(Debug, Clone)]
struct Measured {
    side: f64,
    samples: Vec<Curve>,
}

/// One curve to draw, without its offset.
struct Trace {
    side: f64,
    suffix: String,
    curve: Curve,
}

/// What the user chose for all curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub smoothing: f64,
    pub normalization: Normalization,
    pub scale: Scale,
    pub zoom: Zoom,
}

impl Look {
    /// The level around which curves lie.
    pub fn middle(&self) -> f64 {
        match self.normalization {
            Normalization::Db(phon) => phon,
            Normalization::Hz(_) => 60.0,
        }
    }
}

impl Item {
    pub fn new(key: Key, kind: Kind, name: String, repo: Arc<OpenRepo>, color: i32) -> Self {
        Self {
            key,
            kind,
            name,
            repo,
            file: None,
            color,
            load: Load::Loading,
            adjustments: None,
            compensation: None,
            side: Side::Both,
            sample: Sample::Average,
            offset: 0.0,
            hidden: false,
            pinned: false,
            request: 0,
            prepared: Prepared::default(),
        }
    }

    pub fn is_target(&self) -> bool {
        matches!(self.kind, Kind::Target)
    }

    pub fn variant(&self) -> Option<&Variant> {
        match &self.kind {
            Kind::Phone { phone, variant } => phone.variants.get(*variant),
            Kind::Target | Kind::Bounds => None,
        }
    }

    /// Whether the measurement is on this computer and not in the repo.
    pub fn is_own(&self) -> bool {
        self.file.is_some() || self.variant().is_some_and(|v| v.samples == Samples::Own)
    }

    /// The name with the adjustments.
    pub fn label(&self) -> String {
        if matches!(self.kind, Kind::Bounds) {
            return "Preference Bounds".to_owned();
        }
        let describe = |values| self.repo.config.customizer.describe(values);
        match self.adjustments.as_ref().map(describe) {
            Some(values) if !values.is_empty() => format!("{} ({values})", self.name),
            _ => self.name.clone(),
        }
    }

    /// Whether both show the same measurement.
    pub fn is_same(&self, other: &Item) -> bool {
        self.repo.repo.id == other.repo.repo.id
            && self.is_target() == other.is_target()
            && match (self.variant(), other.variant()) {
                (Some(a), Some(b)) => a.file == b.file,
                _ => self.name == other.name,
            }
    }

    /// Smooths and normalises the measurement.
    pub fn prepare(&mut self, look: &Look) {
        let Load::Ready(channels) = &self.load else {
            self.prepared = Prepared::default();
            return;
        };
        let smoother = Smoother::new(look.smoothing, self.repo.config.smoothing_scale);
        let subtracted = self.compensation.as_ref().and_then(|c| c.curve.as_ref());
        let change = |raw: &Curve| {
            let raw = match subtracted {
                Some(curve) => raw.minus(curve),
                None => raw.clone(),
            };
            match &self.adjustments {
                Some(values) => self.repo.config.customizer.apply(&raw, values),
                None => raw,
            }
        };
        let plain = self.adjustments.as_ref().and_then(|_| {
            let samples = channels.iter().flat_map(|channel| &channel.samples);
            let samples: Vec<Curve> = samples.map(|raw| smoother.apply(raw)).collect();
            let norm = look.normalization.offset(&samples);
            Some(Curve::average(&samples)?.shifted(norm))
        });
        let channels: Vec<Measured> = channels
            .iter()
            .map(|channel| Measured {
                side: match channel.side.as_str() {
                    "L" => -1.0,
                    "R" => 1.0,
                    _ => 0.0,
                },
                samples: channel
                    .samples
                    .iter()
                    .map(|raw| smoother.apply(&change(raw)))
                    .collect(),
            })
            .collect();
        let all: Vec<Curve> = channels.iter().flat_map(|c| c.samples.clone()).collect();
        let side = |wanted: f64| {
            let channel = channels.iter().find(|c| c.side == wanted)?;
            Curve::average(&channel.samples)
        };
        self.prepared = Prepared {
            norm: look.normalization.offset(&all),
            imbalance: side(-1.0)
                .zip(side(1.0))
                .is_some_and(|(l, r)| has_imbalance(&l, &r, self.repo.config.imbalance)),
            channels,
            plain,
        };
    }

    pub fn has_both_sides(&self) -> bool {
        let has = |side: f64| self.prepared.channels.iter().any(|c| c.side == side);
        has(-1.0) && has(1.0)
    }

    pub fn sample_count(&self) -> usize {
        let counts = self.prepared.channels.iter().map(|c| c.samples.len());
        counts.max().unwrap_or(0)
    }

    pub fn has_imbalance(&self) -> bool {
        self.prepared.imbalance
    }

    pub fn norm(&self) -> f64 {
        self.prepared.norm
    }

    /// The average of what is drawn, at the level of the measurement.
    pub fn shown(&self) -> Option<Curve> {
        let traces = self.traces();
        let average = Curve::average(traces.iter().map(|trace| &trace.curve))?;
        Some(average.shifted(-self.offset - self.prepared.norm))
    }

    /// The part of a file name that says what [`Item::shown`] is of.
    pub fn shown_part(&self) -> &'static str {
        match (self.side, self.prepared.channels.as_slice()) {
            _ if self.is_target() => "Target",
            (_, [only]) if only.side < 0.0 => "L",
            (_, [only]) if only.side > 0.0 => "R",
            (Side::Left, _) if self.has_both_sides() => "L",
            (Side::Right, _) if self.has_both_sides() => "R",
            _ => "AVG",
        }
    }

    /// The average of everything measured, at the level where it is drawn.
    pub fn average(&self) -> Option<Curve> {
        let all = self.prepared.channels.iter().flat_map(|c| &c.samples);
        Some(Curve::average(all)?.shifted(self.offset + self.prepared.norm))
    }

    /// A target without its adjustments, at the level where it would be drawn.
    pub fn plain(&self) -> Option<Curve> {
        Some(self.prepared.plain.as_ref()?.shifted(self.offset))
    }

    fn traces(&self) -> Vec<Trace> {
        let shown = |channel: &&Measured| match self.side {
            Side::Left if self.has_both_sides() => channel.side < 0.0,
            Side::Right if self.has_both_sides() => channel.side > 0.0,
            _ => true,
        };
        let channels: Vec<&Measured> = self.prepared.channels.iter().filter(shown).collect();
        let samples = self.sample_count();
        // Every group of curves becomes one line.
        let numbers: Vec<Option<usize>> = match self.sample {
            Sample::Average => vec![None],
            Sample::All if samples > 1 => (0..samples).map(Some).collect(),
            Sample::All => vec![None],
            Sample::One(number) => vec![Some(number)],
        };
        let one_line = self.side == Side::Average;
        let groups: Vec<Vec<&Measured>> = if one_line {
            vec![channels]
        } else {
            channels.into_iter().map(|c| vec![c]).collect()
        };
        let mut traces = Vec::new();
        for group in &groups {
            for &number in &numbers {
                let curves = group.iter().flat_map(|channel| match number {
                    // A side with fewer samples than the other shows its last one.
                    Some(n) => {
                        let last = channel.samples.len().saturating_sub(1);
                        &channel.samples[n.min(last)..=n.min(last)]
                    }
                    None => &channel.samples[..],
                });
                let Some(curve) = Curve::average(curves) else {
                    continue;
                };
                let side = match group.as_slice() {
                    [channel] if !one_line => channel.side,
                    _ => 0.0,
                };
                let letter = match side {
                    s if s < 0.0 => "L",
                    s if s > 0.0 => "R",
                    _ => "",
                };
                let several = self.sample == Sample::All && samples > 1;
                let number = number.filter(|_| several || samples > 1);
                let suffix = match number {
                    Some(n) => format!("{letter}{}", n + 1),
                    None => letter.to_owned(),
                };
                // Samples of one side get neighbouring colours.
                let spread = match number {
                    Some(n) if several => (n as f64 + 0.5) / samples as f64 - 0.5,
                    _ => 0.0,
                };
                traces.push(Trace {
                    side: side + spread,
                    suffix,
                    curve: curve.shifted(self.offset + self.prepared.norm),
                });
            }
        }
        traces
    }

    pub fn color(&self) -> String {
        curve_color(self.color, 0.0).hex()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stroke {
    Solid,
    Dashed,
    /// Only for the preference bounds, which are not a curve of their own.
    Dotted,
}

/// How much a line stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    Dim,
    Normal,
    Strong,
}

/// A line as drawn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub key: Key,
    pub name: String,
    /// The name without the side or sample.
    pub title: String,
    pub color: String,
    pub stroke: Stroke,
    pub weight: Weight,
    /// Changes whenever the points change.
    pub revision: u32,
    #[serde(skip)]
    pub curve: Curve,
    #[serde(skip)]
    pub points: Vec<(f64, f64)>,
}

impl Line {
    pub fn new(key: Key, name: String, color: String, curve: Curve) -> Self {
        Self {
            key,
            title: name.clone(),
            name,
            color,
            stroke: Stroke::Solid,
            weight: Weight::Normal,
            revision: 0,
            curve,
            points: Vec::new(),
        }
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    pub fn dashed(mut self) -> Self {
        self.stroke = Stroke::Dashed;
        self
    }
}

/// All lines of a headphone or target.
pub fn item_lines(item: &Item) -> Vec<Line> {
    item.traces()
        .into_iter()
        .map(|trace| {
            let mut name = item.label();
            if !trace.suffix.is_empty() {
                name = format!("{name} ({})", trace.suffix);
            }
            let color = curve_color(item.color, trace.side).hex();
            let line = Line {
                title: item.label(),
                ..Line::new(item.key, name, color, trace.curve)
            };
            match item.kind {
                Kind::Phone { .. } => line,
                Kind::Target => line.dashed(),
                Kind::Bounds => Line {
                    stroke: Stroke::Dotted,
                    color: item.color(),
                    ..line
                },
            }
        })
        .collect()
}

/// What an EQ adds to a smoothed curve.
///
/// Smoothing is linear and an average moves with its parts, so this gives the same result as smoothing and
/// averaging every equalized channel.
pub fn eq_response(bands: &[Band], sample_rate: f64, smoothing: f64, scale: f64) -> Curve {
    let response = Curve::new(filter::response(grid(), bands, sample_rate));
    Smoother::new(smoothing, scale).apply(&response)
}

/// The items on *Browse* and the geometry of the graph.
#[derive(Debug, Default)]
pub struct Graph {
    pub items: Vec<Item>,
    pub bounds: Option<Item>,
    /// The average of all headphones, if it is wanted.
    pub average: Option<Average>,
    pub baseline: Option<Baseline>,
    /// The target whose adjustments are shown.
    pub adjusting: Option<Key>,
    /// Left, top, width and height of the plot in pixels.
    pub area: [f64; 4],
    /// Room that a number below the graph needs.
    pub label_width: f64,
    pub zoom: Zoom,
    /// The lines as they were last drawn.
    pub lines: Vec<Line>,
    /// Width and height of each curve's name, measured by the interface.
    pub label_sizes: BTreeMap<String, (f64, f64)>,
    revision: u32,
}

/// A name next to its curve.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tag {
    pub name: String,
    pub color: String,
    pub x: f64,
    pub y: f64,
}

impl Graph {
    pub fn get(&self, key: Key) -> Option<&Item> {
        self.items.iter().find(|i| i.key == key)
    }

    pub fn phones(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| !i.is_target())
    }

    /// The lowest colour number that is not in use. Targets count down from -1.
    pub fn free_color(&self, is_target: bool, also_used: &[i32]) -> i32 {
        let average = self.average.as_ref().and_then(|average| average.color);
        let used = |n: i32| {
            also_used.contains(&n) || average == Some(n) || self.items.iter().any(|i| i.color == n)
        };
        if is_target {
            (1..).map(|n: i32| -n).find(|&n| !used(n)).unwrap_or(-1)
        } else {
            (0..).find(|&n| !used(n)).unwrap_or(0)
        }
    }

    /// The target that the user adjusts: the chosen one or the newest.
    pub fn adjusted(&self) -> Option<&Item> {
        let can_adjust = |item: &&Item| item.adjustments.is_some();
        let chosen = self.adjusting.and_then(|key| self.get(key));
        chosen
            .filter(can_adjust)
            .or_else(|| self.items.iter().rev().find(can_adjust))
    }

    pub fn remove(&mut self, key: Key) {
        self.items.retain(|i| i.key != key);
        self.tidy();
    }

    /// Several headphones are shown as averages, a single one with both sides.
    pub fn tidy(&mut self) {
        let several = self.phones().count() > 1;
        self.average = self.average.take().filter(|_| several);
        let average = self.average.as_ref().map(|average| average.key);
        let shown = |key: Key| key == EQ_KEY || average == Some(key) || self.get(key).is_some();
        self.baseline = match self.baseline {
            Some(baseline) if shown(baseline.key()) => Some(baseline),
            Some(Baseline::Plain(_)) => self.adjusted().map(|item| Baseline::Plain(item.key)),
            _ => None,
        };
        let (from, to) = if several {
            (Side::Both, Side::Average)
        } else {
            (Side::Average, Side::Both)
        };
        for item in self.items.iter_mut().filter(|i| !i.is_target()) {
            if item.side == from {
                item.side = to;
            }
        }
    }

    pub fn plot(&self, look: &Look, has_baseline: bool) -> Plot {
        let center = if has_baseline { 0.0 } else { look.middle() };
        let [left, top, width, height] = self.area;
        Plot {
            left,
            top,
            width: width.max(1.0),
            height: height.max(1.0),
            freq: look.zoom.range(),
            level: look.scale.range(center),
        }
    }

    /// Takes over new lines. A line whose points are the same keeps its revision.
    pub fn draw(&mut self, mut lines: Vec<Line>, plot: &Plot) {
        for (i, line) in lines.iter_mut().enumerate() {
            line.points = plot.line(line.curve.levels());
            line.revision = match self.lines.get(i) {
                Some(old) if old.points == line.points => old.revision,
                _ => {
                    self.revision += 1;
                    self.revision
                }
            };
        }
        self.lines = lines;
    }
}

/// The names of all curves, each in a free place near its lines.
pub fn tags(lines: &[Line], sizes: &BTreeMap<String, (f64, f64)>, plot: &Plot) -> Vec<Tag> {
    let mut names: Vec<(Tag, Label)> = Vec::new();
    let mut keys: Vec<Key> = Vec::new();
    for line in lines.iter().filter(|line| line.stroke != Stroke::Dotted) {
        let curve = line.curve.levels().to_vec();
        if let Some(index) = keys.iter().position(|key| *key == line.key) {
            names[index].1.curves.push(curve);
            continue;
        }
        let Some(&(width, height)) = sizes.get(&line.title) else {
            continue;
        };
        keys.push(line.key);
        let tag = Tag {
            name: line.title.clone(),
            color: line.color.clone(),
            x: 0.0,
            y: 0.0,
        };
        let label = Label {
            curves: vec![curve],
            width,
            height,
        };
        names.push((tag, label));
    }
    let (mut tags, labels): (Vec<Tag>, Vec<Label>) = names.into_iter().unzip();
    for (tag, (x, y)) in tags.iter_mut().zip(labels::place(plot, &labels)) {
        let (width, height) = sizes.get(&tag.name).copied().unwrap_or_default();
        tag.x = x.clamp(plot.left, (plot.left + plot.width - width).max(plot.left));
        tag.y = y.clamp(plot.top, (plot.top + plot.height - height).max(plot.top));
    }
    tags
}

/// The levels at the pointer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readout {
    pub x: f64,
    pub frequency: String,
    /// Highest level first.
    pub levels: Vec<Level>,
    /// The curve under the pointer.
    pub nearest: Option<Key>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Level {
    pub name: String,
    pub color: String,
    pub level: f64,
}

/// What the graph shows at a point, or `None` outside of it.
pub fn readout(lines: &[Line], plot: &Plot, x: f64, y: f64) -> Option<Readout> {
    let inside = (plot.left..=plot.left + plot.width).contains(&x)
        && (plot.top..=plot.top + plot.height).contains(&y);
    if !inside {
        return None;
    }
    let index = nearest_index(plot.freq_at(x));
    let frequency = grid()[index];
    let distance = |line: &Line| (plot.y(line.curve.levels()[index]) - y).abs();
    let lines = || lines.iter().filter(|line| line.stroke != Stroke::Dotted);
    let nearest = lines()
        .filter(|line| distance(line) <= REACH)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .map(|line| line.key);
    let mut levels: Vec<Level> = lines()
        .map(|line| Level {
            name: line.name.clone(),
            color: line.color.clone(),
            level: (line.curve.levels()[index] * 10.0).round() / 10.0 + 0.0,
        })
        .collect();
    levels.sort_by(|a, b| b.level.total_cmp(&a.level));
    Some(Readout {
        x: plot.x(frequency),
        frequency: format!("{frequency:.0} Hz"),
        levels,
        nearest,
    })
}

/// The grid behind the curves.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Axes {
    pub x: Vec<Tick>,
    pub y: Vec<Tick>,
}

impl Axes {
    /// `label_width` is the room that a frequency needs. Labels that would touch others are left out.
    pub fn new(plot: &Plot, label_width: f64) -> Self {
        let mut x = plot.frequency_ticks();
        let mut taken: Vec<f64> = x.iter().filter(|t| t.major).map(|t| t.at).collect();
        for tick in x.iter_mut().filter(|t| !t.major) {
            if taken.iter().all(|at| (at - tick.at).abs() >= label_width) {
                taken.push(tick.at);
            } else {
                tick.label.clear();
            }
        }
        Self {
            x,
            y: plot.level_ticks(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use squig_core::FilterKind;
    use squig_repo::{PhoneBook, Repo, RepoConfig};

    const LOOK: Look = Look {
        smoothing: 5.0,
        normalization: Normalization::Db(60.0),
        scale: Scale::Db40,
        zoom: Zoom::Full,
    };

    fn curve(tilt: f64) -> Curve {
        Curve::flat(80.0).map(|f, v| v + tilt * (f / 1000.0).log2() + (f / 700.0).sin())
    }

    fn item(channels: &[(&str, &[f64])]) -> Item {
        let repo = OpenRepo::with(
            Repo::from_address("example.org").unwrap(),
            RepoConfig::default(),
            PhoneBook::default(),
        );
        let kind = Kind::Phone {
            phone: Phone::default(),
            variant: 0,
        };
        let mut item = Item::new(1, kind, "A".to_owned(), Arc::new(repo), 0);
        let channels = channels.iter().map(|(side, tilts)| Channel {
            side: (*side).to_owned(),
            samples: tilts.iter().map(|&t| curve(t)).collect(),
        });
        item.load = Load::Ready(channels.collect());
        item.prepare(&LOOK);
        item
    }

    fn names(item: &Item) -> Vec<String> {
        item_lines(item).into_iter().map(|l| l.name).collect()
    }

    #[test]
    fn shows_sides_and_samples() {
        let mut item = item(&[("L", &[0.0, 0.2]), ("R", &[-0.2, 0.1])]);
        assert_eq!(names(&item), ["A (L)", "A (R)"]);
        item.side = Side::Average;
        assert_eq!(names(&item), ["A"]);
        item.sample = Sample::All;
        assert_eq!(names(&item), ["A (1)", "A (2)"]);
        item.side = Side::Both;
        assert_eq!(names(&item), ["A (L1)", "A (L2)", "A (R1)", "A (R2)"]);
        item.side = Side::Right;
        item.sample = Sample::One(1);
        assert_eq!(names(&item), ["A (R2)"]);
        let colors: Vec<_> = item_lines(&item).into_iter().map(|l| l.color).collect();
        assert_ne!(colors[0], item.color());
    }

    #[test]
    fn a_single_channel_is_always_shown() {
        let mut item = item(&[("L", &[0.0])]);
        for side in [Side::Both, Side::Average, Side::Left, Side::Right] {
            item.side = side;
            assert_eq!(item_lines(&item).len(), 1, "{side:?}");
        }
        assert!(!item.has_both_sides());
    }

    #[test]
    fn eq_response_equals_smoothing_every_channel() {
        let item = item(&[("L", &[0.0]), ("R", &[-1.0])]);
        let bands = [
            Band::new(FilterKind::Peak, 3000.0, -6.0, 4.0),
            Band::new(FilterKind::LowShelf, 100.0, 5.0, 0.7),
        ];
        let smoother = Smoother::new(5.0, 1.0);
        let direct: Vec<Curve> = [0.0, -1.0]
            .iter()
            .map(|&t| smoother.apply(&curve(t).with_eq(&bands, 48000.0)))
            .collect();
        let direct = Curve::average(&direct).unwrap().shifted(item.prepared.norm);
        let short = item
            .average()
            .unwrap()
            .plus(&eq_response(&bands, 48000.0, 5.0, 1.0));
        for (a, b) in direct.levels().iter().zip(short.levels()) {
            assert!((a - b).abs() < 1e-6, "{a} {b}");
        }
    }

    #[test]
    fn reads_levels_at_the_pointer() {
        let mut graph = Graph {
            area: [10.0, 10.0, 700.0, 300.0],
            ..Graph::default()
        };
        let plot = graph.plot(&LOOK, false);
        let line = |key, level| Line::new(key, format!("{key}"), String::new(), Curve::flat(level));
        graph.draw(vec![line(1, 60.0), line(2, 65.0)], &plot);
        let (x, y) = (plot.x(1000.0), plot.y(64.8));
        let found = readout(&graph.lines, &plot, x, y).unwrap();
        assert_eq!(found.nearest, Some(2));
        assert_eq!(found.levels[0].level, 65.0);
        assert!(found.frequency.starts_with("99") || found.frequency.starts_with("100"));
        assert_eq!(readout(&graph.lines, &plot, x, 400.0), None);
        let revisions = |g: &Graph| -> Vec<u32> { g.lines.iter().map(|l| l.revision).collect() };
        let before = revisions(&graph);
        graph.draw(vec![line(1, 60.0), line(2, 66.0)], &plot);
        let after = revisions(&graph);
        assert_eq!(before[0], after[0]);
        assert_ne!(before[1], after[1]);
    }
}
