// SPDX-License-Identifier: GPL-3.0-or-later
//! What the app knows and does, without any interface code.
//!
//! The interface sends an [`Action`] and gets back one JSON text for each part of the window that changed.
//! Work that takes time runs on other threads. Its result comes back as an [`Event`], which the interface
//! must hand to [`Session::receive`] on the thread that owns the session.

mod action;
mod average;
mod browse;
mod editor;
mod effects;
mod equalize;
mod graph;
mod image;
mod listening;
mod output;
mod own;
mod preview;
pub mod sample;
mod search;
mod session;
mod shelf;
#[cfg(test)]
mod tests;
pub mod text;
mod view;

pub use action::{Action, Page};
pub use image::Render;
pub use session::{Event, Session, Setup, Trash, cache_folder};
pub use view::Section;
