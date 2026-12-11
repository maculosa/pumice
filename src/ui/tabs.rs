//! The terminal tabs: `nsh/base`'s tab (its role, its presses, the tab
//! list's arrow keys, Home and End, and automatic activation) in Pumice's
//! look: a background behind the selected tab, muted labels for the others,
//! and a close button on each.

use nsh_base::{tab, theme};
use nsh_core::prelude::*;

use super::{IconButton, IconName};

/// The tab's frame and states: a pill on the strip, the selected tab in the
/// terminal's own background, so the strip reads as above the page. The
/// look lives here once, not in a screen.
const FRAME: &str = "flex items-center gap-2 ps-2.5 pe-1 h-7 rounded-md hover:bg-accent selected:bg-background transition-colors duration-150 ease-out cursor-default";

/// One tab of the strip, titled `title` and selected when `selected` says
/// so. A press asks the app to select it; the close button asks it to close
/// the tab.
pub fn terminal_tab(
    title: Signal<String>,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
    on_close: impl Fn() + 'static,
) -> impl IntoElement {
    tab()
        .selected(selected)
        .app_class(FRAME)
        .on_press(move |_: &()| on_press())
        .child(
            text(move || title.get())
                .text_size(px(13.0))
                .max_w(px(180.0))
                .truncate()
                .text_color(move || {
                    if selected() {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
        .child(
            IconButton::new(IconName::Close, "Close tab")
                .size(px(20.0))
                .on_press(on_close),
        )
}
