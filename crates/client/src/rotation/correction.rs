use configuration::Config;

/// How the player moves while the server sees another rotation than the camera's.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementCorrection {
    /// Moves where the camera looks. Feels best and leaves sprinting alone, but the
    /// server can tell.
    Off,
    /// Moves where the rotation looks.
    Strict,
    /// Moves where the rotation looks, with the movement keys that come closest to the
    /// direction the player wants to go.
    #[config(default)]
    Silent,
    /// Turns the camera itself.
    ChangeLook,
}
