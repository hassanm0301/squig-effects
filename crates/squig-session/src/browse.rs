// SPDX-License-Identifier: GPL-3.0-or-later
//! Repos, their models, and the curves on the graph.

use crate::action::{Action, Page};
use crate::editor::{Editor, phone_item};
use crate::graph::{Baseline, Compensation, EQ_KEY, Item, Key, Kind, Load, Sample};
use crate::search;
use crate::session::{Session, Tone};
use crate::text::{self, Text};
use squig_core::customize::{Customizer, Values};
use squig_library::CustomRepo;
use squig_repo::share::Resolved;
use squig_repo::share::ShareLink;
use squig_repo::site::SITE_LIST;
use squig_repo::{OpenRepo, Phone, Repo, RepoError, config};
use std::sync::Arc;
use url::Url;

/// A repo that is being opened or could not be opened.
#[derive(Debug, Clone)]
pub(crate) struct Opening {
    pub repo: Repo,
    link: Option<ShareLink>,
    request: u32,
    pub error: Option<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ListState {
    #[default]
    Loading,
    Ready,
    Failed,
}

/// All repos and the one that is open.
#[derive(Default)]
pub(crate) struct Sites {
    pub listed: Vec<Repo>,
    pub list_state: ListState,
    pub list_error: Option<Text>,
    pub filter: String,
    pub kind: String,

    pub repo: Option<Arc<OpenRepo>>,
    pub opening: Option<Opening>,
    /// What to open as soon as the list of repos is known.
    start_with: Option<ShareLink>,

    /// The user's own headphone files, with the IDs of the repos that they were added to.
    pub own: Vec<(String, Phone)>,

    pub search: String,
    /// Names of the open repo's models, in the order of its list.
    names: Vec<search::Entry>,
    /// The list of models has to be made again.
    pub models_changed: bool,
}

/// Most models that a search shows.
const MAX_FOUND: usize = 300;

impl Sites {
    pub fn phone(&self, index: usize) -> Option<(&Arc<OpenRepo>, &Phone)> {
        let repo = self.repo.as_ref()?;
        Some((repo, repo.book.phones().nth(index)?))
    }

    /// Numbers of the models that fit the search, best first. `None` without a search.
    pub fn found(&self) -> Option<Vec<usize>> {
        let query = search::Query::new(&self.search);
        if query.is_empty() {
            return None;
        }
        let scores = self.names.iter().enumerate();
        let mut found: Vec<(u32, usize)> = scores
            .filter_map(|(index, name)| Some((name.score(&query)?, index)))
            .collect();
        found.sort_by_key(|&(score, index)| (std::cmp::Reverse(score), index));
        found.truncate(MAX_FOUND);
        Some(found.into_iter().map(|(_, index)| index).collect())
    }
}

impl Session {
    /// Repos the user added, then those on the list.
    pub(crate) fn repos(&self) -> Vec<Repo> {
        let custom = self.settings.custom_repos.iter().filter_map(|custom| {
            let mut repo = Repo::from_address(&custom.url).ok()?;
            repo.name.clone_from(&custom.name);
            Some(repo)
        });
        let mut repos: Vec<Repo> = custom.collect();
        for repo in &self.sites.listed {
            if repos.iter().all(|r| r.id != repo.id) {
                repos.push(repo.clone());
            }
        }
        repos
    }

    pub(crate) fn start(&mut self, link: Option<String>) {
        let last = Some(self.settings.last_repo.clone()).filter(|url| !url.is_empty());
        match link.or(last).map(|link| ShareLink::parse(&link)) {
            Some(Ok(link)) => self.sites.start_with = Some(link),
            Some(Err(error)) => self.say(Tone::Error, Text::from(&error)),
            None => {}
        }
        self.load_sites();
        self.find_interrupted_preview();
        self.poll_effects();
    }

    fn load_sites(&mut self) {
        self.sites.list_state = ListState::Loading;
        let http = Arc::clone(&self.http);
        self.job(
            move || squig_repo::repo::load_site_list(&http),
            |session, result| {
                match result {
                    Ok(repos) => {
                        session.sites.listed = repos;
                        session.sites.list_state = ListState::Ready;
                    }
                    Err(error) => {
                        session.sites.list_state = ListState::Failed;
                        session.sites.list_error = Some(Text::from(&error));
                    }
                }
                if let Some(link) = session.sites.start_with.take() {
                    session.follow(link);
                }
            },
        );
    }

    pub(crate) fn refresh_sites(&mut self) {
        if let Ok(url) = Url::parse(SITE_LIST) {
            self.http.expire(&url);
        }
        self.load_sites();
    }

    pub(crate) fn filter_repos(&mut self, text: String, kind: String) {
        self.sites.filter = text;
        self.sites.kind = kind;
    }

    pub(crate) fn open_link(&mut self, link: &str) {
        match ShareLink::parse(link) {
            Ok(link) if self.sites.list_state == ListState::Loading => {
                self.sites.start_with = Some(link);
            }
            Ok(link) => self.follow(link),
            Err(error) => self.say(Tone::Error, Text::from(&error)),
        }
    }

    fn follow(&mut self, link: ShareLink) {
        self.page = Page::Browse;
        let open = self
            .sites
            .repo
            .as_ref()
            .filter(|r| r.repo.is_at(&link.page));
        if let Some(repo) = open.map(Arc::clone) {
            self.sites.opening = None;
            self.show_link(&repo, &link);
            return;
        }
        match link.repo(&self.repos()) {
            Ok(repo) => self.open_repo(repo, Some(link)),
            Err(error) => self.say(Tone::Error, Text::from(&error)),
        }
    }

    pub(crate) fn open_listed(&mut self, id: &str) {
        if let Some(repo) = self.repos().into_iter().find(|r| r.id == id) {
            self.open_repo(repo, None);
        }
    }

    fn open_repo(&mut self, repo: Repo, link: Option<ShareLink>) {
        let request = self.number();
        self.sites.opening = Some(Opening {
            repo: repo.clone(),
            link,
            request,
            error: None,
        });
        let http = Arc::clone(&self.http);
        self.job(
            move || OpenRepo::open(&http, &repo),
            move |session, result| session.opened(request, result),
        );
    }

    fn opened(&mut self, request: u32, result: Result<OpenRepo, RepoError>) {
        let Some(opening) = self
            .sites
            .opening
            .as_mut()
            .filter(|opening| opening.request == request)
        else {
            return;
        };
        let repo = match result {
            Ok(repo) => repo,
            Err(error) => {
                opening.error = Some(Text::from(&error));
                return;
            }
        };
        let link = opening.link.take();
        self.sites.opening = None;
        if repo.stale {
            self.say(Tone::Info, text::REPO_STALE);
        }
        self.sites.search.clear();
        let repo = self.set_repo(self.with_own(repo));
        if self.settings.last_repo != repo.repo.url.as_str() {
            self.settings.last_repo = repo.repo.url.to_string();
            self.save_settings();
        }
        match link.filter(|link| !link.is_empty()) {
            Some(link) => self.show_link(&repo, &link),
            None if self.graph.items.is_empty() => {
                let link = ShareLink::initial(repo.repo.url.clone(), &repo.config);
                let mut start = link.resolve(&repo.config, &repo.book);
                // A site may show a model that it has removed since. That is not the user's concern.
                start.unknown.clear();
                self.show_resolved(&repo, start);
            }
            None => {}
        }
    }

    /// Makes a repo the open one.
    pub(crate) fn set_repo(&mut self, repo: OpenRepo) -> Arc<OpenRepo> {
        let phones = repo.book.phones();
        self.sites.names = phones
            .map(|phone| search::Entry::new(&phone.full_name()))
            .collect();
        self.sites.models_changed = true;
        let repo = Arc::new(repo);
        self.sites.repo = Some(Arc::clone(&repo));
        repo
    }

    pub(crate) fn reload(&mut self) {
        if let Some(opening) = self.sites.opening.take() {
            self.open_repo(opening.repo, opening.link);
        } else if let Some(repo) = self.sites.repo.clone() {
            repo.expire(&self.http);
            self.open_repo(repo.repo.clone(), None);
        }
    }

    pub(crate) fn add_repo(&mut self, address: &str) {
        // A pasted share link names a repo as well.
        let address = address.split('?').next().unwrap_or_default();
        let repo = match Repo::from_address(address) {
            Ok(repo) => repo,
            Err(error) => return self.say(Tone::Error, Text::from(&error)),
        };
        if self.repos().iter().all(|r| r.id != repo.id) {
            self.settings.custom_repos.push(CustomRepo {
                name: repo.name.clone(),
                url: repo.url.to_string(),
            });
            self.save_settings();
        }
        self.open_listed(&repo.id);
    }

    pub(crate) fn remove_repo(&mut self, id: &str) {
        let is_other =
            |custom: &CustomRepo| Repo::from_address(&custom.url).is_ok_and(|r| r.id != id);
        self.settings.custom_repos.retain(is_other);
        self.save_settings();
    }

    pub(crate) fn toggle_favourite(&mut self, id: String) {
        let favourites = &mut self.settings.favourites;
        match favourites.iter().position(|f| *f == id) {
            Some(index) => {
                favourites.remove(index);
            }
            None => favourites.push(id),
        }
        self.save_settings();
    }

    pub(crate) fn search(&mut self, text: String) {
        self.sites.search = text;
        self.sites.models_changed = true;
    }

    fn show_link(&mut self, repo: &Arc<OpenRepo>, link: &ShareLink) {
        let found = link.resolve(&repo.config, &repo.book);
        if !link.is_empty() {
            self.graph.items.clear();
            self.graph.bounds = None;
            self.graph.baseline = None;
        }
        self.show_resolved(repo, found);
    }

    fn show_resolved(&mut self, repo: &Arc<OpenRepo>, found: Resolved) {
        for name in &found.targets {
            if let Some(values) = &found.adjustments {
                self.remember_values(repo, name, values);
            }
            self.add_target(repo, name);
        }
        let bounds = repo.config.bounds.as_ref();
        if bounds.is_some_and(|bounds| bounds.shown_at_start) {
            self.show_bounds(repo);
        }
        for file in &found.files {
            if let Some((phone, variant)) = repo.book.find_file(file) {
                let phone = phone.clone();
                self.add_phone(repo, Kind::Phone { phone, variant });
            }
        }
        if !found.unknown.is_empty() {
            let names = found.unknown.join(", ");
            self.say(Tone::Info, Text::with(text::LINK_UNKNOWN, &[&names]));
        }
    }

    /// A link that shows the same curves on the open repo's website.
    pub(crate) fn share_link(&self) -> Option<String> {
        let repo = self.sites.repo.as_ref()?;
        let items = self.graph.items.iter();
        let items = items.filter(|item| item.repo.repo.id == repo.repo.id && !item.is_own());
        let names: Vec<String> = items
            .clone()
            .map(|item| match item.variant() {
                Some(variant) => variant.file.clone(),
                None => format!("{} Target", item.name),
            })
            .collect();
        // Only the older engine writes adjustments into its links.
        let is_classic = repo.config.engine == config::Engine::CrinGraph;
        let adjustments = items
            .filter_map(|item| item.adjustments.as_ref())
            .next_back();
        let adjustments = adjustments.filter(|_| is_classic);
        Some(squig_repo::share::create(
            &repo.repo.url,
            &names,
            adjustments,
        ))
    }

    /// Shows a model instead of the others, or together with them.
    pub(crate) fn show_phone(&mut self, index: usize, add: bool) {
        let Some((repo, phone)) = self.sites.phone(index) else {
            return;
        };
        let (repo, phone) = (Arc::clone(repo), phone.clone());
        let is_this = |item: &Item| match &item.kind {
            Kind::Phone { phone: other, .. } => {
                *other == phone && item.repo.repo.id == repo.repo.id
            }
            Kind::Target | Kind::Bounds => false,
        };
        let there = self.graph.items.iter().any(is_this);
        if add && there {
            self.graph.items.retain(|item| !is_this(item));
            self.graph.tidy();
            return;
        }
        if !add {
            self.graph
                .items
                .retain(|item| item.is_target() || item.pinned || is_this(item));
        }
        if !there {
            self.add_phone(&repo, Kind::Phone { phone, variant: 0 });
        }
        self.graph.tidy();
    }

    fn add_phone(&mut self, repo: &Arc<OpenRepo>, kind: Kind) {
        let color = self.free_color(false);
        let item = phone_item(self.number(), repo, kind, color);
        if self.graph.items.iter().any(|other| other.is_same(&item)) {
            return;
        }
        let key = item.key;
        self.graph.items.push(item);
        self.graph.tidy();
        self.load(key);
    }

    pub(crate) fn free_color(&self, is_target: bool) -> i32 {
        let eq: Vec<i32> = self.editor.iter().map(|e| e.color).collect();
        self.graph.free_color(is_target, &eq)
    }

    fn add_target(&mut self, repo: &Arc<OpenRepo>, name: &str) {
        let color = self.free_color(true);
        let mut item = Item::new(
            self.number(),
            Kind::Target,
            name.to_owned(),
            Arc::clone(repo),
            color,
        );
        if self.graph.items.iter().any(|other| other.is_same(&item)) {
            return;
        }
        item.adjustments = self.first_values(repo, name);
        let (key, can_adjust) = (item.key, item.adjustments.is_some());
        self.graph.items.push(item);
        self.load(key);
        if can_adjust {
            self.graph.adjusting = Some(key);
            if repo.config.plain_baseline {
                self.graph.baseline = Some(Baseline::Plain(key));
            }
            let bounds = self.graph.bounds.as_ref();
            if bounds.is_some_and(|b| b.repo.repo.id == repo.repo.id && b.name != name) {
                self.show_bounds(repo);
            }
        }
    }

    /// Where the adjustments of a target are remembered. Many sites have one set for all targets.
    fn values_key(repo: &OpenRepo, target: &str) -> (String, String) {
        let shared = repo.config.customizer.shared;
        let target = if shared { "" } else { target };
        (repo.repo.id.clone(), target.to_owned())
    }

    fn remember_values(&mut self, repo: &OpenRepo, target: &str, values: &Values) {
        let key = Self::values_key(repo, target);
        self.adjusted.insert(key, values.clone());
    }

    /// The adjustments that a target gets when it is shown: the user's last ones or the site's own. `None` if
    /// it cannot be adjusted.
    pub(crate) fn first_values(&self, repo: &OpenRepo, target: &str) -> Option<Values> {
        let start = repo.config.customizer.start(target)?;
        let last = self.adjusted.get(&Self::values_key(repo, target));
        Some(last.unwrap_or(start).clone())
    }

    /// Changes the adjustments of a target, also where the equalizer uses it.
    pub(crate) fn adjust(&mut self, key: Key, change: impl FnOnce(&mut Values, &Customizer)) {
        let look = self.look();
        let Some(item) = self.graph.items.iter_mut().find(|i| i.key == key) else {
            return;
        };
        let Some(values) = &mut item.adjustments else {
            return;
        };
        change(values, &item.repo.config.customizer);
        values.retain(|_, gain| *gain != 0.0);
        let values = values.clone();
        item.prepare(&look);
        let (repo, name) = (Arc::clone(&item.repo), item.name.clone());
        self.graph.adjusting = Some(key);
        self.remember_values(&repo, &name, &values);
        let target = self.editor.as_mut().and_then(|e| e.target.as_mut());
        if let Some(target) = target.filter(|t| t.name == name && t.repo.repo.id == repo.repo.id) {
            target.adjustments = Some(values);
            target.prepare(&look);
        }
    }

    /// Changes one adjustment.
    pub(crate) fn adjust_one(&mut self, key: Key, id: &str, value: f64) {
        self.adjust(key, |values, customizer| {
            let known = customizer.controls.iter().find(|control| control.id == id);
            if let Some(control) = known.filter(|_| value.is_finite()) {
                let limit = crate::view::adjustment_limit(control.shape);
                values.insert(id.to_owned(), value.clamp(-limit, limit));
            }
        });
    }

    pub(crate) fn adjust_preset(&mut self, key: Key, name: Option<&str>) {
        self.adjust(key, |values, customizer| {
            let preset = customizer.presets.iter().find(|p| Some(&*p.name) == name);
            *values = preset.map(|p| p.values.clone()).unwrap_or_default();
        });
    }

    /// The target that a repo's preference bounds belong to.
    pub(crate) fn bounds_target(&self, repo: &OpenRepo) -> Option<String> {
        repo.config.bounds.as_ref()?;
        let mut shown = self.graph.items.iter().rev();
        let shown = shown.find(|i| i.adjustments.is_some() && i.repo.repo.id == repo.repo.id);
        shown
            .map(|item| item.name.clone())
            .or_else(|| repo.config.diffuse_field.clone())
    }

    fn show_bounds(&mut self, repo: &Arc<OpenRepo>) {
        /// The website's number for them.
        const COLOR: i32 = -70;
        let Some(target) = self.bounds_target(repo) else {
            return;
        };
        let item = Item::new(self.number(), Kind::Bounds, target, Arc::clone(repo), COLOR);
        let key = item.key;
        self.graph.bounds = Some(item);
        self.load(key);
    }

    /// Shows the preference bounds with the target they belong to as the baseline, or hides them.
    pub(crate) fn toggle_bounds(&mut self, on: bool) {
        if !on {
            self.graph.bounds = None;
            return;
        }
        let Some(repo) = self.sites.repo.clone() else {
            return;
        };
        let Some(target) = self.bounds_target(&repo) else {
            return;
        };
        self.add_target(&repo, &target);
        if self.graph.baseline.is_none()
            && let Some(item) = self.shown_target(&repo, &target)
        {
            let key = item.key;
            self.graph.baseline = Some(match item.adjustments {
                Some(_) => Baseline::Plain(key),
                None => Baseline::Curve(key),
            });
        }
        self.show_bounds(&repo);
    }

    /// Subtracts a target from a measurement.
    pub(crate) fn compensate(&mut self, key: Key, target: String) {
        let look = self.look();
        self.change_item(key, |item| {
            item.compensation = (!target.is_empty()).then_some(Compensation {
                name: target,
                curve: None,
            });
            item.prepare(&look);
        });
        self.load_compensation(key);
    }

    pub(crate) fn load_compensation(&mut self, key: Key) {
        let Some(item) = self.items_mut().find(|i| i.key == key) else {
            return;
        };
        let Some(Compensation { name, curve: None }) = item.compensation.clone() else {
            return;
        };
        let (repo, http) = (Arc::clone(&item.repo), Arc::clone(&self.http));
        let target = name.clone();
        self.job(
            move || repo.load_target(&http, &target),
            move |session, result| {
                let look = session.look();
                let is_this = |item: &Item| {
                    item.key == key && item.compensation.as_ref().is_some_and(|c| c.name == name)
                };
                let Some(item) = session.items_mut().find(|i| is_this(i)) else {
                    return;
                };
                let error = match result {
                    Ok(loaded) => {
                        let mut curves = loaded.channels.into_iter().flat_map(|c| c.samples);
                        let curve = curves.next();
                        item.compensation = Some(Compensation { name, curve });
                        None
                    }
                    Err(error) => {
                        item.compensation = None;
                        Some(Text::from(&error))
                    }
                };
                item.prepare(&look);
                if let Some(error) = error {
                    session.say(Tone::Error, error);
                }
            },
        );
    }

    /// Finds a target of a repo on the graph.
    pub(crate) fn shown_target(&self, repo: &OpenRepo, name: &str) -> Option<&Item> {
        self.graph
            .items
            .iter()
            .find(|i| i.is_target() && i.name == name && i.repo.repo.id == repo.repo.id)
    }

    pub(crate) fn toggle_target(&mut self, name: &str) {
        let Some(repo) = self.sites.repo.clone() else {
            return;
        };
        match self.shown_target(&repo, name).map(|item| item.key) {
            Some(key) => self.graph.remove(key),
            None => self.add_target(&repo, name),
        }
    }

    /// Changes one row of *On the graph*.
    pub(crate) fn change_curve(&mut self, action: &Action) {
        match *action {
            Action::Baseline { key } => {
                let wanted = key.map(Baseline::Curve);
                self.graph.baseline = wanted.filter(|_| self.graph.baseline != wanted);
                return;
            }
            Action::PlainBaseline { key } => {
                let wanted = Some(Baseline::Plain(key));
                self.graph.baseline = wanted.filter(|_| self.graph.baseline != wanted);
                return;
            }
            Action::Recolor { key } => {
                let color = self.next_color(key);
                if key == EQ_KEY {
                    if let Some(editor) = &mut self.editor {
                        editor.color = color;
                    }
                } else if let Some(average) = self.graph.average.as_mut().filter(|a| a.key == key) {
                    average.color = Some(color);
                } else {
                    self.change_item(key, |item| item.color = color);
                }
                return;
            }
            Action::Hide { key: EQ_KEY } => {
                if let Some(editor) = &mut self.editor {
                    editor.hidden = !editor.hidden;
                }
                return;
            }
            Action::Hide { key } if self.is_average(key) => {
                if let Some(average) = &mut self.graph.average {
                    average.hidden = !average.hidden;
                }
                return;
            }
            Action::Variant { key, variant } => {
                let look = self.look();
                self.change_item(key, |item| {
                    if let Kind::Phone {
                        phone,
                        variant: current,
                    } = &mut item.kind
                        && variant < phone.variants.len()
                    {
                        *current = variant;
                        item.sample = Sample::Average;
                        item.name = crate::editor::phone_name(&item.kind);
                        item.load = Load::Loading;
                        item.prepare(&look);
                    }
                });
                self.load(key);
                return;
            }
            _ => {}
        }
        let change = |item: &mut Item| match *action {
            Action::Side { side, .. } => item.side = side,
            Action::Sample { sample, .. } => item.sample = sample,
            Action::Offset { offset, .. } if offset.is_finite() => {
                item.offset = offset.clamp(-100.0, 100.0);
            }
            Action::Hide { .. } => item.hidden = !item.hidden,
            Action::Pin { .. } => item.pinned = !item.pinned,
            _ => {}
        };
        match *action {
            Action::Side { key, .. }
            | Action::Sample { key, .. }
            | Action::Offset { key, .. }
            | Action::Hide { key }
            | Action::Pin { key } => self.change_item(key, change),
            _ => {}
        }
    }

    fn change_item(&mut self, key: Key, change: impl FnOnce(&mut Item)) {
        if let Some(item) = self.graph.items.iter_mut().find(|i| i.key == key) {
            change(item);
        }
    }

    /// The next colour that nothing else has.
    fn next_color(&self, key: Key) -> i32 {
        let used = |n: i32| {
            self.graph.items.iter().any(|i| i.color == n)
                || self.editor.as_ref().is_some_and(|e| e.color == n)
                || self
                    .graph
                    .average
                    .as_ref()
                    .is_some_and(|a| a.color == Some(n))
        };
        let item = self
            .graph
            .get(key)
            .map(|item| (item.color, item.is_target()));
        let average = self.graph.average.as_ref().filter(|a| a.key == key);
        let color = average
            .map(|average| average.color.unwrap_or(-1))
            .or_else(|| self.editor.as_ref().map(|editor: &Editor| editor.color));
        let (color, is_target) = item.or(color.map(|c| (c, false))).unwrap_or_default();
        let step = if is_target { -1 } else { 1 };
        let mut next = color + step;
        while used(next) {
            next += step;
        }
        next
    }
}
