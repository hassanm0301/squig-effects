// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything that comes from squig.link sites: the site list, their configuration, phone books,
//! measurements and share links.
//!
//! Only what the user opens is fetched, and it is kept in a cache. Nothing from a site is executed.

pub mod config;
pub mod error;
pub mod http;
pub mod own;
pub mod phonebook;
pub mod repo;
pub mod share;
pub mod site;

pub use config::{Engine, RepoConfig, TargetGroup};
pub use error::RepoError;
pub use http::{Http, Transport};
pub use phonebook::{Brand, Phone, PhoneBook, Variant};
pub use repo::{Channel, Loaded, OpenRepo};
pub use site::Repo;
