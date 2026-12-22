// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading a site's configuration, which is a JavaScript file.
//!
//! The file is parsed but never run. Only plain values are read: strings, numbers, booleans, lists and
//! objects. Anything that would have to be computed counts as missing.

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrayExpressionElement, AssignmentTarget, BindingPattern, Expression, ObjectPropertyKind,
    PropertyKey, Statement,
};
use oxc_parser::Parser;
use oxc_span::SourceType;
use serde_json::{Map, Value};
use squig_core::Normalization;
use squig_core::customize::{
    self, BASS, Control, Customizer, EAR, Preset, Shape, TILT, TREBLE, Values,
};
use squig_core::plot::Scale;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    CrinGraph,
    ModernGraphTool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroup {
    pub name: String,
    /// Names without the word "Target" at the end.
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bounds {
    pub folder: String,
    pub name: String,
    pub shown_at_start: bool,
}

/// What a site's configuration says, with the website's defaults for everything else.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoConfig {
    pub engine: Engine,
    /// Put in front of the name of a measurement file.
    pub phone_folder: String,
    /// Folders to look for targets in, best guess first.
    pub target_folders: Vec<String>,
    pub phone_book: String,
    pub channels: Vec<String>,
    pub samples: u32,
    pub smoothing_scale: f64,
    pub normalization: Normalization,
    pub imbalance: f64,
    pub scale: Scale,
    /// Models and targets that the site shows first. Targets end in " Target".
    pub initial: Vec<String>,
    pub targets: Vec<TargetGroup>,
    /// The targets that can be adjusted, such as *Custom tilt* on the website.
    pub customizer: Customizer,
    /// Whether an adjusted target without its adjustments becomes the baseline.
    pub plain_baseline: bool,
    /// Targets that can be subtracted from a measurement.
    pub compensations: Vec<String>,
    pub diffuse_field: Option<String>,
    pub bounds: Option<Bounds>,
    /// Whether the site lets people save its curves.
    pub downloads: bool,
    /// The site's description of its measurement rig, if it has one.
    pub rig: Option<String>,
}

impl Default for RepoConfig {
    fn default() -> Self {
        Self {
            engine: Engine::CrinGraph,
            phone_folder: "data/".into(),
            target_folders: vec!["data/".into(), "data/targets/".into()],
            phone_book: "data/phone_book.json".into(),
            channels: vec!["L".into(), "R".into()],
            samples: 1,
            smoothing_scale: 1.0,
            normalization: Normalization::Db(60.0),
            imbalance: 5.0,
            scale: Scale::Db40,
            initial: Vec::new(),
            targets: Vec::new(),
            customizer: Customizer::default(),
            plain_baseline: false,
            compensations: Vec::new(),
            diffuse_field: None,
            bounds: None,
            downloads: false,
            rig: None,
        }
    }
}

impl RepoConfig {
    pub fn parse(source: &str) -> Self {
        let values = read_values(source);
        match values
            .get("CONFIG")
            .or_else(|| values.get("GRAPHTOOL_CONFIG"))
        {
            Some(config) if config.get("PATH").is_some() => Self::modern(config),
            _ => Self::cringraph(&values),
        }
    }

    fn cringraph(values: &Map<String, Value>) -> Self {
        let mut config = Self::default();
        let text = |name: &str| values.get(name).and_then(Value::as_str).map(str::to_owned);
        let number = |name: &str| values.get(name).and_then(as_number);

        if let Some(dir) = text("DIR") {
            config.phone_book = format!("{dir}phone_book.json");
            config.phone_folder = dir;
        }
        let dir = &config.phone_folder;
        config.target_folders = vec![dir.clone(), format!("{dir}targets/")];
        if let Some(book) = text("PHONE_BOOK") {
            config.phone_book = book;
        }
        if let Some(channels) = values.get("default_channels").map(strings)
            && !channels.is_empty()
        {
            config.channels = channels;
        }
        if let Some(samples) = number("num_samples") {
            config.samples = samples.clamp(1.0, 50.0) as u32;
        }
        if let Some(scale) = number("scale_smoothing").filter(|s| *s >= 0.0) {
            config.smoothing_scale = scale;
        }
        if let Some(limit) = number("max_channel_imbalance") {
            config.imbalance = limit;
        }
        let by_loudness =
            text("default_normalization").is_none_or(|n| n.trim().eq_ignore_ascii_case("db"));
        config.normalization = if by_loudness {
            Normalization::Db(number("default_norm_db").unwrap_or(60.0))
        } else {
            Normalization::Hz(number("default_norm_hz").unwrap_or(500.0))
        };
        config.scale = text("default_y_scale")
            .or_else(|| number("default_y_scale").map(|n| n.to_string()))
            .and_then(|s| Scale::from_config(&s))
            .unwrap_or_default();
        config.initial = values.get("init_phones").map(strings).unwrap_or_default();
        config.targets = values.get("targets").map(target_groups).unwrap_or_default();
        config.compensations = values.get("compTargets").map(strings).unwrap_or_default();
        config.diffuse_field = text("default_DF_name").filter(|n| !n.trim().is_empty());
        if let Some(base) = &config.diffuse_field {
            let mut names = values
                .get("tiltableTargets")
                .map(strings)
                .unwrap_or_default();
            // The first versions could only adjust this one.
            if names.is_empty() {
                names.push(base.clone());
            }
            let start = customize::values(&[
                (TILT, number("default_tilt").unwrap_or(0.0)),
                (BASS, number("default_bass_shelf").unwrap_or(0.0)),
                (EAR, number("default_ear").unwrap_or(0.0)),
                (TREBLE, number("default_treble").unwrap_or(0.0)),
            ]);
            config.customizer = Customizer {
                targets: names.into_iter().map(|n| (n, start.clone())).collect(),
                controls: customize::classic_controls(),
                presets: customize::classic_presets(),
                shared: true,
            };
        }
        config.plain_baseline = values
            .get("dfBaseline")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        config.bounds = text("preference_bounds_name")
            .filter(|n| !n.is_empty())
            .map(|name| Bounds {
                name,
                folder: text("preference_bounds_dir").unwrap_or_default(),
                shown_at_start: values
                    .get("preference_bounds_startup")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            });
        config.downloads = values
            .get("allowSquigDownload")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // Versions with these settings moved the targets to a folder of their own.
        if config.diffuse_field.is_some() || config.bounds.is_some() {
            config.target_folders.reverse();
        }
        config
    }

    fn modern(source: &Value) -> Self {
        let text = |path: &str| {
            source
                .pointer(path)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let folder = |path: &str, default: &str| {
            let folder = text(path).unwrap_or_else(|| default.to_owned());
            format!("{}/", folder.trim_end_matches('/'))
        };
        let targets = source
            .get("TARGET_MANIFEST")
            .map(|t| t.get("default").unwrap_or(t));
        let mut initial = source
            .get("INITIAL_PHONES")
            .map(strings)
            .unwrap_or_default();
        let initial_targets = source
            .get("INITIAL_TARGETS")
            .map(strings)
            .unwrap_or_default();
        initial.extend(
            initial_targets
                .iter()
                .map(|t| format!("{} Target", without_target(t))),
        );
        let customizer = source
            .get("TARGET_CUSTOMIZER")
            .map(modern_customizer)
            .unwrap_or_default();
        let hz = source
            .pointer("/NORMALIZATION/HZ_VALUE")
            .and_then(as_number)
            .unwrap_or(500.0);
        let by_frequency =
            text("/NORMALIZATION/TYPE").is_some_and(|t| t.eq_ignore_ascii_case("hz"));

        Self {
            engine: Engine::ModernGraphTool,
            phone_folder: folder("/PATH/PHONE_MEASUREMENT", "./data/phones"),
            target_folders: vec![folder("/PATH/TARGET_MEASUREMENT", "./data/target")],
            phone_book: text("/PATH/PHONE_BOOK").unwrap_or_else(|| "./data/phone_book.json".into()),
            normalization: if by_frequency {
                Normalization::Hz(hz)
            } else {
                Normalization::default()
            },
            scale: source
                .pointer("/VISUALIZATION/DEFAULT_Y_SCALE")
                .and_then(as_number)
                .and_then(|n| Scale::from_config(&n.to_string()))
                .unwrap_or_default(),
            initial,
            downloads: source
                .pointer("/DOWNLOAD/ENABLED")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            targets: targets.map(target_groups).unwrap_or_default(),
            diffuse_field: customizer.targets.first().map(|(name, _)| name.clone()),
            customizer,
            rig: text("/VISUALIZATION/RIG_DESCRIPTION").filter(|t| !t.trim().is_empty()),
            ..Self::default()
        }
    }

    /// Whether a target with this name is on the site's list.
    pub fn has_target(&self, name: &str) -> bool {
        self.targets
            .iter()
            .any(|g| g.targets.iter().any(|t| t == name))
    }
}

/// Cuts " Target" from the end of a name.
pub fn without_target(name: &str) -> &str {
    let cut = name.len().saturating_sub(" target".len());
    match name.get(cut..) {
        Some(end) if end.eq_ignore_ascii_case(" target") => &name[..cut],
        _ => name,
    }
}

fn as_number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        other => other.as_f64(),
    };
    number.filter(|n: &f64| n.is_finite())
}

/// A list of non-empty strings, or a single one.
fn strings(value: &Value) -> Vec<String> {
    let items = match value {
        Value::Array(items) => items.as_slice(),
        single => std::slice::from_ref(single),
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

fn target_groups(value: &Value) -> Vec<TargetGroup> {
    let Value::Array(groups) = value else {
        return Vec::new();
    };
    groups
        .iter()
        .map(|group| TargetGroup {
            name: group
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            targets: group.get("files").map(strings).unwrap_or_default(),
        })
        .filter(|group| !group.targets.is_empty())
        .collect()
}

/// The filters, presets and first values that modernGraphTool sites define for their targets.
fn modern_customizer(source: &Value) -> Customizer {
    let list = |name: &str| source.get(name).and_then(Value::as_array);
    let name = |entry: &Value| Some(entry.get("name")?.as_str()?.to_owned());
    let gains = |entry: &Value| -> Values {
        let filter = entry.get("filter").and_then(Value::as_object);
        let gains = filter.into_iter().flatten();
        gains
            .filter_map(|(id, gain)| Some((id.clone(), as_number(gain).filter(|g| *g != 0.0)?)))
            .collect()
    };
    let control = |entry: &Value| {
        let shape = if entry.get("type")?.as_str()? == "TILT" {
            Shape::Tilt
        } else {
            Shape::Filter {
                kind: serde_json::from_value(entry.get("type")?.clone()).ok()?,
                freq: as_number(entry.get("freq")?).filter(|f| *f > 0.0)?,
                q: as_number(entry.get("q")?).filter(|q| *q > 0.0)?,
            }
        };
        Some(Control {
            id: entry.get("id")?.as_str()?.to_owned(),
            // "Tilt (dB/oct)" without the unit, which is shown with the value.
            name: name(entry)?.split(" (").next()?.to_owned(),
            shape,
        })
    };
    let first_values = |target: &str| {
        let is_this = |entry: &&Value| name(entry).is_some_and(|n| without_target(&n) == target);
        let entry = list("INITIAL_TARGET_FILTERS").and_then(|all| all.iter().find(is_this));
        entry.map(gains).unwrap_or_default()
    };
    let targets = source.get("CUSTOMIZABLE_TARGETS").map(strings);
    Customizer {
        targets: targets
            .unwrap_or_default()
            .iter()
            .map(|t| without_target(t).to_owned())
            .map(|target| (target.clone(), first_values(&target)))
            .collect(),
        controls: match list("FILTERS") {
            Some(filters) => filters.iter().filter_map(control).collect(),
            None => customize::modern_controls(),
        },
        presets: match list("FILTER_PRESET") {
            Some(presets) => presets
                .iter()
                .filter_map(|entry| {
                    Some(Preset {
                        name: name(entry)?,
                        values: gains(entry),
                    })
                })
                .collect(),
            None => customize::modern_presets(),
        },
        shared: false,
    }
}

/// Finds the configuration script of a page: the first one whose file name contains `config`.
pub fn config_script(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(start) = lower[from..].find("<script").map(|i| from + i) {
        let end = lower[start..].find('>').map_or(lower.len(), |i| start + i);
        from = end;
        let Some(address) = attribute(&html[start..end], &lower[start..end], "src") else {
            continue;
        };
        let path = address.split(['?', '#']).next().unwrap_or_default();
        let file = path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if file.contains("config") && file.ends_with(".js") {
            return Some(address);
        }
    }
    None
}

fn attribute(tag: &str, lower: &str, name: &str) -> Option<String> {
    let mut from = 0;
    loop {
        let at = from + lower[from..].find(name)?;
        from = at + name.len();
        let is_separate =
            lower[..at].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\'');
        let rest = tag[from..].trim_start();
        let Some(value) = rest.strip_prefix('=').filter(|_| is_separate) else {
            continue;
        };
        let value = value.trim_start();
        let quoted = |quote: char| {
            value
                .strip_prefix(quote)
                .and_then(|v| v.split(quote).next())
        };
        let value = quoted('"')
            .or_else(|| quoted('\''))
            .or_else(|| value.split_whitespace().next())?;
        return Some(value.trim().replace("&amp;", "&"));
    }
}

/// Every variable at the top level of a script that has a plain value.
fn read_values(source: &str) -> Map<String, Value> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::script()).parse();
    if !parsed.diagnostics.is_empty() {
        tracing::warn!("a site's configuration has errors");
    }
    let mut values = Map::new();
    for statement in &parsed.program.body {
        match statement {
            Statement::VariableDeclaration(declaration) => {
                for declarator in &declaration.declarations {
                    if let (BindingPattern::BindingIdentifier(name), Some(init)) =
                        (&declarator.id, &declarator.init)
                        && let Some(value) = literal(init)
                    {
                        values.insert(name.name.to_string(), value);
                    }
                }
            }
            Statement::ExpressionStatement(statement) => {
                read_assignment(&statement.expression, &mut values);
            }
            _ => {}
        }
    }
    values
}

/// `name = value`, `window.name = value`, or several of them separated by commas.
fn read_assignment(expression: &Expression, values: &mut Map<String, Value>) {
    match expression.without_parentheses() {
        Expression::SequenceExpression(sequence) => {
            for part in &sequence.expressions {
                read_assignment(part, values);
            }
        }
        Expression::AssignmentExpression(assignment) => {
            let name = match &assignment.left {
                AssignmentTarget::AssignmentTargetIdentifier(id) => id.name.to_string(),
                AssignmentTarget::StaticMemberExpression(member) => {
                    member.property.name.to_string()
                }
                _ => return,
            };
            if let Some(value) = literal(&assignment.right) {
                values.insert(name, value);
            }
        }
        _ => {}
    }
}

fn literal(expression: &Expression) -> Option<Value> {
    match expression.without_parentheses() {
        Expression::StringLiteral(text) => Some(text.value.as_str()?.into()),
        Expression::NumericLiteral(number) => Some(number.value.into()),
        Expression::BooleanLiteral(value) => Some(value.value.into()),
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => {
            Some(template.quasis.first()?.value.cooked?.as_str()?.into())
        }
        Expression::UnaryExpression(unary) => {
            let value = literal(&unary.argument)?;
            match unary.operator.as_str() {
                "-" => Some((-value.as_f64()?).into()),
                "+" => Some(as_number(&value)?.into()),
                "!" => Some((!value.as_bool()?).into()),
                _ => None,
            }
        }
        Expression::ArrayExpression(array) => {
            let items = array.elements.iter().filter_map(|element| match element {
                ArrayExpressionElement::SpreadElement(_) | ArrayExpressionElement::Elision(_) => {
                    None
                }
                element => literal(element.as_expression()?),
            });
            Some(Value::Array(items.collect()))
        }
        Expression::ObjectExpression(object) => {
            let mut map = Map::new();
            for property in &object.properties {
                let ObjectPropertyKind::ObjectProperty(property) = property else {
                    continue;
                };
                let key = match &property.key {
                    PropertyKey::StaticIdentifier(id) => id.name.to_string(),
                    PropertyKey::StringLiteral(text) => match text.value.as_str() {
                        Some(text) => text.to_owned(),
                        None => continue,
                    },
                    PropertyKey::NumericLiteral(number) => number.value.to_string(),
                    _ => continue,
                };
                if let Some(value) = literal(&property.value) {
                    map.insert(key, value);
                }
            }
            Some(Value::Object(map))
        }
        // Some sites sort their list of targets in place: `["B", "A"].sort(...)`.
        Expression::CallExpression(call) => {
            let Expression::StaticMemberExpression(member) = &call.callee else {
                return None;
            };
            let list = &member.object;
            if member.property.name != "sort" || !matches!(list, Expression::ArrayExpression(_)) {
                return None;
            }
            let mut names = strings(&literal(list)?);
            names.sort_by_key(|name| name.to_lowercase());
            Some(names.into())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const CRINGRAPH: &str = r#"
        // Configuration options
        const init_phones = ["A DF Target", "Brand Model"], // Optional
              DIR = "data/", default_channels = ["R"],
              default_normalization = "Hz", default_norm_db = 60, default_norm_hz = 1000,
              max_channel_imbalance = 4,
              extraEQBands = 10; allowMultipleTargets = true;
        const targets = [
            { type:"Neutral",    files:["A DF", 'Diffuse Field'] },
            { type:`Preference`, files:["Harman"] },
            { type:"Empty",      files:[] },
        ];
        const preference_bounds_name = "Bounds RAW", preference_bounds_dir = "../assets/pref_bounds/",
              preference_bounds_startup = true, PHONE_BOOK = "phone_book_hp.json?" + new Date().getTime(),
              default_y_scale = "50db", default_DF_name = "A DF", default_tilt = -1, default_bass_shelf = +6,
              tiltableTargets = ["A DF"], compTargets = [""], num_samples = 3,
              allowSquigDownload = true;
        window.scale_smoothing = 0.5;
        function watermark(svg) { alert("never run"); }
        while (true) {}
    "#;

    #[test]
    fn reads_a_cringraph_config() {
        let config = RepoConfig::parse(CRINGRAPH);
        assert_eq!(config.engine, Engine::CrinGraph);
        assert_eq!(config.channels, ["R"]);
        assert_eq!(config.normalization, Normalization::Hz(1000.0));
        assert_eq!(config.initial, ["A DF Target", "Brand Model"]);
        assert_eq!(config.targets.len(), 2);
        assert_eq!(config.targets[1].name, "Preference");
        assert!(config.has_target("Diffuse Field"));
        assert_eq!(config.scale, Scale::Db50);
        let start = customize::values(&[(TILT, -1.0), (BASS, 6.0)]);
        assert_eq!(config.customizer.start("A DF"), Some(&start));
        assert_eq!(config.samples, 3);
        assert!(config.downloads);
        assert_eq!(config.smoothing_scale, 0.5);
        assert_eq!(config.imbalance, 4.0);
        assert!(config.compensations.is_empty());
        // A computed address is ignored and the default used.
        assert_eq!(config.phone_book, "data/phone_book.json");
        let bounds = config.bounds.unwrap();
        assert_eq!(
            (bounds.folder.as_str(), bounds.shown_at_start),
            ("../assets/pref_bounds/", true)
        );
    }

    #[test]
    fn follows_a_different_folder() {
        let config = RepoConfig::parse(r#"var DIR = "../iems/data/";"#);
        assert_eq!(config.phone_book, "../iems/data/phone_book.json");
        assert_eq!(
            config.target_folders,
            ["../iems/data/", "../iems/data/targets/"]
        );
    }

    #[test]
    fn newer_versions_keep_targets_in_their_own_folder() {
        let config = RepoConfig::parse(r#"const DIR = "d/", default_DF_name = "DF";"#);
        assert!(!config.downloads);
        assert_eq!(config.target_folders, ["d/targets/", "d/"]);
    }

    #[test]
    fn reads_a_list_that_is_sorted_in_place() {
        let config = RepoConfig::parse(
            r#"const targets = [
                { type: "N", files: ["b", "A"].sort((a, b) => a.localeCompare(b)) },
                { type: "Computed", files: names().sort() },
            ];"#,
        );
        assert_eq!(config.targets.len(), 1);
        assert_eq!(config.targets[0].targets, ["A", "b"]);
    }

    #[test]
    fn reads_a_modern_config() {
        let config = RepoConfig::parse(
            r#"const CONFIG = {
                INITIAL_PHONES: ["Reference (X)"], INITIAL_TARGETS: ["∆ DF"],
                NORMALIZATION: { TYPE: "Hz", HZ_VALUE: 630 },
                VISUALIZATION: { DEFAULT_Y_SCALE: 30, RIG_DESCRIPTION: "Measured with a coupler" },
                PATH: { PHONE_MEASUREMENT: "./data/phones", TARGET_MEASUREMENT: "./data/target/",
                        PHONE_BOOK: "./data/phone_book.json?cachebust" },
                TARGET_MANIFEST: { default: [{ type: "Neutral", files: ["∆ DF"] }], i18n: {} },
                TARGET_CUSTOMIZER: {
                    CUSTOMIZABLE_TARGETS: ["∆ DF Target", "Flat"],
                    FILTERS: [
                        { id: "tilt", name: "Tilt (dB/oct)", type: "TILT", freq: 0, q: 0 },
                        { id: "room", name: "Room", type: "HSQ", freq: 500, q: 0.4 },
                        { id: "bad", name: "Bad", type: "PK", freq: 0, q: 1 },
                    ],
                    INITIAL_TARGET_FILTERS: [{ name: "∆ DF", filter: { tilt: -0.8, room: 0 } }],
                },
            };
            window.GRAPHTOOL_CONFIG = CONFIG;"#,
        );
        assert_eq!(config.engine, Engine::ModernGraphTool);
        assert_eq!(config.phone_folder, "./data/phones/");
        assert_eq!(config.target_folders, ["./data/target/"]);
        assert_eq!(config.normalization, Normalization::Hz(630.0));
        assert_eq!(config.initial, ["Reference (X)", "∆ DF Target"]);
        assert_eq!(config.targets[0].targets, ["∆ DF"]);
        assert_eq!(config.diffuse_field.as_deref(), Some("∆ DF"));
        let customizer = &config.customizer;
        assert_eq!(
            customizer.start("∆ DF"),
            Some(&customize::values(&[(TILT, -0.8)]))
        );
        assert_eq!(customizer.start("Flat"), Some(&Values::new()));
        let names: Vec<&str> = customizer.controls.iter().map(|c| &*c.name).collect();
        assert_eq!(names, ["Tilt", "Room"]);
        assert_eq!(customizer.presets.len(), 3);
        assert_eq!(config.scale, Scale::Db30);
        assert_eq!(config.rig.as_deref(), Some("Measured with a coupler"));
    }

    #[test]
    fn unreadable_configs_give_defaults() {
        assert_eq!(RepoConfig::parse(""), RepoConfig::default());
        assert_eq!(
            RepoConfig::parse("<html>not found</html>"),
            RepoConfig::default()
        );
    }

    #[test]
    fn finds_the_config_script() {
        let find = |html| config_script(html);
        assert_eq!(
            find(
                r#"<script src="d3.js"></script><SCRIPT defer src='../assets/js/config_hp.js?v=2'>"#
            ),
            Some("../assets/js/config_hp.js?v=2".into())
        );
        assert_eq!(
            find("<script src=config.js></script>"),
            Some("config.js".into())
        );
        assert_eq!(find(r#"<script data-src="config.js">"#), None);
        assert_eq!(find(r#"<script src="a/config/main.js"></script>"#), None);
        assert_eq!(find("<script>let config = 1</script>"), None);
        assert_eq!(find("<script src="), None);
    }

    #[test]
    fn cuts_the_word_target() {
        assert_eq!(without_target("Harman Target"), "Harman");
        assert_eq!(without_target("Harman target"), "Harman");
        assert_eq!(without_target("Target"), "Target");
        assert_eq!(without_target("∆∆∆"), "∆∆∆");
    }

    proptest! {
        #[test]
        fn never_panics(text in ".{0,200}") {
            let _ = RepoConfig::parse(&text);
            let _ = RepoConfig::parse(&format!("const targets = [{text}]"));
            let _ = config_script(&text);
            let _ = config_script(&format!("<script {text}src{text}>"));
        }
    }
}
