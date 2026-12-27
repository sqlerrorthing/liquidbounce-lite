//! What the class files say about types: generics, parameters' names, what may be null.

use std::collections::HashMap;

use patchit_bindgen::Class;
use patchit_bindgen::classfile::AccessFlags;
use patchit_bindgen::classfile::raw::{ClassFile, RawMember};

use crate::Result;

/// A type with its generics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JavaType {
    /// By its letter in descriptors.
    Primitive(char),
    /// `a/b/C$D`.
    Class(String, Vec<JavaType>),
    Array(Box<JavaType>),
    /// A type parameter.
    Variable(String),
    /// `?`
    Any,
}

impl JavaType {
    /// Of a descriptor or a signature.
    pub fn parse(signature: &str) -> Self {
        Parser(signature).ty()
    }

    /// With the arguments a sub class gives to its super class.
    fn substitute(&self, arguments: &HashMap<String, JavaType>) -> Self {
        let all = |types: &[Self]| types.iter().map(|ty| ty.substitute(arguments)).collect();
        match self {
            Self::Variable(name) => arguments.get(name).unwrap_or(&Self::Any).clone(),
            Self::Class(name, types) => Self::Class(name.clone(), all(types)),
            Self::Array(element) => Self::Array(Box::new(element.substitute(arguments))),
            Self::Primitive(_) | Self::Any => self.clone(),
        }
    }
}

struct Parser<'a>(&'a str);

impl<'a> Parser<'a> {
    fn eat(&mut self, c: char) -> bool {
        match self.0.strip_prefix(c) {
            Some(rest) => {
                self.0 = rest;
                true
            }
            None => false,
        }
    }

    fn until(&mut self, ends: &[char]) -> &'a str {
        let end = self.0.find(ends).unwrap_or(self.0.len());
        let (head, rest) = self.0.split_at(end);
        self.0 = rest;
        head
    }

    fn ty(&mut self) -> JavaType {
        let Some(first) = self.0.chars().next() else {
            return JavaType::Any;
        };
        self.0 = &self.0[first.len_utf8()..];
        match first {
            '[' => JavaType::Array(Box::new(self.ty())),
            '+' | '-' => self.ty(),
            '*' => JavaType::Any,
            'T' => {
                let name = self.until(&[';']).to_owned();
                self.eat(';');
                JavaType::Variable(name)
            }
            'L' => self.class(),
            letter => JavaType::Primitive(letter),
        }
    }

    fn class(&mut self) -> JavaType {
        let mut name = self.until(&['<', ';', '.']).to_owned();
        let mut arguments = Vec::new();
        loop {
            if self.eat('<') {
                arguments.clear();
                while !self.eat('>') {
                    arguments.push(self.ty());
                }
            } else if self.eat('.') {
                name.push('$');
                name.push_str(self.until(&['<', ';', '.']));
            } else {
                self.eat(';');
                return JavaType::Class(name, arguments);
            }
        }
    }

    /// `<T:Ljava/lang/Object;U::La/B;>`
    fn parameters(&mut self) -> Vec<String> {
        let mut names = Vec::new();
        if !self.eat('<') {
            return names;
        }
        while !self.eat('>') {
            names.push(self.until(&[':']).to_owned());
            while self.eat(':') {
                if !self.0.starts_with(':') {
                    self.ty();
                }
            }
        }
        names
    }
}

/// An instance field.
#[derive(Debug, Clone)]
pub struct Field {
    /// The class that declares it.
    pub owner: String,
    pub name: String,
    pub descriptor: String,
    pub ty: JavaType,
    pub is_nullable: bool,
}

/// A constructor whose parameters have names.
#[derive(Debug, Clone)]
pub struct Constructor {
    pub descriptor: String,
    pub parameters: Vec<String>,
}

/// The type parameters of a class.
pub fn type_parameters(class: Class<'_>) -> Result<Vec<String>> {
    let file = class.parse()?;
    let signature = signature(&file, &file.attributes)?;
    Ok(signature.map_or(Vec::new(), |signature| Parser(&signature).parameters()))
}

/// The instance fields of a class, those of its super classes first.
pub fn fields(class: Class<'_>) -> Result<Vec<Field>> {
    let file = class.parse()?;
    let mut fields = Vec::new();
    if let Some(parent) = class.super_class() {
        let mut arguments = HashMap::new();
        if let Some(signature) = signature(&file, &file.attributes)? {
            let mut parser = Parser(&signature);
            parser.parameters();
            if let JavaType::Class(_, types) = parser.ty() {
                arguments = type_parameters(parent)?.into_iter().zip(types).collect();
            }
        }
        for field in self::fields(parent)? {
            fields.push(Field {
                ty: field.ty.substitute(&arguments),
                ..field
            });
        }
    }
    for member in &file.fields {
        if member
            .access
            .intersects(AccessFlags::STATIC | AccessFlags::SYNTHETIC)
        {
            continue;
        }
        let descriptor = file
            .pool
            .utf8(member.descriptor_index)?
            .to_str()
            .into_owned();
        let signature = signature(&file, &member.attributes)?;
        fields.push(Field {
            owner: class.name().to_owned(),
            name: file.pool.utf8(member.name_index)?.to_str().into_owned(),
            ty: JavaType::parse(signature.as_deref().unwrap_or(&descriptor)),
            is_nullable: is_nullable(&file, member)?,
            descriptor,
        });
    }
    Ok(fields)
}

/// The static fields of a class with their types, in the order of the file.
pub fn static_fields(class: Class<'_>) -> Result<Vec<(String, JavaType)>> {
    let file = class.parse()?;
    let mut fields = Vec::new();
    for member in &file.fields {
        if !member.access.contains(AccessFlags::STATIC) {
            continue;
        }
        let descriptor = file.pool.utf8(member.descriptor_index)?;
        let signature = signature(&file, &member.attributes)?;
        let ty = JavaType::parse(signature.as_deref().unwrap_or(&descriptor.to_str()));
        let name = file.pool.utf8(member.name_index)?.to_str().into_owned();
        fields.push((name, ty));
    }
    Ok(fields)
}

pub fn constructors(class: Class<'_>) -> Result<Vec<Constructor>> {
    let file = class.parse()?;
    let mut constructors = Vec::new();
    for member in &file.methods {
        if file.pool.utf8(member.name_index)?.to_str() != "<init>" {
            continue;
        }
        let Some(data) = attribute(&file, member, "MethodParameters")? else {
            continue;
        };
        // A count, then the index of a name and flags for each.
        let mut parameters = Vec::new();
        for parameter in data[1..].as_chunks::<4>().0 {
            let name = u16::from_be_bytes([parameter[0], parameter[1]]);
            let name = file.pool.opt_utf8(name)?;
            parameters.push(name.map_or(String::new(), |name| name.to_str().into_owned()));
        }
        constructors.push(Constructor {
            descriptor: file
                .pool
                .utf8(member.descriptor_index)?
                .to_str()
                .into_owned(),
            parameters,
        });
    }
    Ok(constructors)
}

fn attribute<'a>(
    file: &ClassFile<'a>,
    member: &RawMember<'a>,
    name: &str,
) -> Result<Option<&'a [u8]>> {
    for attribute in &member.attributes {
        if file.attribute_name(attribute)?.to_str() == name {
            return Ok(Some(attribute.data));
        }
    }
    Ok(None)
}

fn signature(
    file: &ClassFile<'_>,
    attributes: &[patchit_bindgen::classfile::raw::RawAttribute<'_>],
) -> Result<Option<String>> {
    for attribute in attributes {
        if file.attribute_name(attribute)?.to_str() == "Signature" {
            let index = u16::from_be_bytes([attribute.data[0], attribute.data[1]]);
            return Ok(Some(file.pool.utf8(index)?.to_str().into_owned()));
        }
    }
    Ok(None)
}

/// Whether the type of a field itself, and not an argument of it, is `@Nullable`.
fn is_nullable(file: &ClassFile<'_>, member: &RawMember<'_>) -> Result<bool> {
    let Some(data) = attribute(file, member, "RuntimeVisibleTypeAnnotations")? else {
        return Ok(false);
    };
    let mut at = 2;
    // Those of the game have no elements, so the size of an annotation is known.
    while let Some([target, path_length, rest @ ..]) = data.get(at..) {
        const FIELD: u8 = 0x13;
        let path = usize::from(*path_length) * 2;
        let (Some(steps), Some([high, low, 0, 0, ..])) = (rest.get(..path), rest.get(path..))
        else {
            break;
        };
        let name = file.pool.utf8(u16::from_be_bytes([*high, *low]))?;
        // The type of an array is behind a step into it, `Object @Nullable []` has none.
        // The path to a nested class is made of zeros.
        if *target == FIELD
            && steps.iter().all(|step| *step == 0)
            && name.to_str().ends_with("/Nullable;")
        {
            return Ok(true);
        }
        at += 2 + path + 4;
    }
    Ok(false)
}
