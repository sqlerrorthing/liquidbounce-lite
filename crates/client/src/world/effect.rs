//! [`Effect`].

use bindings::java::{for_each, java};
use bindings::net::minecraft::network::chat::Component;
use bindings::net::minecraft::world::effect::MobEffectInstance;
use bindings::net::minecraft::world::entity::LivingEntity;
use bindings::{Env, FromJava, Result};

/// A status effect, like speed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Effect {
    /// Like `minecraft:speed`.
    pub id: String,
    pub name: String,
    /// 1 for the weakest.
    pub level: u32,
    /// `None` if it does not end.
    pub seconds: Option<u32>,
}

impl<'local> FromJava<'local, MobEffectInstance<'local>> for Effect {
    fn from_java(env: &mut Env<'local>, java: MobEffectInstance<'local>) -> Result<Self> {
        let id = java!(env, java.get_effect().get_registered_name());
        let name = java!(
            env,
            Component::translatable_string(&java.get_description_id())
                .to::<Component>()
                .get_string()
        );
        let (amplifier, duration) = (java.get_amplifier(env)?, java.get_duration(env)?);
        Ok(Self {
            id: String::from_java(env, id)?,
            name: String::from_java(env, name)?,
            level: u32::from_java(env, amplifier)? + 1,
            seconds: if java.is_infinite_duration(env)? {
                None
            } else {
                Some(u32::from_java(env, duration)? / 20)
            },
        })
    }
}

/// By name: the game has them in no particular order.
pub(super) fn effects(env: &mut Env, entity: &LivingEntity) -> Result<Vec<Effect>> {
    let active = entity.get_active_effects(env)?;
    let mut effects = Vec::new();
    for_each(env, active, |env, effect| {
        let effect = env.cast_local::<MobEffectInstance>(effect)?;
        effects.push(Effect::from_java(env, effect)?);
        Ok(())
    })?;
    effects.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(effects)
}
