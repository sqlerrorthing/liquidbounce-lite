use serde::{Deserialize, Serialize};

use crate::Kind;

/// A named value in an exported schema.
///
/// Serializes (e.g. to JSON) as `{"name": ..., "type": ..., ...}`:
///
/// ```json
/// {"name": "speed", "description": "Horizontal speed.", "type": "float",
///  "value": 1.5, "min": 0.1, "max": 10.0, "step": 0.1}
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(flatten)]
    pub value: NodeValue,
}

/// The schema of a value: its current value plus the metadata a GUI needs.
///
/// When importing, only the value parts are read (`value`, `enabled`, `fields`,
/// `items`); metadata like `min`/`choices` may be left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeValue {
    Bool {
        value: bool,
    },
    Int {
        value: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suffix: Option<String>,
    },
    Float {
        value: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suffix: Option<String>,
    },
    Text {
        value: String,
    },
    Choice {
        value: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        choices: Vec<String>,
    },
    Mode {
        value: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        choices: Vec<String>,
        /// Fields of the selected mode.
        #[serde(default)]
        fields: Vec<Node>,
    },
    Group {
        #[serde(default)]
        fields: Vec<Node>,
    },
    Toggle {
        enabled: bool,
        #[serde(default)]
        fields: Vec<Node>,
    },
    List {
        #[serde(default)]
        items: Vec<NodeValue>,
    },
}

impl NodeValue {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Bool { .. } => Kind::Bool,
            Self::Int { .. } => Kind::Int,
            Self::Float { .. } => Kind::Float,
            Self::Text { .. } => Kind::Text,
            Self::Choice { .. } => Kind::Choice,
            Self::Mode { .. } => Kind::Mode,
            Self::Group { .. } => Kind::Group,
            Self::Toggle { .. } => Kind::Toggle,
            Self::List { .. } => Kind::List,
        }
    }

    /// The fields of a group, toggle or mode.
    pub fn fields(&self) -> &[Node] {
        match self {
            Self::Group { fields } | Self::Toggle { fields, .. } | Self::Mode { fields, .. } => {
                fields
            }
            _ => &[],
        }
    }
}

impl Node {
    /// Looks up a nested node by a dotted path of names.
    pub fn find(&self, path: &str) -> Option<&Node> {
        path.split('.').try_fold(self, |node, name| {
            node.value.fields().iter().find(|n| n.name == name)
        })
    }
}
