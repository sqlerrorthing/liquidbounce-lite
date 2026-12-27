//! What the game calls the things in its registries.

use std::collections::HashMap;

use patchit_bindgen::Bindings;
use patchit_bindgen::classfile::{Constant, Insn, Opcode};

use crate::Result;

/// The IDs that classes like `MobEffects` give to their constants.
///
/// A static initializer makes one constant after the other. The first thing it needs for
/// each is the ID: a string, or a constant of another class, which got it the same way.
pub struct Ids<'a> {
    bindings: &'a Bindings,
    classes: HashMap<String, HashMap<String, String>>,
}

impl<'a> Ids<'a> {
    pub fn new(bindings: &'a Bindings) -> Self {
        Self {
            bindings,
            classes: HashMap::new(),
        }
    }

    /// The path of the ID of a static field, without `minecraft:`.
    pub fn get(&mut self, class: &str, field: &str) -> Result<Option<String>> {
        if !self.classes.contains_key(class) {
            self.classes.insert(class.to_owned(), HashMap::new());
            let ids = self.read(class)?;
            self.classes.insert(class.to_owned(), ids);
        }
        Ok(self.classes[class].get(field).cloned())
    }

    fn read(&mut self, name: &str) -> Result<HashMap<String, String>> {
        let mut ids = HashMap::new();
        let Some(class) = self.bindings.class(name) else {
            return Ok(ids);
        };
        let node = class.node()?;
        let initializer = node.methods.iter().find(|m| m.name.to_str() == "<clinit>");
        let mut id = None;
        for insn in initializer
            .and_then(|m| m.code.as_ref())
            .map_or(&[][..], |code| &code.insns)
        {
            match insn {
                Insn::Ldc(Constant::String(string)) if id.is_none() => {
                    id = Some(string.to_str().into_owned());
                }
                Insn::Field {
                    op,
                    owner,
                    name: field,
                    ..
                } => {
                    let (owner, field) = (owner.to_str(), field.to_str());
                    match *op {
                        Opcode::Putstatic if owner == name => {
                            if let Some(id) = id.take() {
                                ids.insert(field.into_owned(), id);
                            }
                        }
                        // The registry itself is not one of the things in it.
                        Opcode::Getstatic
                            if id.is_none()
                                && owner != name
                                && owner != "net/minecraft/core/registries/Registries" =>
                        {
                            id = self.get(&owner, &field)?;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(ids)
    }
}
