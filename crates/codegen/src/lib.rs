//! Generates the packets of the game, and all they are made of, from the classes in its jar:
//! [`data`] writes the classes that `client` has instead, and [`conversion`] what `minecraft`
//! needs to turn one into the other. Both start from the same [`Model`].

pub mod conversion;
pub mod data;
mod ids;
pub mod jar;
mod java;
mod model;
mod names;

use std::error::Error;
use std::path::Path;
use std::{env, fs, result};

use patchit_bindgen::Builder;
use proc_macro2::TokenStream;

pub use model::Model;

pub type Result<T, E = Box<dyn Error>> = result::Result<T, E>;

/// Writes code into the directory of the build script, for `include!`.
pub fn write(file: &str, code: TokenStream) -> Result<()> {
    let code = prettyplease::unparse(&syn::parse2(code)?);
    fs::write(Path::new(&env::var("OUT_DIR")?).join(file), code)?;
    Ok(())
}

/// Reads the jar, without making any bindings.
pub fn model() -> Result<Model> {
    let bindings = Builder::new().jar(jar::client_jar()?).generate()?;
    Model::new(&bindings)
}
