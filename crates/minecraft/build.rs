//! Passes on where the conversion of the packets is, which `bindings` generates.

use std::env;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    let conversion = env::var("DEP_MINECRAFT_CONVERSION")?;
    println!("cargo:rustc-env=PACKET_CONVERSION={conversion}");
    Ok(())
}
