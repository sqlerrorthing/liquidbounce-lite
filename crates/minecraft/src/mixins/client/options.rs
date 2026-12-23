use patchit::Result;
use patchit::prelude::*;

use crate::click_gui;
use crate::net::minecraft::client::Options;

#[mixin(target = Options)]
pub struct OptionsMixin;

#[mixin_impl]
impl OptionsMixin {
    /// The blur behind the GUI comes and goes with it.
    #[modify_return_value(method = "getMenuBackgroundBlurriness()I", at = return)]
    fn fade_blur(blurriness: i32) -> Result<i32> {
        let mut faded = blurriness;
        click_gui::with(|overlay| {
            faded = overlay.blurriness(blurriness);
            Ok(())
        })?;
        Ok(faded)
    }
}
