// SPDX-License-Identifier: GPL-3.0-or-later
//! Finding models and repos by a few letters of their name.

/// A name in the form used for searching.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    /// Lower case, words separated by one space.
    words: String,
    /// The same without spaces, so that *hd490* finds *HD 490*.
    joined: String,
}

fn simplify(text: &str) -> String {
    let mut words = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            words.push(c);
        } else if !words.is_empty() && !words.ends_with(' ') {
            words.push(' ');
        }
    }
    words.trim_end().to_owned()
}

impl Entry {
    pub fn new(name: &str) -> Self {
        let words = simplify(name);
        let joined = words.replace(' ', "");
        Self { words, joined }
    }

    /// How well the entry fits, or `None` if it does not. Higher is better.
    pub fn score(&self, query: &Query) -> Option<u32> {
        let mut total = 0;
        for part in &query.parts {
            total += self.score_part(part)?;
        }
        if !query.joined.is_empty() && self.joined.contains(&query.joined) {
            total += 20;
        }
        // Among equally good names, the shorter one is closer to what was typed.
        Some(total * 1000 + 1000_u32.saturating_sub(self.joined.len() as u32))
    }

    fn score_part(&self, part: &str) -> Option<u32> {
        if self.words.split(' ').any(|word| word == part) {
            return Some(50);
        }
        if self.words.split(' ').any(|word| word.starts_with(part)) {
            return Some(40);
        }
        if self.joined.contains(part) {
            return Some(30);
        }
        // Letters in the right order, for example "snhsr" for Sennheiser. Two letters fit nearly everything.
        let mut rest = self.joined.chars();
        let in_order = part.chars().all(|c| rest.any(|r| r == c));
        (in_order && part.chars().count() > 2).then_some(5)
    }
}

/// What the user typed.
#[derive(Debug, Clone, Default)]
pub struct Query {
    parts: Vec<String>,
    joined: String,
}

impl Query {
    pub fn new(text: &str) -> Self {
        let words = simplify(text);
        Self {
            joined: words.replace(' ', ""),
            parts: words
                .split(' ')
                .filter(|w| !w.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(names: &[&'a str], query: &str) -> Vec<&'a str> {
        let query = Query::new(query);
        let mut found: Vec<_> = names
            .iter()
            .filter_map(|&name| Some((Entry::new(name).score(&query)?, name)))
            .collect();
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        found.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn ranks_the_closest_first() {
        let names = [
            "Aurora HD 490 Pro",
            "Aurora HD 49",
            "Birch HD490",
            "Birch X",
        ];
        assert_eq!(find(&names, "hd490")[0], "Birch HD490");
        assert_eq!(find(&names, "hd490").len(), 2);
        assert_eq!(find(&names, "aurora hd 49")[0], "Aurora HD 49");
        assert_eq!(find(&names, "pro aurora"), ["Aurora HD 490 Pro"]);
        assert_eq!(find(&names, "").len(), 4);
        assert!(find(&names, "zzz").is_empty());
    }

    #[test]
    fn forgives_missing_letters_and_case() {
        assert_eq!(find(&["Northwind Älva"], "nrthwnd"), ["Northwind Älva"]);
        assert_eq!(find(&["Northwind Älva"], "älv"), ["Northwind Älva"]);
        assert!(find(&["Northwind Alva"], "na").is_empty());
    }
}
