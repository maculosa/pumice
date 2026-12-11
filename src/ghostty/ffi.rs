//! Minimal hand-written bindings to `libghostty-vt`, the Ghostty terminal
//! core (<ghostty/vt.h>, version 1.1.0).
//!
//! Only what the emulator adapter reads is bound. Constants mirror the C
//! enums of the same name; keep them in step with `vendor/ghostty-vt`'s
//! headers when the pinned version changes.

#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::{c_int, c_void};

pub type GhosttyResult = c_int;
pub const GHOSTTY_SUCCESS: GhosttyResult = 0;
pub const GHOSTTY_OUT_OF_SPACE: GhosttyResult = -3;

/// `GHOSTTY_ENUM_TYPED` is a plain C `int`.
pub type GhosttyEnum = c_int;

pub type GhosttyTerminal = *mut c_void;
pub type GhosttyCell = u64;

// ---- ghostty/vt/point.h ----

pub const GHOSTTY_POINT_TAG_SCREEN: GhosttyEnum = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyPointCoordinate {
    pub x: u16,
    pub y: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyPointValue {
    pub coordinate: GhosttyPointCoordinate,
    pub _padding: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyPoint {
    pub tag: GhosttyEnum,
    pub value: GhosttyPointValue,
}

// ---- ghostty/vt/grid_ref.h ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GhosttyGridRef {
    pub node: *mut c_void,
    pub x: u16,
    pub y: u16,
}

// ---- ghostty/vt/color.h, style.h ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GhosttyColorRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

pub const GHOSTTY_STYLE_COLOR_NONE: u8 = 0;
pub const GHOSTTY_STYLE_COLOR_PALETTE: u8 = 1;
pub const GHOSTTY_STYLE_COLOR_RGB: u8 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyStyleColorValue {
    pub palette: u8,
    pub rgb: GhosttyColorRgb,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyStyleColor {
    pub tag: u8,
    pub value: GhosttyStyleColorValue,
}

pub const GHOSTTY_STYLE_FLAG_BOLD: u16 = 1 << 0;
pub const GHOSTTY_STYLE_FLAG_ITALIC: u16 = 1 << 1;
pub const GHOSTTY_STYLE_FLAG_FAINT: u16 = 1 << 2;
pub const GHOSTTY_STYLE_FLAG_INVERSE: u16 = 1 << 4;
pub const GHOSTTY_STYLE_FLAG_INVISIBLE: u16 = 1 << 5;
pub const GHOSTTY_STYLE_FLAG_STRIKETHROUGH: u16 = 1 << 6;
pub const GHOSTTY_STYLE_UNDERLINE_MASK: u16 = 0x7 << 8;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GhosttyStyle {
    pub fg_color: GhosttyStyleColor,
    pub bg_color: GhosttyStyleColor,
    pub underline_color: GhosttyStyleColor,
    pub flags: u16,
    pub reserved: u16,
}

impl Default for GhosttyStyleColor {
    fn default() -> Self {
        Self {
            tag: GHOSTTY_STYLE_COLOR_NONE,
            value: GhosttyStyleColorValue { palette: 0 },
        }
    }
}

impl GhosttyStyle {
    pub fn underline(&self) -> bool {
        self.flags & GHOSTTY_STYLE_UNDERLINE_MASK != 0
    }
}

// ---- ghostty/vt/screen.h ----

pub const GHOSTTY_CELL_DATA_CODEPOINT: GhosttyEnum = 1;
pub const GHOSTTY_CELL_DATA_CONTENT_TAG: GhosttyEnum = 2;
pub const GHOSTTY_CELL_DATA_WIDE: GhosttyEnum = 3;
pub const GHOSTTY_CELL_DATA_COLOR_PALETTE: GhosttyEnum = 10;
pub const GHOSTTY_CELL_DATA_COLOR_RGB: GhosttyEnum = 11;

pub const GHOSTTY_CELL_CONTENT_CODEPOINT: GhosttyEnum = 0;
pub const GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE: GhosttyEnum = 2;
pub const GHOSTTY_CELL_CONTENT_BG_COLOR_RGB: GhosttyEnum = 3;

pub const GHOSTTY_CELL_WIDE_SPACER_TAIL: GhosttyEnum = 2;

// ---- ghostty/vt/terminal.h ----

pub const GHOSTTY_TERMINAL_DATA_ROWS: GhosttyEnum = 2;
pub const GHOSTTY_TERMINAL_DATA_CURSOR_X: GhosttyEnum = 3;
pub const GHOSTTY_TERMINAL_DATA_CURSOR_Y: GhosttyEnum = 4;
pub const GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE: GhosttyEnum = 7;
pub const GHOSTTY_TERMINAL_DATA_TITLE: GhosttyEnum = 12;
pub const GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS: GhosttyEnum = 15;
pub const GHOSTTY_TERMINAL_DATA_MODE: GhosttyEnum = 37;

pub const GHOSTTY_TERMINAL_OPT_USERDATA: GhosttyEnum = 1;
pub const GHOSTTY_TERMINAL_OPT_WRITE_PTY: GhosttyEnum = 2;
pub const GHOSTTY_TERMINAL_OPT_BELL: GhosttyEnum = 3;
pub const GHOSTTY_TERMINAL_OPT_TITLE_CHANGED: GhosttyEnum = 6;
pub const GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES: GhosttyEnum = 29;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GhosttyString {
    pub ptr: *const u8,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GhosttyTerminalModeConfig {
    pub mode: u16,
    pub value: bool,
}

pub type GhosttyTerminalBellFn =
    extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void);
pub type GhosttyTerminalTitleChangedFn =
    extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void);
pub type GhosttyTerminalWritePtyFn = extern "C" fn(
    terminal: GhosttyTerminal,
    userdata: *mut c_void,
    data: *const u8,
    len: usize,
);

// ---- ghostty/vt/modes.h ----

pub const fn ghostty_mode_new(value: u16, ansi: bool) -> u16 {
    (value & 0x7FFF) | ((ansi as u16) << 15)
}

pub const GHOSTTY_MODE_CURSOR_KEYS: u16 = ghostty_mode_new(1, false);
pub const GHOSTTY_MODE_BRACKETED_PASTE: u16 = ghostty_mode_new(2004, false);

unsafe extern "C" {
    pub fn ghostty_terminal_new(
        allocator: *const c_void,
        terminal: *mut GhosttyTerminal,
        cols: u16,
        rows: u16,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_free(terminal: GhosttyTerminal);
    pub fn ghostty_terminal_reset(terminal: GhosttyTerminal);
    pub fn ghostty_terminal_resize(
        terminal: GhosttyTerminal,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_set(
        terminal: GhosttyTerminal,
        option: GhosttyEnum,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_vt_write(terminal: GhosttyTerminal, data: *const u8, len: usize);
    pub fn ghostty_terminal_get(
        terminal: GhosttyTerminal,
        data: GhosttyEnum,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_grid_ref(
        terminal: GhosttyTerminal,
        point: GhosttyPoint,
        out_ref: *mut GhosttyGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_cell(
        reference: *const GhosttyGridRef,
        out_cell: *mut GhosttyCell,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_style(
        reference: *const GhosttyGridRef,
        out_style: *mut GhosttyStyle,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_graphemes(
        reference: *const GhosttyGridRef,
        buf: *mut u32,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_cell_get(
        cell: GhosttyCell,
        data: GhosttyEnum,
        out: *mut c_void,
    ) -> GhosttyResult;
}
