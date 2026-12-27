use super::EntityData;
use crate::{DVec3, Rotation};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionAndRotation {
    pub position: DVec3,
    pub rotation: Rotation,
}

/// A part of the data of an entity. The number depends on the class of the entity: each class
/// counts on from its super class.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityDataValue {
    pub id: i32,
    pub value: EntityData,
}
