// SPDX-License-Identifier: GPL-3.0-or-later
//! What the interface shows, as JSON.

use crate::browse::ListState;
use crate::editor::{Editor, MAX_BANDS};
use crate::graph::{Axes, Baseline, EQ_KEY, Item, Kind, Load, Sample, Side, tags};
use crate::session::Session;
use serde_json::{Value, json};
use squig_core::Normalization;
use squig_core::customize::Shape;
use squig_library::NormalizationChoice;
use squig_repo::{Phone, Repo};
use std::collections::BTreeMap;
use url::Url;

/// A part of the window that is updated on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// Messages, questions and EasyEffects.
    Status,
    /// The list of repos.
    Repos,
    /// The open repo.
    Repo,
    /// The models of the open repo.
    Models,
    /// The rows of *On the graph*.
    Curves,
    Targets,
    Graph,
    Equalizer,
    /// All saved EQs.
    Library,
    Apply,
    Preferences,
    /// The sound that plays or can be played.
    Sound,
}

#[derive(Default)]
pub(crate) struct Views {
    known: BTreeMap<Section, String>,
    changed: Vec<Section>,
}

impl Views {
    fn set(&mut self, section: Section, value: &Value) {
        let text = value.to_string();
        if self.known.get(&section) != Some(&text) {
            self.known.insert(section, text);
            if !self.changed.contains(&section) {
                self.changed.push(section);
            }
        }
    }

    pub fn take_changes(&mut self) -> Vec<(Section, String)> {
        std::mem::take(&mut self.changed)
            .into_iter()
            .filter_map(|section| Some((section, self.known.get(&section)?.clone())))
            .collect()
    }
}

/// A link that is safe to open in a browser.
fn web_link(link: Option<&String>, page: &Url) -> Option<String> {
    let link = page.join(link?.trim()).ok()?;
    matches!(link.scheme(), "http" | "https").then(|| link.to_string())
}

/// Largest adjustment of a target in both directions.
pub(crate) fn adjustment_limit(shape: Shape) -> f64 {
    match shape {
        Shape::Tilt => 6.0,
        Shape::Filter { .. } => 24.0,
    }
}

fn loading(item: &Item) -> bool {
    matches!(item.load, Load::Loading)
}

fn error(item: &Item) -> Value {
    match &item.load {
        Load::Failed(text) => json!(text),
        _ => Value::Null,
    }
}

impl Session {
    pub(crate) fn update_views(&mut self) {
        let mut views = std::mem::take(&mut self.views);
        views.set(Section::Status, &self.status_view());
        views.set(Section::Repos, &self.repos_view());
        views.set(Section::Repo, &self.repo_view());
        if std::mem::take(&mut self.sites.models_changed)
            || !views.known.contains_key(&Section::Models)
        {
            views.set(Section::Models, &self.models_view());
        }
        views.set(Section::Curves, &self.curves_view());
        views.set(Section::Targets, &self.targets_view());
        views.set(Section::Graph, &self.graph_view());
        views.set(Section::Equalizer, &self.equalizer_view());
        if std::mem::take(&mut self.shelf.changed) || !views.known.contains_key(&Section::Library) {
            views.set(Section::Library, &self.library_view());
        }
        views.set(Section::Apply, &json!(self.apply));
        views.set(Section::Preferences, &self.preferences_view());
        views.set(Section::Sound, &self.listening.view());
        self.views = views;
    }

    fn status_view(&self) -> Value {
        json!({
            "page": self.page,
            "messages": self.messages,
            "unsaved": self.waiting.is_some(),
            "quit": self.quit,
            "effects": self.effects.condition,
            "obstacle": self.effects.condition.obstacle(),
            "busy": self.effects.busy,
            "previewing": self.effects.previewing,
            "interrupted": self.interrupted,
        })
    }

    fn repos_view(&self) -> Value {
        let filter = crate::search::Query::new(&self.sites.filter);
        let kind = &self.sites.kind;
        let all = self.repos();
        let mut kinds: Vec<&str> = all
            .iter()
            .map(|repo| repo.kind.as_str())
            .filter(|kind| !kind.is_empty())
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        let is_favourite = |repo: &Repo| self.settings.favourites.contains(&repo.id);
        let is_custom = |repo: &Repo| self.sites.listed.iter().all(|r| r.id != repo.id);
        let mut shown: Vec<(u32, &Repo)> = all
            .iter()
            .filter(|repo| kind.is_empty() || repo.kind == *kind)
            .filter_map(|repo| {
                let host = repo.url.host_str().unwrap_or_default();
                let name = crate::search::Entry::new(&format!("{} {host}", repo.name));
                Some((name.score(&filter)?, repo))
            })
            .collect();
        shown.sort_by_cached_key(|(score, repo)| {
            let score = if filter.is_empty() { 0 } else { *score };
            (
                !is_favourite(repo),
                std::cmp::Reverse(score),
                repo.name.to_lowercase(),
            )
        });
        let rows: Vec<Value> = shown
            .into_iter()
            .map(|(_, repo)| {
                json!({
                    "id": repo.id,
                    "name": repo.name,
                    "kind": repo.kind,
                    "url": repo.url,
                    "favourite": is_favourite(repo),
                    "custom": is_custom(repo),
                })
            })
            .collect();
        let custom: Vec<Value> = all
            .iter()
            .filter(|repo| is_custom(repo))
            .map(|repo| json!({"id": repo.id, "name": repo.name, "url": repo.url}))
            .collect();
        json!({
            "rows": rows,
            "kinds": kinds,
            "kind": kind,
            "loading": self.sites.list_state == ListState::Loading,
            "error": self.sites.list_error,
            "custom": custom,
        })
    }

    fn repo_view(&self) -> Value {
        let opening = self.sites.opening.as_ref();
        let open = self.sites.repo.as_ref();
        let repo = opening.map(|o| &o.repo).or(open.map(|o| &o.repo));
        let error = opening.and_then(|o| o.error.as_ref());
        json!({
            "id": repo.map(|r| &r.id),
            "name": repo.map(|r| &r.name),
            "kind": repo.map(|r| &r.kind),
            "url": repo.map(|r| &r.url),
            "loading": opening.is_some_and(|o| o.error.is_none()),
            "error": error,
            // Asking again does not help then.
            "refused": error.is_some_and(|e| e.text == crate::text::REPO_FORBIDDEN),
            "rig": open.and_then(|o| o.config.rig.as_ref()),
        })
    }

    fn models_view(&self) -> Value {
        let Some(repo) = &self.sites.repo else {
            return json!({"rows": [], "count": 0, "search": ""});
        };
        let count = repo.book.phones().count();
        let row = |index: usize, name: String, phone: &Phone| json!({"phone": index, "name": name, "variants": phone.variants.len()});
        let rows: Vec<Value> = match self.sites.found() {
            Some(found) => {
                let phones: Vec<&Phone> = repo.book.phones().collect();
                found
                    .into_iter()
                    .map(|index| row(index, phones[index].full_name(), phones[index]))
                    .collect()
            }
            None => {
                let mut rows = Vec::with_capacity(count);
                let mut index = 0;
                for brand in repo.book.brands.iter().filter(|b| !b.phones.is_empty()) {
                    rows.push(json!({"brand": brand.name, "count": brand.phones.len()}));
                    for phone in &brand.phones {
                        rows.push(row(index, phone.name.clone(), phone));
                        index += 1;
                    }
                }
                rows
            }
        };
        json!({"rows": rows, "count": count, "search": self.sites.search})
    }

    fn curves_view(&self) -> Value {
        let several_repos = {
            let mut ids: Vec<&str> = self.graph.items.iter().map(|i| &*i.repo.repo.id).collect();
            ids.sort_unstable();
            ids.dedup();
            ids.len() > 1
        };
        let phones = self.graph.phones().map(|item| {
            let mut row = self.item_row(item);
            if several_repos {
                row["repo"] = json!(item.repo.repo.name);
            }
            row
        });
        let mut rows: Vec<Value> = phones.collect();
        if let Some(editor) = self.editor.as_ref().filter(|_| self.eq_is_on_graph()) {
            rows.push(json!({
                "kind": "eq",
                "key": EQ_KEY,
                "name": format!("{} ({})", editor.parent.name, editor.name),
                "color": squig_core::color::curve_color(editor.color, 0.0).hex(),
                "hidden": editor.hidden,
                "baseline": self.graph.baseline == Some(Baseline::Curve(EQ_KEY)),
            }));
        }
        if let Some(average) = &self.graph.average {
            rows.push(json!({
                "kind": "average",
                "key": average.key,
                "name": average.name,
                "color": self.average_color(),
                "hidden": average.hidden,
                "baseline": self.graph.baseline == Some(Baseline::Curve(average.key)),
                "saveAs": self.curve_file(average.key),
            }));
        }
        let targets = self.graph.items.iter().filter(|i| i.is_target());
        rows.extend(targets.map(|item| self.item_row(item)));

        // Which models of the open repo are on the graph.
        let open = self.sites.repo.as_ref();
        let shown: Vec<usize> = open.map_or_else(Vec::new, |repo| {
            let on_graph: Vec<&Phone> = self
                .graph
                .items
                .iter()
                .filter(|item| item.repo.repo.id == repo.repo.id)
                .filter_map(|item| match &item.kind {
                    Kind::Phone { phone, .. } => Some(phone),
                    Kind::Target | Kind::Bounds => None,
                })
                .collect();
            let phones = repo.book.phones().enumerate();
            phones
                .filter(|(_, phone)| on_graph.contains(phone))
                .map(|(index, _)| index)
                .collect()
        });
        json!({
            "rows": rows,
            "shown": shown,
            "link": self.share_link(),
            "average": self.graph.average.is_some(),
            "canAverage": self.graph.phones().count() > 1,
        })
    }

    fn item_row(&self, item: &Item) -> Value {
        let mut row = json!({
            "kind": if item.is_target() { "target" } else { "phone" },
            "key": item.key,
            "name": item.label(),
            "color": item.color(),
            "offset": item.offset,
            "hidden": item.hidden,
            "baseline": self.graph.baseline == Some(Baseline::Curve(item.key)),
            "loading": loading(item),
            "error": error(item),
            "saveAs": self.curve_file(item.key),
        });
        if let Kind::Phone { phone, variant } = &item.kind {
            let page = &item.repo.repo.url;
            let labels: Vec<&str> = phone.variants.iter().map(|v| v.label.as_str()).collect();
            let more = json!({
                "pinned": item.pinned,
                "side": item.side,
                "sides": item.has_both_sides(),
                "sample": match item.sample {
                    Sample::Average => json!("average"),
                    Sample::All => json!("all"),
                    Sample::One(number) => json!(number),
                },
                "samples": item.sample_count(),
                "imbalance": item.has_imbalance() && item.side != Side::Average,
                "variants": labels,
                "variant": variant,
                "compensations": item.repo.config.compensations,
                "compensation": item.compensation.as_ref().map(|c| &c.name),
                "score": phone.review_score,
                "price": phone.price,
                "review": web_link(phone.review_link.as_ref(), page),
                "shop": web_link(phone.shop_link.as_ref(), page),
            });
            if let (Value::Object(row), Value::Object(more)) = (&mut row, more) {
                row.extend(more);
            }
        }
        row
    }

    fn targets_view(&self) -> Value {
        let Some(repo) = &self.sites.repo else {
            return json!({"groups": [], "rig": null, "adjustable": [], "adjust": null});
        };
        let groups: Vec<Value> = repo
            .config
            .targets
            .iter()
            .map(|group| {
                let targets: Vec<Value> = group
                    .targets
                    .iter()
                    .map(|name| json!({"name": name, "shown": self.shown_target(repo, name).is_some()}))
                    .collect();
                json!({"name": group.name, "targets": targets})
            })
            .collect();
        let adjustable = &repo.config.customizer.targets;
        let adjustable: Vec<&str> = adjustable.iter().map(|(name, _)| name.as_str()).collect();
        json!({
            "groups": groups,
            "rig": repo.config.rig,
            "adjustable": adjustable,
            "adjust": self.adjust_view(),
        })
    }

    /// The adjustments of one target, or nothing if no target on the graph can be adjusted.
    fn adjust_view(&self) -> Option<Value> {
        let item = self.graph.adjusted()?;
        let customizer = &item.repo.config.customizer;
        let values = item.adjustments.as_ref()?;
        let items = self.graph.items.iter();
        let targets: Vec<Value> = items
            .filter(|i| i.adjustments.is_some())
            .map(|i| json!({"key": i.key, "name": i.name}))
            .collect();
        let controls: Vec<Value> = customizer
            .controls
            .iter()
            .map(|control| {
                json!({
                    "id": control.id,
                    "name": control.name,
                    "tilt": control.shape == Shape::Tilt,
                    "value": values.get(&control.id).copied().unwrap_or(0.0),
                    "limit": adjustment_limit(control.shape),
                })
            })
            .collect();
        let presets: Vec<&str> = customizer.presets.iter().map(|p| p.name.as_str()).collect();
        Some(json!({
            "key": item.key,
            "targets": targets,
            "controls": controls,
            "presets": presets,
            "preset": customizer.presets.iter().position(|p| p.values == *values),
            "isPlain": values.is_empty(),
            "baseline": self.graph.baseline == Some(Baseline::Plain(item.key)),
        }))
    }

    fn graph_view(&self) -> Value {
        let look = self.look();
        let plot = self.plot();
        let (mode, value) = match look.normalization {
            Normalization::Db(phon) => ("db", phon),
            Normalization::Hz(freq) => ("hz", freq),
        };
        let is_equalizer = self.page == crate::Page::Equalizer;
        let baseline = self.shown_baseline().and_then(|baseline| match baseline {
            Baseline::Curve(EQ_KEY) => self.editor.as_ref().map(|e| e.name.clone()),
            Baseline::Curve(key) => match &self.graph.average {
                Some(average) if average.key == key => Some(average.name.clone()),
                _ => self.graph.get(key).map(Item::label),
            },
            Baseline::Plain(key) => self.graph.get(key).map(|item| item.name.clone()),
        });
        let labels = self.settings.graph.labels;
        let sizes = &self.graph.label_sizes;
        let tags = labels.then(|| tags(&self.graph.lines, sizes, &plot));
        let can_bound = |repo: &std::sync::Arc<_>| self.bounds_target(repo).is_some();
        let points = is_equalizer.then(|| self.points(&plot)).flatten();
        json!({
            "area": self.graph.area,
            "axes": Axes::new(&plot, self.graph.label_width),
            "lines": self.graph.lines,
            "points": points.unwrap_or_default(),
            "zoom": look.zoom,
            "scale": look.scale,
            "ownScale": self.settings.graph.scale.is_some(),
            "normalization": {
                "mode": mode,
                "value": value,
                "own": self.settings.graph.normalization != NormalizationChoice::Repo,
            },
            "smoothing": look.smoothing,
            "sampleRate": self.settings.graph.sample_rate,
            "baseline": baseline,
            "labels": labels,
            "tags": tags.unwrap_or_default(),
            "bounds": self.graph.bounds.is_some(),
            "hasBounds": self.graph.bounds.is_some() || self.sites.repo.as_ref().is_some_and(can_bound),
        })
    }

    /// The places of the bands on the equalized curve.
    fn points(&self, plot: &squig_core::plot::Plot) -> Option<Vec<Value>> {
        let editor = self.editor.as_ref()?;
        let line = self.graph.lines.iter().find(|line| line.key == EQ_KEY)?;
        let bands = editor.content.bands.iter().enumerate();
        let points = bands.map(|(index, band)| {
            let level = line.curve.levels()[squig_core::grid::nearest_index(band.freq)];
            json!({
                "x": plot.x(band.freq),
                "y": plot.y(level).clamp(plot.top, plot.top + plot.height),
                "enabled": band.enabled,
                "selected": editor.selected == Some(index),
            })
        });
        Some(points.collect())
    }

    fn equalizer_view(&self) -> Value {
        let phones: Vec<Value> = self
            .graph
            .phones()
            .map(|item| json!({"key": item.key, "name": item.name, "failed": !error(item).is_null()}))
            .collect();
        let Some(editor) = &self.editor else {
            return json!({"open": false, "phones": phones, "maxBands": MAX_BANDS});
        };
        let rate = self.sample_rate();
        let (preamp, safe) = (editor.preamp(rate), editor.safe_preamp(rate));
        let mut value = json!({
            "open": true,
            "maxBands": MAX_BANDS,
            "phones": phones,
            "phone": self.graph.phones().position(|item| editor.has_parent(item)),
            "model": editor.source.full_name(),
            "repo": editor.parent.repo.repo.name,
            "name": editor.name,
            "dirty": editor.is_dirty(),
            "path": editor.path,
            "exportName": crate::shelf::export_name(&editor.source, editor.name.trim()),
            "searching": self.search.is_some(),
            "canSearch": editor.parent.average().is_some()
                && editor.target.as_ref().is_some_and(|t| t.average().is_some()),
            "bands": editor.content.bands,
            "selected": editor.selected,
            "preamp": {
                "auto": editor.content.auto_preamp,
                "db": preamp,
                "safe": safe,
                // The same rounding as for the automatic value.
                "clips": preamp > safe + 0.05,
            },
            "canUndo": editor.can_undo(),
            "canRedo": editor.can_redo(),
            "loading": loading(&editor.parent),
            "error": error(&editor.parent),
        });
        if let Value::Object(object) = &mut value {
            object.extend(self.equalizer_choices(editor));
        }
        value
    }

    fn equalizer_choices(&self, editor: &Editor) -> serde_json::Map<String, Value> {
        let config = &editor.parent.repo.config;
        let mut targets: Vec<&str> = Vec::new();
        for name in config.targets.iter().flat_map(|group| &group.targets) {
            if !targets.contains(&name.as_str()) {
                targets.push(name);
            }
        }
        let repo = &editor.parent.repo.repo.id;
        let own = self.graph.items.iter().filter(|i| i.file.is_some());
        targets.extend(own.filter(|i| i.repo.repo.id == *repo).map(|i| &*i.name));
        let target = editor.target.as_ref();
        if let Some(target) = target.filter(|t| !targets.contains(&t.name.as_str())) {
            targets.push(&target.name);
        }
        let (variants, variant) = match &editor.parent.kind {
            Kind::Phone { phone, variant } => (
                phone.variants.iter().map(|v| v.label.as_str()).collect(),
                *variant,
            ),
            Kind::Target | Kind::Bounds => (Vec::new(), 0),
        };
        let eqs: Vec<Value> = editor
            .entries
            .iter()
            .map(|entry| {
                json!({
                    "path": entry.path,
                    "name": entry.eq.name,
                    "target": entry.eq.target,
                    "open": editor.is_saved(entry),
                })
            })
            .collect();
        let mut map = serde_json::Map::new();
        let targets: Vec<Value> = targets
            .into_iter()
            .map(|name| {
                let label = target.filter(|t| t.name == name).map(Item::label);
                json!({"name": name, "label": label.unwrap_or_else(|| name.to_owned())})
            })
            .collect();
        map.insert("targets".into(), json!(targets));
        map.insert("target".into(), json!(target.map_or("", |t| &t.name)));
        map.insert("targetError".into(), target.map_or(Value::Null, error));
        map.insert("variants".into(), json!(variants));
        map.insert("variant".into(), json!(variant));
        map.insert("eqs".into(), json!(eqs));
        map
    }

    fn preferences_view(&self) -> Value {
        json!({
            "library": self.library.root(),
            "moving": self.moving,
            "backups": self.preferences.backups,
            "backupFolder": self.folders.data.join("squig-effects/backups"),
            "backupSize": self.preferences.backups.iter().map(|b| b.size).sum::<u64>(),
            "cache": self.preferences.cache,
            "autoeq": self.settings.autoeq,
        })
    }
}
