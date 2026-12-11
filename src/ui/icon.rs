//! The app's icons: one family (Lucide's geometry), one stroke weight, drawn
//! as SVG and tinted with a theme token, never a text character or emoji.

use nsh_core::element::{AdaptiveColor, ImageSrc};
use nsh_core::prelude::*;

use nsh_base::theme;

/// An icon of the app's set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    /// A new tab.
    Plus,
    /// Close a tab.
    Close,
}

impl IconName {
    fn markup(self) -> &'static str {
        match self {
            Self::Plus => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000000" stroke-width="2" stroke-linecap="round"><path d="M12 5v14"/><path d="M5 12h14"/></svg>"##
            }
            Self::Close => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000000" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##
            }
        }
    }
}

/// The token an icon is tinted with.
pub type Tint = fn() -> AdaptiveColor;

/// One icon, `size` points square, in the given theme token (the muted
/// foreground by default).
pub struct Icon {
    name: IconName,
    size: Points,
    tint: Option<Tint>,
}

impl Icon {
    /// The icon `name` in the muted foreground.
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: px(14.0),
            tint: None,
        }
    }

    /// A size from the scale: 12 (inline), 14 (a tab), 16 (a toolbar).
    pub fn size(mut self, size: Points) -> Self {
        self.size = size;
        self
    }

    /// Tints the icon with a theme token, for an icon that is not muted.
    pub fn tint(mut self, token: Tint) -> Self {
        self.tint = Some(token);
        self
    }
}

impl IntoElement for Icon {
    fn into_element(self) -> AnyElement {
        let size = self.size;
        let tint = self.tint;
        image(ImageSrc::svg_markup(self.name.markup()))
            .size(size)
            .flex_shrink_0()
            .tint_color(move || match tint {
                Some(token) => token(),
                None => theme().muted_foreground,
            })
            .into_element()
    }
}
