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
