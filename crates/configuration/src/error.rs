use std::fmt;

/// A failed load or update, with the path of the value that failed
/// (from [`serde_path_to_error`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Dotted path of the value, e.g. `mode.Motion.speed`; empty for the root.
    pub path: String,
    pub message: String,
}

impl Error {
    pub(crate) fn new(path: impl ToString, message: impl ToString) -> Self {
        let path = path.to_string();
        let path = if path == "." { String::new() } else { path };
        Self {
            path,
            message: message.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

impl std::error::Error for Error {}

/// Why a value could not be set; gives the value back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetError<T> {
    pub value: T,
    pub reason: SetErrorReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetErrorReason {
    /// No value at that path.
    NotFound,
    /// The value there has another type.
    WrongType,
}

impl<T> SetError<T> {
    pub(crate) fn new(value: T, reason: SetErrorReason) -> Self {
        Self { value, reason }
    }

    /// The value that was not set.
    pub fn into_value(self) -> T {
        self.value
    }
}

impl<T> fmt::Display for SetError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.reason {
            SetErrorReason::NotFound => "no value at this path",
            SetErrorReason::WrongType => "the value has another type",
        };
        f.write_str(what)
    }
}

impl<T: fmt::Debug> std::error::Error for SetError<T> {}
