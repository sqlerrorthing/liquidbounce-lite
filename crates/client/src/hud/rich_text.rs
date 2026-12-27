use configuration::Color;

/// The colors of the game's formatting codes, `§0` to `§f`.
const COLORS: [u32; 16] = [
    0x00_00_00, 0x00_00_AA, 0x00_AA_00, 0x00_AA_AA, 0xAA_00_00, 0xAA_00_AA, 0xFF_AA_00, 0xAA_AA_AA,
    0x55_55_55, 0x55_55_FF, 0x55_FF_55, 0x55_FF_FF, 0xFF_55_55, 0xFF_55_FF, 0xFF_FF_55, 0xFF_FF_FF,
];

/// Text in one style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Span {
    pub text: String,
    /// `None` for that of the text around it.
    pub color: Option<Color>,
    pub bold: bool,
    pub underlined: bool,
    pub strikethrough: bool,
}

/// A line of text the way the game has it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RichText(pub Vec<Span>);

impl RichText {
    /// Adds a text in a style. Servers also write formatting codes into the text; they
    /// change the style from there on.
    pub fn push(&mut self, span: Span) {
        let Span { text, .. } = &span;
        let plain = Span {
            text: String::new(),
            ..span.clone()
        };
        let mut current = plain.clone();
        let mut letters = text.chars();
        while let Some(letter) = letters.next() {
            if letter != '§' {
                current.text.push(letter);
                continue;
            }
            let Some(code) = letters.next() else {
                break;
            };
            let code = code.to_ascii_lowercase();
            let mut next = Span {
                text: String::new(),
                ..current.clone()
            };
            match code {
                '0'..='9' | 'a'..='f' => {
                    let color = code.to_digit(16).map(|digit| COLORS[digit as usize]);
                    next = Span {
                        color: color.map(color_of),
                        ..Span::default()
                    };
                }
                'l' => next.bold = true,
                'n' => next.underlined = true,
                'm' => next.strikethrough = true,
                'r' => next = plain.clone(),
                _ => {}
            }
            self.add(std::mem::replace(&mut current, next));
        }
        self.add(current);
    }

    fn add(&mut self, span: Span) {
        if !span.text.is_empty() {
            self.0.push(span);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// From the game's `0xRRGGBB`.
pub(super) fn color_of(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::rgb(r, g, b)
}

impl From<&str> for RichText {
    fn from(text: &str) -> Self {
        let mut rich = Self::default();
        rich.push(Span {
            text: text.to_owned(),
            ..Span::default()
        });
        rich
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_codes_become_styles() {
        let text = RichText::from("a§cb§lc§rd§");
        let red = Some(color_of(0xFF_55_55));
        let styles: Vec<_> = text
            .0
            .iter()
            .map(|span| (span.text.as_str(), span.color, span.bold))
            .collect();
        assert_eq!(
            styles,
            [
                ("a", None, false),
                ("b", red, false),
                ("c", red, true),
                ("d", None, false)
            ]
        );
    }
}
