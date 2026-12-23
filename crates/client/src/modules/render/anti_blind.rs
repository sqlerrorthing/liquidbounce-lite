use configuration::{Choice, Config, MultiChoice};
use module::{Module, module};

/// What the game shows, and may be in the way.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoRender {
    Blinding,
    Darkness,
    Nausea,
    /// Of players.
    Armor,
    MobInSpawner,
    EnchantTableBook,
    EatParticles,
    BlockBreakParticles,
    BlockBreakOverlay,
    Title,
    PumpkinBlur,
    LiquidsFog,
    PowderSnowFog,
    /// The item that flies over the screen, like a totem.
    FloatingItems,
    MapContents,
    MapMarkers,
    PortalOverlay,
    /// The block that the head is in.
    WallOverlay,
    FallingBlocks,
    BeaconBeams,
    SkylightUpdates,
    GuiBackground,
    SpyglassOverlay,
    SignText,
    InvisibleEntities,
    BossBars,
    ExplosionParticles,
    WorldBorder,
    FallingLeaves,
}

/// Hides what blocks your view.
#[module(category = Render, aliases("NoRender"))]
#[derive(Debug)]
pub struct AntiBlind {
    /// What is still shown.
    #[config(default = shown_by_default())]
    pub do_render: MultiChoice<DoRender>,
    /// How well you see the fire when you burn.
    #[config(range = 0..=100, default = 100, suffix = "%")]
    pub fire_opacity: u32,
    pub no_particles: bool,
    /// Closes the loading screen once the server sent the world, without waiting for the
    /// chunks to be built.
    pub skip_terrain_loading: bool,
}

impl Module for AntiBlind {}

impl AntiBlind {
    pub fn hides(&self, what: DoRender) -> bool {
        !self.do_render.contains(&what)
    }
}

fn shown_by_default() -> MultiChoice<DoRender> {
    let mut shown = MultiChoice::default();
    for index in 0..DoRender::default().variants().len() {
        shown.set_index(index, true);
    }
    for hidden in [
        DoRender::Blinding,
        DoRender::Darkness,
        DoRender::Nausea,
        DoRender::PumpkinBlur,
        DoRender::LiquidsFog,
        DoRender::PowderSnowFog,
        DoRender::FloatingItems,
        DoRender::PortalOverlay,
        DoRender::WallOverlay,
    ] {
        shown.remove(&hidden);
    }
    shown
}
