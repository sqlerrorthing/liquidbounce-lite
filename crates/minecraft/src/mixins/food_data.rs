use client::Client;
use client::modules::Ignore;
use patchit::prelude::*;

use crate::net::minecraft::world::food::FoodData;

#[mixin(target = FoodData)]
pub struct FoodDataMixin;

#[mixin_impl]
impl FoodDataMixin {
    #[modify_return_value(method = "hasEnoughFood")]
    fn ignore_hunger(original: bool) -> bool {
        original || Client::get().sprint(|sprint| sprint.ignores(Ignore::Hunger))
    }
}
