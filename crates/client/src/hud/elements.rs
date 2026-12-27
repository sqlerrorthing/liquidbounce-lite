use std::any::TypeId;
use std::fmt::{self, Debug};
use std::sync::atomic::{AtomicU64, Ordering};

use configuration::{
    Field, FieldMut, FieldRef, Group, InPlace, Kind, NodeValue, Setting, Value, group,
};
use events::{EventListener, Subscriber};
use module::__private::inventory;
use serde::de::{SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserializer, Serialize, Serializer};

use super::Placement;

/// The settings of a component. Every `#[derive(Config, Debug, Clone, PartialEq)]` struct
/// can be that.
pub trait Settings: Value + Group + Debug {
    fn boxed(&self) -> Box<dyn Settings>;

    fn equals(&self, other: &dyn Settings) -> bool;
}

impl<T: Value + Group + Debug + Clone + PartialEq> Settings for T {
    fn boxed(&self) -> Box<dyn Settings> {
        Box::new(self.clone())
    }

    fn equals(&self, other: &dyn Settings) -> bool {
        other.get::<T>() == Some(self)
    }
}

impl dyn Settings {
    /// As the struct of a component, if it is this one.
    pub fn get<T: Settings>(&self) -> Option<&T> {
        (self as &dyn Value).downcast_ref()
    }
}

/// What there is to know about a component. `#[component]` registers one.
#[derive(Debug)]
pub struct ComponentInfo {
    pub name: &'static str,
    pub description: &'static str,
    /// Where its elements are until they are moved.
    pub placement: Placement,
    /// Whether the user can add any number of it.
    pub is_many: bool,
    enabled: bool,
    field: Field,
    settings: fn() -> Box<dyn Settings>,
    type_id: TypeId,
}

inventory::collect!(ComponentInfo);

impl ComponentInfo {
    /// The configs have it under its `key`.
    pub const fn new<T: Settings + Default>(
        name: &'static str,
        key: &'static str,
        description: &'static str,
        placement: Placement,
    ) -> Self {
        Self {
            name,
            description,
            placement,
            is_many: false,
            enabled: false,
            field: Field::new(key, key, &()).with_description(description),
            settings: || Box::new(T::default()),
            type_id: TypeId::of::<T>(),
        }
    }

    /// It shows from the beginning.
    #[must_use]
    pub const fn enabled(mut self) -> Self {
        self.enabled = true;
        self
    }

    /// The user can add any number of it.
    #[must_use]
    pub const fn many(mut self) -> Self {
        self.is_many = true;
        self
    }

    /// All components, by name.
    pub fn all() -> Vec<&'static Self> {
        let mut all: Vec<_> = inventory::iter::<Self>.into_iter().collect();
        all.sort_unstable_by_key(|info| info.name);
        all
    }

    fn element(&'static self) -> Element {
        static IDS: AtomicU64 = AtomicU64::new(0);
        Element {
            id: IDS.fetch_add(1, Ordering::Relaxed),
            info: self,
            enabled: self.enabled || self.is_many,
            placement: self.placement,
            settings: (self.settings)(),
        }
    }
}

/// A component on the screen. In a config, its place is next to its settings.
#[derive(Debug)]
pub struct Element {
    /// Stays the same in clones and when the element changes, while its path may not.
    pub id: u64,
    pub info: &'static ComponentInfo,
    /// Those the user can add any number of are always enabled.
    pub enabled: bool,
    pub placement: Placement,
    pub settings: Box<dyn Settings>,
}

static ENABLED: Field = Field::new("enabled", "enabled", &());
static PLACEMENT: Field = Field::new("placement", "placement", &());

impl Element {
    /// Whether a field is one of the component's own.
    fn is_setting(field: &'static Field) -> bool {
        !std::ptr::eq(field, &ENABLED) && !std::ptr::eq(field, &PLACEMENT)
    }
}

impl Clone for Element {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            info: self.info,
            enabled: self.enabled,
            placement: self.placement,
            settings: self.settings.boxed(),
        }
    }
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        self.enabled == other.enabled
            && self.placement == other.placement
            && self.settings.equals(&*other.settings)
    }
}

impl Group for Element {
    fn fields(&self) -> Vec<FieldRef<'_>> {
        let mut fields = Vec::new();
        if !self.info.is_many {
            fields.push(FieldRef::new(&ENABLED, &self.enabled));
        }
        fields.push(FieldRef::new(&PLACEMENT, &self.placement));
        fields.extend(self.settings.fields());
        fields
    }

    fn fields_mut(&mut self) -> Vec<FieldMut<'_>> {
        let mut fields = Vec::new();
        if !self.info.is_many {
            fields.push(FieldMut::new(&ENABLED, &mut self.enabled));
        }
        fields.push(FieldMut::new(&PLACEMENT, &mut self.placement));
        fields.extend(self.settings.fields_mut());
        fields
    }

    fn changed(&mut self, field: &'static Field) {
        if Self::is_setting(field) {
            self.settings.changed(field);
        }
    }

    fn is_visible(&self, field: &'static Field) -> bool {
        !Self::is_setting(field) || self.settings.is_visible(field)
    }
}

/// The elements of one component: exactly one, unless the user can add any number.
#[derive(Debug, Clone)]
struct Slot {
    info: &'static ComponentInfo,
    elements: Vec<Element>,
}

impl Slot {
    fn new(info: &'static ComponentInfo) -> Self {
        let elements = if info.is_many {
            Vec::new()
        } else {
            vec![info.element()]
        };
        Self { info, elements }
    }

    fn value(&self) -> &dyn Value {
        if self.info.is_many {
            self
        } else {
            &self.elements[0]
        }
    }

    fn value_mut(&mut self) -> &mut dyn Value {
        if self.info.is_many {
            self
        } else {
            &mut self.elements[0]
        }
    }

    fn path(&self, index: usize) -> String {
        if self.info.is_many {
            format!("{}.{index}", self.info.field.key)
        } else {
            self.info.field.key.to_owned()
        }
    }
}

/// The elements of the HUD: every registered component, with its place and settings.
#[derive(Debug, Clone)]
pub struct Elements(Vec<Slot>);

/// An element that shows.
#[derive(Debug, Clone)]
pub struct Shown<'a> {
    /// The path of its settings within the [`Elements`].
    pub path: String,
    pub element: &'a Element,
}

impl Default for Elements {
    fn default() -> Self {
        Self::of(ComponentInfo::all())
    }
}

impl PartialEq for Elements {
    fn eq(&self, other: &Self) -> bool {
        let ours = self.0.iter().map(|slot| &slot.elements);
        ours.eq(other.0.iter().map(|slot| &slot.elements))
    }
}

impl Elements {
    fn of(components: Vec<&'static ComponentInfo>) -> Self {
        Self(components.into_iter().map(Slot::new).collect())
    }

    /// Those that show, from the lowest to the topmost.
    pub fn shown(&self) -> Vec<Shown<'_>> {
        let mut shown: Vec<_> = self
            .0
            .iter()
            .flat_map(|slot| {
                let elements = slot.elements.iter().enumerate();
                elements
                    .filter(|(_, element)| element.enabled)
                    .map(|(index, element)| Shown {
                        path: slot.path(index),
                        element,
                    })
            })
            .collect();
        shown.sort_by_key(|shown| shown.element.placement.layer);
        shown
    }

    /// Whether the component `T` shows.
    pub fn shows<T: Settings>(&self) -> bool {
        self.shows_any(|info| info.type_id == TypeId::of::<T>())
    }

    /// Whether the component with this key shows.
    pub fn shows_key(&self, key: &str) -> bool {
        self.shows_any(|info| info.field.key == key)
    }

    fn shows_any(&self, is_it: impl Fn(&ComponentInfo) -> bool) -> bool {
        let slot = self.0.iter().find(|slot| is_it(slot.info));
        slot.is_some_and(|slot| slot.elements.iter().any(|element| element.enabled))
    }

    /// Whether another element of this component can be shown.
    pub fn can_add(&self, component: &ComponentInfo) -> bool {
        component.is_many || !self.shows_key(component.field.key)
    }

    /// Shows another element, over the others.
    pub fn add(&mut self, component: &'static ComponentInfo) {
        let layer = self.next_layer();
        let slot = self
            .0
            .iter_mut()
            .find(|slot| std::ptr::eq(slot.info, component));
        let Some(slot) = slot else {
            return;
        };
        if component.is_many {
            slot.elements.push(component.element());
        }
        if let Some(element) = slot.elements.last_mut() {
            element.enabled = true;
            element.placement.layer = layer;
        }
    }

    /// Takes away the element at a [path](Shown::path).
    pub fn remove(&mut self, path: &str) {
        let Some((slot, index)) = self.position(path) else {
            return;
        };
        if slot.info.is_many {
            slot.elements.remove(index);
        } else {
            slot.elements[index].enabled = false;
        }
    }

    /// Gives the element at a [path](Shown::path) its first settings and place back.
    pub fn reset(&mut self, path: &str) {
        if let Some(element) = self.element_mut(path) {
            *element = Element {
                id: element.id,
                enabled: element.enabled,
                placement: Placement {
                    layer: element.placement.layer,
                    ..element.info.placement
                },
                ..element.info.element()
            };
        }
    }

    /// The element at a [path](Shown::path), whether it shows or not.
    pub fn element_mut(&mut self, path: &str) -> Option<&mut Element> {
        let (slot, index) = self.position(path)?;
        slot.elements.get_mut(index)
    }

    fn position(&mut self, path: &str) -> Option<(&mut Slot, usize)> {
        let (key, index) = match path.split_once('.') {
            Some((key, index)) => (key, index.parse().ok()?),
            None => (path, 0),
        };
        let slot = self.0.iter_mut().find(|slot| slot.info.field.key == key)?;
        (index < slot.elements.len()).then_some((slot, index))
    }

    /// The layer over all others.
    pub fn next_layer(&self) -> u32 {
        let layers = self.shown().into_iter();
        let top = layers.map(|shown| shown.element.placement.layer).max();
        top.map_or(0, |top| top.saturating_add(1))
    }
}

impl Group for Elements {
    fn fields(&self) -> Vec<FieldRef<'_>> {
        let slots = self.0.iter();
        slots
            .map(|slot| FieldRef::new(&slot.info.field, slot.value()))
            .collect()
    }

    fn fields_mut(&mut self) -> Vec<FieldMut<'_>> {
        let slots = self.0.iter_mut();
        slots
            .map(|slot| FieldMut::new(&slot.info.field, slot.value_mut()))
            .collect()
    }
}

/// Elements are drawn, but listen to nothing.
macro_rules! plain_listeners {
    ($($ty:ty),+) => {$(
        impl EventListener for $ty {
            fn subscribe(_: &mut Subscriber<'_, Self>) {}
        }

        impl Setting for $ty {
            type Options = ();
            const OPTIONS: () = ();
        }
    )+};
}

plain_listeners!(Element, Slot, Elements);

impl Serialize for Elements {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        group::serialize(self, serializer)
    }
}

impl Serialize for Element {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        group::serialize(self, serializer)
    }
}

impl Serialize for Slot {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut list = serializer.serialize_seq(Some(self.elements.len()))?;
        for element in &self.elements {
            list.serialize_element(element)?;
        }
        list.end()
    }
}

impl Value for Elements {
    fn kind(&self) -> Kind {
        Kind::Group
    }

    fn deserialize_in_place<'de>(
        &mut self,
        _: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        group::deserialize_in_place(self, &[], deserializer)
    }

    fn export(&self, _: &Field) -> NodeValue {
        NodeValue::Group {
            fields: group::export(self),
        }
    }

    fn as_group(&self) -> Option<&dyn Group> {
        Some(self)
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        Some(self)
    }
}

impl Value for Element {
    fn kind(&self) -> Kind {
        if self.info.is_many {
            Kind::Group
        } else {
            Kind::Toggle
        }
    }

    fn deserialize_in_place<'de>(
        &mut self,
        _: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        group::deserialize_in_place(self, &[], deserializer)
    }

    fn export(&self, _: &Field) -> NodeValue {
        let mut fields = group::export(self);
        if self.info.is_many {
            return NodeValue::Group { fields };
        }
        fields.retain(|node| node.name != ENABLED.name);
        NodeValue::Toggle {
            enabled: self.enabled,
            fields,
        }
    }

    fn as_group(&self) -> Option<&dyn Group> {
        Some(self)
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        Some(self)
    }
}

/// A list of elements.
impl Value for Slot {
    fn kind(&self) -> Kind {
        Kind::List
    }

    fn deserialize_in_place<'de>(
        &mut self,
        _: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        self.elements = deserializer.deserialize_seq(ElementsVisitor(self.info))?;
        Ok(())
    }

    fn export(&self, field: &Field) -> NodeValue {
        let elements = self.elements.iter();
        NodeValue::List {
            items: elements.map(|element| element.export(field)).collect(),
        }
    }

    fn item(&self, index: usize) -> Option<&dyn Value> {
        self.elements.get(index).map(|it| it as &dyn Value)
    }

    fn item_mut(&mut self, index: usize) -> Option<&mut dyn Value> {
        self.elements.get_mut(index).map(|it| it as &mut dyn Value)
    }
}

struct ElementsVisitor(&'static ComponentInfo);

impl<'de> Visitor<'de> for ElementsVisitor {
    type Value = Vec<Element>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a list of {}", self.0.name)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Vec<Element>, A::Error> {
        let mut elements = Vec::new();
        loop {
            let mut element = self.0.element();
            let read = list.next_element_seed(InPlace {
                value: &mut element,
                field: &Field::ROOT,
            })?;
            if read.is_none() {
                return Ok(elements);
            }
            elements.push(element);
        }
    }
}

#[cfg(test)]
mod tests {
    use configuration::Config;

    use super::super::{HorizontalAnchor, VerticalAnchor};
    use super::*;

    #[derive(Config, Debug, Clone, PartialEq)]
    struct Clock {
        seconds: bool,
    }

    #[derive(Config, Debug, Clone, PartialEq)]
    struct Note {
        #[config(default = "Note".to_owned())]
        text: String,
    }

    const PLACEMENT: Placement =
        Placement::new(HorizontalAnchor::Left, 15, VerticalAnchor::Top, 15);
    static CLOCK: ComponentInfo =
        ComponentInfo::new::<Clock>("Clock", "clock", "", PLACEMENT).enabled();
    static NOTE: ComponentInfo = ComponentInfo::new::<Note>("Note", "note", "", PLACEMENT).many();

    fn elements() -> Elements {
        Elements::of(vec![&CLOCK, &NOTE])
    }

    fn paths(elements: &Elements) -> Vec<String> {
        elements.shown().into_iter().map(|it| it.path).collect()
    }

    #[test]
    fn they_are_added_and_removed() {
        let mut elements = elements();
        assert_eq!(paths(&elements), ["clock"]);
        assert!(elements.shows::<Clock>() && !elements.shows::<Note>());
        elements.add(&NOTE);
        elements.add(&NOTE);
        elements.set("note.1.text", "Second".to_owned()).unwrap();
        elements.remove("clock");
        assert!(elements.can_add(&CLOCK) && elements.can_add(&NOTE));
        elements.add(&CLOCK);
        // The last one is over the others.
        assert_eq!(paths(&elements), ["note.0", "note.1", "clock"]);

        elements.remove("note.0");
        assert_eq!(elements.get::<String>("note.0.text").unwrap(), "Second");
        elements.reset("note.0");
        assert_eq!(elements.get::<String>("note.0.text").unwrap(), "Note");
        assert_eq!(elements.element_mut("note.0").unwrap().placement.layer, 2);
        elements.remove("note.7");
        assert_eq!(paths(&elements), ["note.0", "clock"]);
    }

    #[test]
    fn they_are_saved() {
        let mut saved = elements();
        saved.add(&NOTE);
        saved.set("note.0.text", "Saved".to_owned()).unwrap();
        saved.set("clock.seconds", true).unwrap();
        saved.element_mut("clock").unwrap().placement.shift((5, 5));
        saved.remove("clock");

        let mut json = elements();
        json.update(serde_json::to_value(&saved).unwrap()).unwrap();
        assert_eq!(json, saved);
        let mut binary = elements();
        binary.load_bytes(&saved.to_bytes().unwrap()).unwrap();
        assert_eq!(binary, saved);
    }
}
