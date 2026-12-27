use bindings::java_object;
use bindings::net::minecraft::client::multiplayer::MultiPlayerGameMode;
use bindings::net::minecraft::client::Minecraft;

#[java_object(MultiPlayerGameMode)]
pub struct Interaction;


#[java_object]
impl Interaction {
    pub fn get() -> Option<Self> {
        Minecraft::get_instance().game_mode()
    }

    pub fn is_destroying(&self) -> bool {
        self.is_destroying()
    }
}
