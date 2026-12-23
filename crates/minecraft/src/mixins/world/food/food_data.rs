use client::Client;
use client::modules::movement::{Ignore, Sprint};
use patchit::prelude::*;

use crate::net::minecraft::world::food::FoodData;

#[mixin(target = FoodData)]
pub struct FoodDataMixin;

#[mixin_impl]
impl FoodDataMixin {
    #[modify_return_value(method = "hasEnoughFood")]
    fn ignore_hunger(original: bool) -> bool {
        original
            || Client::get()
                .modules()
                .is_running_and(|sprint: &Sprint| sprint.ignores(Ignore::Hunger))
    }
}
