//! Groups of named values, and the helpers `#[derive(Config)]` builds them from.

use crate::codec;
use crate::{ErrorKind, Errors, Field, FieldMut, FieldRef, Kind, Node, NodeValue, Value};

/// A set of named values; LiquidBounce's `ValueGroup`.
///
/// Iterate it to build a GUI: every [`FieldMut`] can be downcast to its concrete type,
/// set, or opened as a nested group / choice.
pub trait Group {
    fn fields(&self) -> Vec<FieldRef<'_>>;

    fn fields_mut(&mut self) -> Vec<FieldMut<'_>>;

    fn field(&self, name: &str) -> Option<FieldRef<'_>> {
        self.fields().into_iter().find(|f| f.name() == name)
    }

    fn field_mut(&mut self, name: &str) -> Option<FieldMut<'_>> {
        self.fields_mut().into_iter().find(|f| f.name() == name)
    }
}

impl std::fmt::Debug for dyn Group + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.fields()).finish()
    }
}

/// Looks a value up by a dotted path of field names, e.g. `"mode.speed"`. A mode's
/// fields are reached through the mode itself (`mode.speed` is `speed` of the active mode).
pub fn find<'a>(group: &'a dyn Group, path: &str) -> Option<FieldRef<'a>> {
    let (head, rest) = match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest)),
        None => (path, None),
    };
    let field = group.fields().into_iter().find(|f| f.name() == head)?;
    match rest {
        None => Some(field),
        Some(rest) => find(field.as_group()?, rest),
    }
}

/// Mutable [`find`].
pub fn find_mut<'a>(group: &'a mut dyn Group, path: &str) -> Option<FieldMut<'a>> {
    let (head, rest) = match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest)),
        None => (path, None),
    };
    let field = group.fields_mut().into_iter().find(|f| f.name() == head)?;
    match rest {
        None => Some(field),
        Some(rest) => find_mut(field.into_group()?, rest),
    }
}

/// Calls `f` for every value in the tree (depth first, parents before children) with
/// its dotted path; LiquidBounce's `collectValuesRecursively`.
pub fn visit(group: &dyn Group, f: &mut dyn FnMut(&str, FieldRef<'_>)) {
    fn walk(group: &dyn Group, prefix: &str, f: &mut dyn FnMut(&str, FieldRef<'_>)) {
        for field in group.fields() {
            let path = join(prefix, field.name());
            f(&path, field);
            if let Some(inner) = field.as_group() {
                walk(inner, &path, f);
            }
        }
    }
    walk(group, "", f);
}

/// Mutable [`visit`].
pub fn visit_mut(group: &mut dyn Group, f: &mut dyn FnMut(&str, &mut FieldMut<'_>)) {
    fn walk(group: &mut dyn Group, prefix: &str, f: &mut dyn FnMut(&str, &mut FieldMut<'_>)) {
        for mut field in group.fields_mut() {
            let path = join(prefix, field.name());
            f(&path, &mut field);
            if let Some(inner) = field.into_group() {
                walk(inner, &path, f);
            }
        }
    }
    walk(group, "", f);
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}

/// Binary form of a group: a sequence of `[key: u16 LE][len: varint][payload]` records.
pub fn encode(group: &dyn Group, out: &mut Vec<u8>) {
    for field in group.fields() {
        codec::write_record(out, field.field().key, |out| field.value().encode(out));
    }
}

/// Reads [`encode`]d records into the fields with matching keys. Unknown keys are
/// skipped, fields without a record keep their value.
pub fn decode(group: &mut dyn Group, bytes: &[u8], errors: &mut Errors) {
    let mut fields = group.fields_mut();
    for record in codec::records(bytes) {
        let (key, payload) = match record {
            Ok(record) => record,
            Err(kind) => return errors.push(kind),
        };
        if let Some(field) = fields.iter_mut().find(|f| f.field().key == key) {
            let meta = field.field();
            errors.scope(meta.name, |errors| {
                field.value_mut().decode(payload, meta, errors)
            });
        }
    }
}

pub fn export(group: &dyn Group) -> Vec<Node> {
    group.fields().iter().map(FieldRef::export).collect()
}

/// The fields of a value if it is a group, nothing otherwise.
pub fn export_inner(value: &dyn Value, field: &Field) -> Vec<Node> {
    match value.export(field) {
        NodeValue::Group { fields } => fields,
        _ => Vec::new(),
    }
}

/// Applies nodes to the fields with the same name (exact first, then ignoring ASCII
/// case). Fields without a node keep their value; nodes without a field are errors.
pub fn import(group: &mut dyn Group, nodes: &[Node], errors: &mut Errors) {
    let mut fields = group.fields_mut();
    for node in nodes {
        let index = fields
            .iter()
            .position(|f| f.name() == node.name)
            .or_else(|| {
                fields
                    .iter()
                    .position(|f| f.name().eq_ignore_ascii_case(&node.name))
            });
        match index {
            Some(index) => {
                let field = &mut fields[index];
                let meta = field.field();
                errors.scope(meta.name, |errors| {
                    field.value_mut().import(&node.value, meta, errors)
                });
            }
            None => errors.push(ErrorKind::UnknownField(node.name.clone())),
        }
    }
}

pub fn import_value(group: &mut dyn Group, value: &NodeValue, errors: &mut Errors) {
    match value {
        NodeValue::Group { fields } | NodeValue::Toggle { fields, .. } => {
            import(group, fields, errors)
        }
        other => errors.mismatch(Kind::Group, other),
    }
}

pub fn import_inner(value: &mut dyn Value, nodes: &[Node], errors: &mut Errors) {
    if let Some(group) = value.as_group_mut() {
        import(group, nodes, errors);
    } else if let Some(node) = nodes.first() {
        errors.push(ErrorKind::UnknownField(node.name.clone()));
    }
}
