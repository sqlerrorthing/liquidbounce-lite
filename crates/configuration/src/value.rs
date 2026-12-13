use erased_serde::{Deserializer, Error};
use serde::{Deserialize, Serialize};
use crate::entry::Entry;

#[derive(Serialize, Deserialize, Eq, PartialEq, Copy, Clone)]
pub enum ValueType {
    String,
    Number,
    Configurable
}

pub trait Value: erased_serde::Serialize {
    fn value_type(&self) -> ValueType;
    
    fn set_from_deserializer(&mut self, deserializer: &mut dyn erased_serde::Deserializer) -> Result<(), erased_serde::Error>;
    
    fn children(&self) -> Option<&'static [&Entry<dyn Value>]>;

    fn children_mut(&mut self) -> Option<&'static [&mut Entry<dyn Value>]>;
}

macro_rules! primitives {
    ($(
        ($($ident:ident)+): $type:ident
    )+) => {$(
        $(
            impl Value for $ident {
                fn value_type(&self) -> ValueType {
                    ValueType::$type
                }
                
                fn set_from_deserializer(&mut self, deserializer: &mut dyn Deserializer) -> Result<(), Error> {
                    *self = <Self as Deserialize>::deserialize(deserializer)?;
                    Ok(())
                }
                
                fn children(&self) -> Option<&'static [&Entry<dyn Value>]> {
                    None
                }
                
                fn children_mut(&mut self) -> Option<&'static [&mut Entry<dyn Value>]> {
                    None
                }
            }
        )+
    )+};
}

primitives!(
    (
        u8 u16 u32 u64
        i8 i16 i32 i64
        f32 f64
    ): Number
    (String): String
);