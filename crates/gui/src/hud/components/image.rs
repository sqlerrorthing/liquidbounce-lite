use std::path::PathBuf;

use gpui::{
    ImageSource, ImgResourceLoader, InteractiveElement, IntoElement, ParentElement, Resource,
    Styled, div, img, px,
};

use crate::hud::{Component, HudContext, card, component};

/// A picture from a file.
#[component(at(CenterTranslated = 0, CenterTranslated = 0), many)]
pub struct Image {
    /// The path of a PNG, JPEG, WebP, GIF or SVG.
    pub file: String,
    #[config(range = 0.05..=10.0, step = 0.05, default = 1.0, suffix = "x")]
    pub scale: f32,
    #[config(range = 0..=100, default = 100, suffix = "%")]
    pub opacity: u32,
}

impl Component for Image {
    #[allow(clippy::cast_precision_loss)]
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let loaded = self.path().map(|path| {
            let resource = Resource::Path(path.as_path().into());
            cx.window.use_asset::<ImgResourceLoader>(&resource, cx.app)
        });
        let Some(Some(Ok(image))) = loaded else {
            // So that it can still be grabbed.
            let text = match loaded {
                Some(Some(Err(_))) => "Cannot be shown",
                Some(_) => "Loading",
                None => "No file",
            };
            return cx.is_editing.then(|| {
                card()
                    .size(px(96.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(cx.palette.muted)
                    .child(text)
                    .into_any_element()
            });
        };
        let size = image.size(0).map(|side| px(side.0 as f32 * self.scale));
        let image = img(ImageSource::Render(image))
            // Animated ones need it.
            .id("image")
            .size_full();
        let image = div()
            .w(size.width)
            .h(size.height)
            .opacity(self.opacity as f32 / 100.0)
            .child(image);
        Some(image.into_any_element())
    }
}

impl Image {
    /// `None` until one is chosen.
    fn path(&self) -> Option<PathBuf> {
        let path = self.file.trim().trim_matches('"');
        (!path.is_empty()).then(|| path.into())
    }
}
