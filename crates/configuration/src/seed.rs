use serde::de::{DeserializeSeed, Deserializer, Error as _};

use crate::{Field, Value};

/// Deserializes into an existing value; see [`Value::deserialize_in_place`].
#[derive(Debug)]
pub struct InPlace<'a> {
    pub value: &'a mut dyn Value,
    pub field: &'a Field,
}

impl<'de> DeserializeSeed<'de> for InPlace<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let mut erased = <dyn erased_serde::Deserializer>::erase(deserializer);
        self.value
            .deserialize_in_place(self.field, &mut erased)
            .map_err(D::Error::custom)
    }
}

impl std::fmt::Debug for dyn Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.export(&Field::ROOT))
    }
}
