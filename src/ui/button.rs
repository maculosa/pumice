//! The app's buttons: `nsh/base`'s button with Pumice's look.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::{Icon, IconName, motion};

/// An icon-only button: square, 28pt (a tab strip) or 32pt (a toolbar),
/// ghost, with a hover wash and a press settle. It keeps the behavior of
/// `nsh/base`'s button: presses, the disabled state, focus and its name for
/// screen readers.
pub struct IconButton {
    icon: IconName,
    label: SharedString,
    size: Points,
    on_press: Option<Box<dyn Fn()>>,
    tint: Option<super::icon::Tint>,
}

impl IconButton {
    /// A button showing `icon`, named `label` for screen readers.
    pub fn new(icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            icon,
            label: label.into(),
            size: px(28.0),
            on_press: None,
            tint: None,
        }
    }

    /// Its side in points: 28 (a tab strip), 32 (a toolbar).
    pub fn size(mut self, size: Points) -> Self {
        self.size = size;
        self
    }

    /// Tints the icon with a theme token.
    pub fn tint(mut self, token: super::icon::Tint) -> Self {
        self.tint = Some(token);
        self
    }

    /// What a press does.
    pub fn on_press(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_press = Some(Box::new(handler));
        self
    }
}

impl IntoElement for IconButton {
    fn into_element(self) -> AnyElement {
        let size = self.size;
        let label = self.label;
        let icon = self.icon;
        let tint = self.tint;
        let handler = self.on_press;
        let mut icon = Icon::new(icon);
        if let Some(tint) = tint {
            icon = icon.tint(tint);
        }
        let icon_element = icon.into_element();
        button()
            .accessibility_label(label)
            .flex()
            .items_center()
            .justify_center()
            .w(size)
            .h(size)
            .rounded(move || theme().radius)
            .cursor_pointer()
            .transition_colors()
            .duration(motion::INSTANT)
            .ease_out()
            .hover(|s| s.bg(move || theme().accent))
            .active(|s| s.bg(move || theme().accent).opacity(0.8))
            .on_press(move |_: &()| {
                if let Some(handler) = &handler {
                    handler();
                }
            })
            .child(icon_element)
            .into_element()
    }
}
