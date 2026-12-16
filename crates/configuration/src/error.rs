use std::fmt;
use std::ops::Deref;

use crate::{Kind, NodeValue};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    UnexpectedEof,
    TrailingBytes,
    InvalidUtf8,
    OutOfRange,
    BadHeader,
    UnsupportedVersion(u8),
    TypeMismatch {
        expected: Kind,
        found: Kind,
    },
    UnknownVariant(String),
    UnknownField(String),
    /// The value is locked by a handler running on this thread.
    Locked,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => f.write_str("unexpected end of data"),
            Self::TrailingBytes => f.write_str("trailing bytes"),
            Self::InvalidUtf8 => f.write_str("invalid UTF-8"),
            Self::OutOfRange => f.write_str("number out of range"),
            Self::BadHeader => f.write_str("not a config file"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported format version {v}"),
            Self::TypeMismatch { expected, found } => {
                write!(f, "expected {expected:?}, found {found:?}")
            }
            Self::UnknownVariant(v) => write!(f, "unknown choice `{v}`"),
            Self::UnknownField(n) => write!(f, "unknown field `{n}`"),
            Self::Locked => f.write_str("locked by a running handler"),
        }
    }
}

/// One problem while loading or importing, with the dotted path of the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub path: String,
    pub kind: ErrorKind,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(f, "{}", self.kind)
        } else {
            write!(f, "{}: {}", self.path, self.kind)
        }
    }
}

impl std::error::Error for ConfigError {}

/// Every problem of one load/import. The values that had no problem were applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigErrors(pub Vec<ConfigError>);

impl Deref for ConfigErrors {
    type Target = [ConfigError];

    fn deref(&self) -> &[ConfigError] {
        &self.0
    }
}

impl fmt::Display for ConfigErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, error) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigErrors {}

/// Collects errors while walking a config, tracking the current path.
#[derive(Debug, Default)]
pub struct Errors {
    path: Vec<String>,
    errors: Vec<ConfigError>,
}

impl Errors {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `f` with `name` appended to the current path.
    pub fn scope<R>(&mut self, name: &str, f: impl FnOnce(&mut Self) -> R) -> R {
        self.path.push(name.to_owned());
        let result = f(self);
        self.path.pop();
        result
    }

    pub fn push(&mut self, kind: ErrorKind) {
        self.errors.push(ConfigError {
            path: self.path.join("."),
            kind,
        });
    }

    pub fn mismatch(&mut self, expected: Kind, found: &NodeValue) {
        self.push(ErrorKind::TypeMismatch {
            expected,
            found: found.kind(),
        });
    }

    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn into_result(self) -> Result<(), ConfigErrors> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(ConfigErrors(self.errors))
        }
    }
}
