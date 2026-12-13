use std::ops::{Deref, DerefMut};
use erased_serde::{Deserializer, Error};
use serde::{Deserialize, Serialize, Serializer};
use serde::de::DeserializeOwned;
use crate::value::{Value, ValueType};

pub struct Entry<T: ?Sized> {
    name: &'static str,
    value: T,
}

impl<T> Entry<T> {
    pub fn name(&self) -> &'static str {
        self.name
    }
}

impl<T> Deref for Entry<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T> DerefMut for Entry<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.value
    }
}

impl<T: Value + Serialize> Serialize for Entry<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer
    {
        #[derive(Serialize)]
        struct Helper<'a, T> {
            name: &'static str,
            r#type: ValueType,
            value: &'a T
        }

        Helper {
            name: self.name,
            r#type: self.value_type(),
            value: &self.value,
        }.serialize(serializer)
    }
}

impl<T: ?Sized + Value + Serialize> Value for Entry<T> {
    fn value_type(&self) -> ValueType {
        self.value.value_type()
    }

    fn set_from_deserializer(&mut self, deserializer: &mut dyn Deserializer) -> Result<(), Error> {
        #[derive(Deserialize)]
        struct Helper<T> {
            value: T
        }

        self.value = Helper::deserialize(deserializer)?.value;
        Ok(())
    }

    fn children(&self) -> Option<&'static [&Entry<dyn Value>]> {
        self.value.children()
    }

    fn children_mut(&mut self) -> Option<&'static [&mut Entry<dyn Value>]> {
        self.value.children_mut()
    }
}

fn b<T>() -> T {
    loop {}
}

fn a() {
    let a: Entry<u32> = b();
    let b: &Entry<dyn Value> = &a;
    b.children();
}