// SPDX-License-Identifier: GPL-3.0-or-later
//! Curve maths, filters and EQ text formats. Nothing in here reads files or the network.
//!
//! The graph and filter maths are ported from PublicGraphTool and CrinGraph, so that a curve looks the
//! same here as on the website. See `THIRD_PARTY.md`.

pub mod apo;
pub mod autoeq;
pub mod color;
pub mod curve;
pub mod customize;
pub mod filter;
pub mod grid;
pub mod labels;
pub mod measurement;
pub mod normalize;
pub mod plot;
pub mod smooth;

pub use curve::Curve;
pub use filter::{Band, FilterKind};
pub use grid::{GRID_LEN, grid};
pub use measurement::{Measurement, MeasurementError};
pub use normalize::Normalization;
