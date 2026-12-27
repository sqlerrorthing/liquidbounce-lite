//! Text as the game shows it.

use super::{ComponentContents, PlainTextContentsLiteralContents, RawObject, Style};

/// Text, with what a click on it does and the like.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub contents: Box<ComponentContents>,
    /// `None` if it is plain.
    pub style: Option<Box<Style>>,
    /// Come after the contents, with the style unless they have another one.
    pub siblings: Vec<Component>,
}

impl Component {
    /// Text without a style.
    pub fn text(text: impl Into<String>) -> Self {
        let text = PlainTextContentsLiteralContents { text: text.into() };
        Self {
            contents: Box::new(ComponentContents::LiteralContents(text)),
            style: None,
            siblings: Vec::new(),
        }
    }
}

/// What is put into the gaps of a translation.
#[derive(Debug, Clone, PartialEq)]
pub enum TranslationArgument {
    Component(Component),
    String(String),
    /// A number.
    Other(RawObject),
}
