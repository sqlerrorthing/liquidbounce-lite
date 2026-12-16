use crate::{ErrorKind, Errors, Kind, NodeValue};

/// A value that is one of a fixed list of names: unit-variant enums and mode enums.
pub trait Choice {
    /// Display names of all options, in declaration order.
    fn choices(&self) -> &'static [&'static str];

    /// Index of the selected option in [`choices`](Choice::choices).
    fn selected(&self) -> usize;

    /// Selects an option by index. Switching modes resets the new mode to its default.
    /// Returns `false` if the index is out of bounds.
    fn select(&mut self, index: usize) -> bool;

    fn selected_name(&self) -> &'static str {
        self.choices()[self.selected()]
    }

    /// Selects an option by name (ignoring ASCII case).
    fn select_name(&mut self, name: &str) -> bool {
        match self
            .choices()
            .iter()
            .position(|c| c.eq_ignore_ascii_case(name))
        {
            Some(index) => self.select(index),
            None => false,
        }
    }
}

pub fn names(choices: &[&str]) -> Vec<String> {
    choices.iter().map(|&c| c.to_owned()).collect()
}

/// Index of the option named by a `choice`/`mode`/`text` node.
pub fn find(choices: &[&str], value: &NodeValue, errors: &mut Errors) -> Option<usize> {
    let name = match value {
        NodeValue::Choice { value, .. }
        | NodeValue::Mode { value, .. }
        | NodeValue::Text { value } => value,
        other => {
            errors.mismatch(Kind::Choice, other);
            return None;
        }
    };
    let found = choices
        .iter()
        .position(|c| c == name)
        .or_else(|| choices.iter().position(|c| c.eq_ignore_ascii_case(name)));
    if found.is_none() {
        errors.push(ErrorKind::UnknownVariant(name.clone()));
    }
    found
}
