// Copyright 2023--present rgconf developers

use crate::redact::{is_secret_key, redact_secret_text, REDACTED};
use std::fmt;

/// A parameter failure that names the input it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub key: String,
    pub message: String,
}

impl Located {
    pub fn new(
        path: impl Into<String>,
        line: u32,
        column: u32,
        key: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            line,
            column,
            key: key.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Located {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = if is_secret_key(&self.key) {
            REDACTED.to_string()
        } else {
            redact_secret_text(&self.message)
        };
        write!(
            f,
            "{}:{}:{}: {}: {message}",
            self.path, self.line, self.column, self.key
        )
    }
}

/// Failures from resolution, validation, and the provenance log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Located(Located),
    Message(String),
}

impl Error {
    pub fn message(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }

    pub fn located(
        path: impl Into<String>,
        line: u32,
        column: u32,
        key: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::Located(Located::new(path, line, column, key, message))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Located(located) => write!(f, "{located}"),
            Self::Message(text) => f.write_str(&redact_secret_text(text)),
        }
    }
}

impl std::error::Error for Error {}

impl From<capnp::Error> for Error {
    fn from(err: capnp::Error) -> Self {
        Self::message(format!("Cap'n Proto message: {err}"))
    }
}

impl From<capnp::NotInSchema> for Error {
    fn from(err: capnp::NotInSchema) -> Self {
        capnp::Error::from(err).into()
    }
}
