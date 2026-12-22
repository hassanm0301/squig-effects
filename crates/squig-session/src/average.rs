// SPDX-License-Identifier: GPL-3.0-or-later
//! The average of all headphones on the graph.

use crate::graph::{Item, Key, Line, Weight};
use crate::session::Session;
use squig_core::Curve;
use squig_core::color::curve_color;

/// How the average is shown. The curve itself follows the headphones.
#[derive(Debug, Clone)]
pub struct Average {
    pub key: Key,
    /// In the language of the interface.
    pub name: String,
    /// Number of its colour. White until the user changes it, which nothing else is.
    pub color: Option<i32>,
    pub hidden: bool,
}

impl Session {
    pub(crate) fn is_average(&self, key: Key) -> bool {
        self.graph.average.as_ref().is_some_and(|a| a.key == key)
    }

    /// The headphones that take part: all that can be seen.
    pub(crate) fn averaged(&self) -> impl Iterator<Item = &Item> {
        self.graph.phones().filter(|item| !item.hidden)
    }

    /// Shows the average, or hides it without a name.
    pub(crate) fn show_average(&mut self, name: Option<String>) {
        let name = name.filter(|_| self.graph.phones().count() > 1);
        self.graph.average = name.map(|name| Average {
            key: self.number(),
            name,
            color: None,
            hidden: false,
        });
        self.graph.tidy();
    }

    /// The average of the curves as they are drawn, so that a louder measurement does not count more.
    pub(crate) fn average_curve(&self) -> Option<Curve> {
        let shown: Vec<Curve> = self
            .averaged()
            .filter_map(|item| Some(item.shown()?.shifted(item.norm())))
            .collect();
        let average = Curve::average(&shown)?;
        let norm = self
            .look()
            .normalization
            .offset(std::slice::from_ref(&average));
        Some(average.shifted(norm))
    }

    pub(crate) fn average_color(&self) -> String {
        let number = self.graph.average.as_ref().and_then(|a| a.color);
        number.map_or_else(|| "#ffffff".to_owned(), |n| curve_color(n, 0.0).hex())
    }

    pub(crate) fn average_line(&self) -> Option<Line> {
        let average = self.graph.average.as_ref().filter(|a| !a.hidden)?;
        let curve = self.average_curve()?;
        let line = Line::new(
            average.key,
            average.name.clone(),
            self.average_color(),
            curve,
        );
        Some(line.weight(Weight::Strong))
    }
}
