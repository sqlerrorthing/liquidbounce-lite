use client::modules::render::DoRender;
use patchit::Result;
use patchit::jni::objects::JObjectArray;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::util::FormattedCharSequence;
use crate::net::minecraft::world::level::block::entity::SignText;

/// How many lines a side of a sign has.
const LINES: usize = 4;

#[mixin(target = SignText)]
pub struct SignTextMixin;

#[mixin_impl]
impl SignTextMixin {
    #[inject(method = "getRenderMessages", at = head, cancellable)]
    fn hide_text<'env>(
        env: &mut Env<'env>,
        ci: &CallbackInfoReturnable<'env, JObjectArray<'env, FormattedCharSequence<'env>>>,
    ) -> Result<()> {
        if hides(DoRender::SignText) {
            let empty = FormattedCharSequence::empty(env)?;
            let lines = JObjectArray::<FormattedCharSequence>::new(env, LINES, &empty)?;
            ci.set_return_value(env, lines)?;
        }
        Ok(())
    }
}
