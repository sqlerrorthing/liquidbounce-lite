//! Generates the packets, and what they are made of, from the classes of the game.

fn main() -> codegen::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let model = codegen::model()?;
    codegen::write("game.rs", codegen::data::game(&model))?;
    codegen::write("packets.rs", codegen::data::packets(&model))
}
