use module::{Category, DynModule, Input, InputAction, InputDevice, ModuleManager, keys};

/// Where the user is in the component `TabGui`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TabGuiState {
    pub category: usize,
    /// While a category is open.
    pub module: Option<usize>,
}

/// The modules of the tab GUI, by category.
fn is_listed(module: &dyn DynModule) -> bool {
    let info = module.info();
    info.category != Category::Client && !info.not_activatable
}

impl TabGuiState {
    /// The key of the component that shows it.
    pub(crate) const COMPONENT: &str = "tab_gui";

    /// Whether a module of `category` can show.
    pub fn lists(category: Category) -> bool {
        category != Category::Client
    }

    /// The arrows move, and Enter toggles a module.
    pub(crate) fn input(&mut self, input: Input, modules: &ModuleManager) {
        if input.device != InputDevice::Keyboard || input.action != InputAction::Press {
            return;
        }
        let listed: Vec<_> = modules.iter().filter(|it| is_listed(&**it)).collect();
        let mut categories: Vec<_> = listed.iter().map(|it| it.info().category).collect();
        categories.sort_unstable();
        categories.dedup();
        let Some(category) = categories.get(self.category) else {
            return;
        };
        let modules: Vec<_> = listed
            .iter()
            .filter(|it| it.info().category == *category)
            .collect();
        let step = |at: usize, count: usize| match input.key {
            keys::DOWN => (at + 1) % count,
            _ => (at + count - 1) % count,
        };
        match (input.key, self.module) {
            (keys::UP | keys::DOWN, None) => self.category = step(self.category, categories.len()),
            (keys::UP | keys::DOWN, Some(module)) => {
                self.module = Some(step(module, modules.len()));
            }
            (keys::LEFT, _) => self.module = None,
            (keys::RIGHT, None) => self.module = Some(0),
            (keys::ENTER, Some(module)) => {
                if let Some(module) = modules.get(module) {
                    module.toggle();
                }
            }
            _ => {}
        }
    }
}
