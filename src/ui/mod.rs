//! Pumice's styled layer: the app's own look over `nsh/base`'s behavior.
//!
//! Features compose these components and the design tokens; the look,
//! states and motion of a control live here, once. See `DESIGN.md`.

pub mod button;
pub mod icon;
pub mod motion;
pub mod tabs;

pub use button::IconButton;
pub use icon::{Icon, IconName};
