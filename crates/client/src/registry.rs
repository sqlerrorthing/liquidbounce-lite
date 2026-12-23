//! Names of the game's registries in settings.

/// The namespace that a name without one is in.
const DEFAULT_NAMESPACE: &str = "minecraft:";

/// Whether the names of a setting, like `ender_chest` or `minecraft:ender_chest`, have
/// `id`, the identifier of a block, an entity, ...
pub fn lists(names: &[String], id: &str) -> bool {
    let path = |name: &str| {
        let name = name.trim().to_ascii_lowercase();
        match name.strip_prefix(DEFAULT_NAMESPACE) {
            Some(path) => path.to_owned(),
            None => name,
        }
    };
    let id = path(id);
    names.iter().any(|name| path(name) == id)
}
