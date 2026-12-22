use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Serialize, Serializer};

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
    /// Whether a GUI should show it right now (see [`Group::is_visible`](crate::Group::is_visible)).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(flatten)]
    pub value: NodeValue,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Node {
    /// A visible node.
    pub fn new(name: impl Into<String>, description: Option<String>, value: NodeValue) -> Self {
        Self {
            name: name.into(),
            description,
            visible: true,
            value,
        }
    }
}

/// The schema of a value: its current value plus the metadata a GUI needs.
///
/// [`Node::values`] turns a tree into the plain values a config deserializes from
/// (what [`Config::import_schema`](crate::Config::import_schema) does).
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_chars: Option<usize>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        multiline: bool,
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

impl Node {
    /// The values of this tree without metadata, in the shape configs serialize to:
    /// `{"speed": 1.5, "mode": {"Motion": {...}}, "rotations": "Legit"}`.
    pub fn values(&self) -> Values<'_> {
        Values(&self.value)
    }
}

/// See [`Node::values`].
#[derive(Debug, Clone, Copy)]
pub struct Values<'a>(pub &'a NodeValue);

struct Fields<'a>(&'a [Node], Option<bool>);

impl Serialize for Fields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map =
            serializer.serialize_map(Some(self.0.len() + usize::from(self.1.is_some())))?;
        if let Some(enabled) = self.1 {
            map.serialize_entry("enabled", &enabled)?;
        }
        for node in self.0 {
            map.serialize_entry(&node.name, &Values(&node.value))?;
        }
        map.end()
    }
}

impl Serialize for Values<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            NodeValue::Bool { value } => serializer.serialize_bool(*value),
            NodeValue::Int { value, .. } => serializer.serialize_i64(*value),
            NodeValue::Float { value, .. } => serializer.serialize_f64(*value),
            NodeValue::Text { value, .. } | NodeValue::Choice { value, .. } => {
                serializer.serialize_str(value)
            }
            NodeValue::Mode { value, fields, .. } => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(value, &Fields(fields, None))?;
                map.end()
            }
            NodeValue::Group { fields } => Fields(fields, None).serialize(serializer),
            NodeValue::Toggle { enabled, fields } => {
                Fields(fields, Some(*enabled)).serialize(serializer)
            }
            NodeValue::List { items } => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(&Values(item))?;
                }
                seq.end()
            }
        }
    }
}
