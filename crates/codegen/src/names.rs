//! Names of the game, the way they are written in Rust.

use proc_macro2::{Ident, Span, TokenStream};
use quote::format_ident;

/// Classes whose names are taken by other ones.
const RENAMED: &[(&str, &str)] = &[
    ("net/minecraft/server/dialog/Input", "DialogInput"),
    ("net/minecraft/world/level/block/Rotation", "BlockRotation"),
];

/// `a/b/Outer$Inner` is `OuterInner`.
pub fn type_name(class: &str) -> String {
    if let Some((_, name)) = RENAMED.iter().find(|(renamed, _)| *renamed == class) {
        return (*name).to_owned();
    }
    let simple = class.rsplit('/').next().unwrap_or(class);
    simple.replace(['$', '_'], "")
}

/// The name of a class without the ones around it.
pub fn inner_name(class: &str) -> &str {
    class.rsplit(['/', '$']).next().unwrap_or(class)
}

/// `yRot` is `y_rot`, `UUIDLeast` is `uuid_least`.
pub fn field(name: &str) -> Ident {
    let chars: Vec<char> = name.chars().collect();
    let mut snake = String::new();
    for (i, c) in chars.iter().enumerate() {
        let starts_word = c.is_uppercase()
            && i > 0
            && (!chars[i - 1].is_uppercase() || chars.get(i + 1).is_some_and(|c| c.is_lowercase()));
        if starts_word && !snake.ends_with('_') {
            snake.push('_');
        }
        snake.extend(c.to_lowercase());
    }
    match snake.as_str() {
        "type" | "match" | "move" | "mod" | "ref" | "use" | "where" | "loop" | "fn" | "in"
        | "impl" | "box" | "override" | "final" => Ident::new_raw(&snake, Span::call_site()),
        _ => format_ident!("{snake}"),
    }
}

/// `START_SPRINTING` and `wolf/sound_variant` are `StartSprinting` and `WolfSoundVariant`.
pub fn variant(name: &str) -> Ident {
    let mut camel = String::new();
    for word in name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let is_constant = word.chars().all(|c| !c.is_lowercase());
        let mut chars = word.chars();
        camel.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        if is_constant {
            camel.push_str(&chars.as_str().to_lowercase());
        } else {
            camel.push_str(chars.as_str());
        }
    }
    if camel.starts_with(|c: char| c.is_ascii_digit()) {
        camel.insert(0, 'N');
    }
    if camel == "Self" {
        camel.push('_');
    }
    format_ident!("{camel}")
}

/// The variant of an abstract class for the object in a static field of one of its sub
/// classes, of itself, or of the class around it.
pub fn singleton(class: &str, owner: &str, field: &str) -> Ident {
    let owner_name = inner_name(owner);
    match field {
        "INSTANCE" => format_ident!("{owner_name}"),
        _ if class.starts_with(owner) => variant(field),
        _ => format_ident!("{owner_name}{}", variant(field)),
    }
}

/// Whether only packets use the class, so that it is next to them.
pub fn is_of_packets(class: &str) -> bool {
    class.starts_with("net/minecraft/network/protocol/")
}

/// `entity.allay.hurt` is `ENTITY_ALLAY_HURT`.
pub fn constant(id: &str) -> Ident {
    let mut name: String = id
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
            _ => '_',
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, 'N');
    }
    format_ident!("{name}")
}

/// Of code that this crate has written itself.
pub fn tokens(code: &str) -> TokenStream {
    code.parse()
        .unwrap_or_else(|e| panic!("not Rust ({e}): {code}"))
}
