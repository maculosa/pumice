//! The app's motion tokens (`DESIGN.md`, "Motion tokens").
//!
//! Durations and easings come from here, never from a number in a feature:
//! a hover wash is [`INSTANT`], a control's state change [`FAST`]. The tab
//! selection's travel is NSH's own spring (the `Tabs` indicator); with
//! reduced motion it happens at once.

/// A hover wash or a color change: 150ms, ease-out.
pub const INSTANT: f32 = 150.0;
/// A control's state: pressed, selected, disabled: 200ms, ease-out.
pub const FAST: f32 = 200.0;
