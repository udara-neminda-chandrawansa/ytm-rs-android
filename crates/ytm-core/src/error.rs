//! Typed errors at the core boundary.
//!
//! Messages never include credentials, cookies, tokens, request bodies, or
//! stream URLs. HTTP failures are reduced to a status category; transport
//! errors are reduced to safe static descriptions.

use std::fmt;

/// Every failure the application core exposes to the UI or playback adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreError {
    /// Could not reach the service or the request failed in transit.
    Network(String),
    /// The request timed out.
    Timeout,
    /// The service throttled or refused requests (403/429 or a bot check).
    RateLimited,
    /// The session is missing, expired, or rejected (401).
    Unauthorized,
    /// The requested resource does not exist (404).
    NotFound,
    /// The request was rejected or the answer could not be decoded/parsed.
    Parse(String),
    /// The service is unavailable in this region or answered with 5xx.
    Unavailable(String),
    /// The track cannot be played anonymously (region, age, or no audio stream).
    Unplayable(String),
    /// Work was superseded by a newer request or a closed screen.
    Cancelled,
    /// A local invariant or platform integration failed.
    Internal(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Network(detail) => write!(f, "Network error: {detail}"),
            CoreError::Timeout => f.write_str("The request timed out"),
            CoreError::RateLimited => {
                f.write_str("YouTube Music is limiting requests; try again later")
            }
            CoreError::Unauthorized => f.write_str("Sign in required or session expired"),
            CoreError::NotFound => f.write_str("Not found"),
            CoreError::Parse(detail) => write!(f, "Invalid response: {detail}"),
            CoreError::Unavailable(detail) => write!(f, "Service unavailable: {detail}"),
            CoreError::Unplayable(detail) => f.write_str(detail),
            CoreError::Cancelled => f.write_str("Request cancelled"),
            CoreError::Internal(detail) => write!(f, "Internal error: {detail}"),
        }
    }
}

impl std::error::Error for CoreError {}
