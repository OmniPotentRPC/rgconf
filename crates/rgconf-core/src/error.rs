// Copyright 2023--present rgconf developers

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
        if crate::redact::is_secret_key(&self.key) {
            return write!(
                f,
                "{}:{}:{}: {}: {}",
                self.path,
                self.line,
                self.column,
                self.key,
                crate::redact::REDACTED
            );
        }
        if crate::redact::text_names_secret(&self.message) {
            return write!(
                f,
                "{}:{}:{}: {}: {}",
                self.path,
                self.line,
                self.column,
                self.key,
                crate::redact::redact_secret_text(&self.message)
            );
        }
        write!(
            f,
            "{}:{}:{}: {}: {}",
            self.path, self.line, self.column, self.key, self.message
        )
    }
}

/// Failures from resolution, validation, and the provenance log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Located(Located),
    /// `rfc9162` does not yet offer this operation. The call site stays a
    /// trait method so rgconf does not grow a private copy of the log.
    UpstreamPatch {
        function: &'static str,
        detail: &'static str,
    },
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
            Self::UpstreamPatch { function, detail } => {
                write!(f, "upstream patch needed for `{function}`: {detail}")
            }
            Self::Message(text) => {
                if crate::redact::text_names_secret(text) {
                    write!(f, "{}", crate::redact::redact_secret_text(text))
                } else {
                    write!(f, "{text}")
                }
            }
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
