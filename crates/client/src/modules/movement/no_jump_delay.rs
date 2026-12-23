use module::{Module, module};

/// Removes the delay between jumps.
#[module(category = Movement)]
#[derive(Debug)]
pub struct NoJumpDelay {}

impl Module for NoJumpDelay {}
