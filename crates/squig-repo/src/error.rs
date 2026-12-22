// SPDX-License-Identifier: GPL-3.0-or-later
use squig_core::MeasurementError;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RepoError {
    #[error("This repo does not allow access from other apps")]
    Forbidden,
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("The server answered with an error ({0})")]
    Server(u16),
    #[error("No connection: {0}")]
    Offline(String),
    #[error("The file is too large: {0}")]
    TooLarge(String),
    #[error("Not a valid address: {0}")]
    BadAddress(String),
    #[error("The list of models could not be read: {0}")]
    BadPhoneBook(String),
    #[error("The list of repos could not be read: {0}")]
    BadSiteList(String),
    #[error("{name}: {reason}")]
    File { name: String, reason: String },
    #[error("Not a measurement: {0}")]
    NotAMeasurement(String),
    #[error(transparent)]
    Measurement(#[from] MeasurementError),
}
