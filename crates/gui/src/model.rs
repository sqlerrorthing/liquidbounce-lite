//! What the GUI shows of the modules, and how it changes them.

use std::sync::Arc;

use configuration::{FieldMut, Node, group};
use module::{Bind, DynModule, ModuleManager};
use parking_lot::Mutex;

type Action = Box<dyn FnOnce() + Send>;

/// Changes that wait for the game's thread. Modules run their hooks when they change,
/// and those may reach into the game.
#[derive(Clone, Default)]
pub(crate) struct Actions(Arc<Mutex<Queue>>);

#[derive(Default)]
struct Queue {
    waiting: Vec<Action>,
    running: bool,
}

impl Actions {
    pub(crate) fn push(&self, action: impl FnOnce() + Send + 'static) {
        self.0.lock().waiting.push(Box::new(action));
    }

    /// Runs what waits. Returns whether there was anything.
    pub(crate) fn run(&self) -> bool {
        let actions = {
            let mut queue = self.0.lock();
            queue.running = !queue.waiting.is_empty();
            std::mem::take(&mut queue.waiting)
        };
        let any = !actions.is_empty();
        for action in actions {
            action();
        }
        self.0.lock().running = false;
        any
    }

    /// Whether the modules are up to date with every change made in the GUI.
    pub(crate) fn is_done(&self) -> bool {
        let queue = self.0.lock();
        queue.waiting.is_empty() && !queue.running
    }

    /// Changes the setting at a dotted `path` of a module.
    pub(crate) fn change(
        &self,
        module: &Arc<dyn DynModule>,
        path: &str,
        change: impl FnOnce(FieldMut<'_>) -> Result<(), configuration::Error> + Send + 'static,
    ) {
        let (module, path) = (module.clone(), path.to_owned());
        self.push(move || {
            let Some(mut settings) = module.settings_mut() else {
                return;
            };
            match group::change(&mut *settings, &path, change) {
                Some(Ok(())) => {}
                // The GUI goes back to the module's value.
                Some(Err(error)) => log::warn!("cannot set {path} of {}: {error}", module.name()),
                None => log::warn!("{} has no setting {path}", module.name()),
            }
        });
    }

    /// Sets the setting at a dotted `path` of a module.
    pub(crate) fn set(&self, module: &Arc<dyn DynModule>, path: &str, value: serde_json::Value) {
        self.change(module, path, move |mut field| field.deserialize(value));
    }

    /// Picks an option of a choice or mode.
    pub(crate) fn select(&self, module: &Arc<dyn DynModule>, path: &str, name: String) {
        self.change(module, path, move |mut field| {
            if let Some(choice) = field.as_choice_mut() {
                choice.select_name(&name);
            }
            Ok(())
        });
    }
}

/// A module as it was when the GUI looked last.
#[derive(Clone)]
pub(crate) struct ModuleState {
    pub(crate) module: Arc<dyn DynModule>,
    pub(crate) enabled: bool,
    pub(crate) bind: Bind,
    pub(crate) settings: Vec<Node>,
}

impl PartialEq for ModuleState {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.module, &other.module)
            && self.enabled == other.enabled
            && self.bind == other.bind
            && self.settings == other.settings
    }
}

impl ModuleState {
    fn read(module: Arc<dyn DynModule>) -> Self {
        let settings = module
            .settings()
            .map_or_else(Vec::new, |settings| group::export(&*settings));
        Self {
            enabled: module.is_enabled(),
            bind: module.bind(),
            settings,
            module,
        }
    }

    pub(crate) fn has_settings(&self) -> bool {
        self.settings.iter().any(|setting| setting.visible)
    }

    /// Whether the module is about `search`, which is in lower case.
    pub(crate) fn matches(&self, search: &str) -> bool {
        let info = self.module.info();
        let has = |text: &str| text.to_lowercase().contains(search);
        has(info.name)
            || has(&title(info.name))
            || info.aliases.iter().any(|alias| has(alias))
            || info.description.is_some_and(has)
    }
}

pub(crate) fn read(modules: &ModuleManager) -> Vec<ModuleState> {
    modules.iter().map(ModuleState::read).collect()
}

/// Turns a name from code into one for people: `stop_on` and `StopOn` into `Stop on`.
/// Abbreviations stay as they are.
pub(crate) fn title(name: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut previous = ' ';
    for letter in name.chars() {
        if matches!(letter, '_' | '-' | ' ') {
            previous = ' ';
            continue;
        }
        let starts = previous == ' ' || letter.is_uppercase() && !previous.is_uppercase();
        match words.last_mut() {
            Some(word) if !starts => word.push(letter),
            _ => words.push(letter.into()),
        }
        previous = letter;
    }
    for (index, word) in words.iter_mut().enumerate() {
        let is_abbreviation = word.chars().count() > 1 && word.chars().all(char::is_uppercase);
        if is_abbreviation {
            continue;
        }
        let mut letters = word.chars();
        if let Some(first) = letters.next() {
            *word = if index == 0 {
                first.to_uppercase().chain(letters).collect()
            } else {
                word.to_lowercase()
            };
        }
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn names_are_made_readable() {
        for (name, expected) in [
            ("stop_on", "Stop on"),
            ("UsingItem", "Using item"),
            ("speed", "Speed"),
            ("maxCPS", "Max CPS"),
            ("Hit-Boxes 2", "Hit boxes 2"),
        ] {
            assert_eq!(title(name), expected);
        }
    }
}
