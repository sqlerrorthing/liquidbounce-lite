//! Mixins for `net.minecraft.client.renderer.entity.state`.

mod entity_render_state;

pub use entity_render_state::{
    EntityRenderStateMixin, is_chams_target, is_revealed, set_chams_target, set_revealed,
};
