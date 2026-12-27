//! Converts the packets, and most of what they are made of; see `codegen::conversion`.

use std::marker::PhantomData;

use client::packet;
use client::packet::data::{self, RegistryEntry};
use patchit::jni::objects::{
    JClass, JCollection, JList, JMap, JObject, JObjectArray, JPrimitiveArray, JSet, JString,
};
use patchit::{Env, Result};

use super::codec::{self, Codec};

include!(concat!(env!("OUT_DIR"), "/conversion.rs"));
