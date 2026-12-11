//! The Ghostty terminal core as NSH's terminals' emulator.
//!
//! `libghostty-vt` parses the VT stream and keeps the terminal state: the
//! screen and scrollback grids, styles, the cursor, modes, titles and the
//! answers a program waits for. NSH's [`Terminal`](nsh_base::Terminal)
//! element owns the view (text layout, fonts, keyboard, IME), so this module
//! is the whole integration: a [`TerminalEmulator`] over the C API, handed to
//! every terminal with [`factory()`] through NSH's context.

mod ffi;

use std::{
    cell::RefCell,
    ffi::c_void,
    fmt, mem,
    ptr::{self, NonNull},
    rc::Rc,
};

use nsh_base::{
    TerminalColor, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent, TerminalEmulatorFactory,
    TerminalLine, TerminalModes, TerminalRun, TerminalSize, TerminalStyle,
};

/// The emulator NSH's terminals use: Ghostty's core, and nothing else.
///
/// Cheap to clone: clones are views of one terminal state. A tab keeps one
/// handle, so its screen and scrollback survive the tab being hidden, and
/// hands the terminal element a view through [`factory`](Self::factory).
#[derive(Clone)]
pub struct GhosttyEmulator {
    state: Rc<RefCell<State>>,
}

/// The terminal state a [`GhosttyEmulator`] wraps.
struct State {
    terminal: NonNull<c_void>,
    cols: u16,
    rows: u16,
    /// Lives as long as the terminal does: the C API keeps this address as
    /// its userdata, so it must not move out of its box.
    callbacks: Box<Callbacks>,
}

/// What libghostty's callbacks report while output is parsed, drained by
/// [`TerminalEmulator::take_events`].
struct Callbacks {
    events: RefCell<Vec<TerminalEmulatorEvent>>,
}

impl fmt::Debug for GhosttyEmulator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.borrow();
        f.debug_struct("GhosttyEmulator")
            .field("cols", &state.cols)
            .field("rows", &state.rows)
            .finish_non_exhaustive()
    }
}

impl GhosttyEmulator {
    /// A terminal of `size` keeping `scrollback` lines of history.
    pub fn new(size: TerminalSize, scrollback: usize) -> Self {
        let cols = size.cols.max(1);
        let rows = size.rows.max(1);
        let mut terminal: ffi::GhosttyTerminal = ptr::null_mut();
        let result = unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut terminal, cols, rows) };
        assert_eq!(
            result,
            ffi::GHOSTTY_SUCCESS,
            "ghostty_terminal_new({cols}, {rows}) failed: {result}"
        );
        let terminal = NonNull::new(terminal).expect("libghostty returned a null terminal");

        let callbacks = Box::new(Callbacks {
            events: RefCell::new(Vec::new()),
        });
        let userdata = (&*callbacks) as *const Callbacks as *mut c_void;
        let limit = scrollback;
        unsafe {
            set(terminal.as_ptr(), ffi::GHOSTTY_TERMINAL_OPT_USERDATA, userdata);
            set(
                terminal.as_ptr(),
                ffi::GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                on_write_pty as *const c_void,
            );
            set(
                terminal.as_ptr(),
                ffi::GHOSTTY_TERMINAL_OPT_BELL,
                on_bell as *const c_void,
            );
            set(
                terminal.as_ptr(),
                ffi::GHOSTTY_TERMINAL_OPT_TITLE_CHANGED,
                on_title_changed as *const c_void,
            );
            set(
                terminal.as_ptr(),
                ffi::GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                &limit as *const usize as *const c_void,
            );
        }

        Self {
            state: Rc::new(RefCell::new(State {
                terminal,
                cols,
                rows,
                callbacks,
            })),
        }
    }

    /// A factory handing NSH's terminals a view of this state: give the
    /// terminal element it with `provide_context` in the tab's own scope.
    pub fn factory(&self) -> TerminalEmulatorFactory {
        let state = self.state.clone();
        TerminalEmulatorFactory::new(move |_size, _scrollback| {
            Box::new(GhosttyEmulator {
                state: state.clone(),
            })
        })
    }

    /// The handle this emulator wraps, for tests and diagnostics.
    pub fn raw(&self) -> ffi::GhosttyTerminal {
        self.state.borrow().terminal.as_ptr()
    }

    /// The screen's size in cells.
    pub fn size(&self) -> TerminalSize {
        let state = self.state.borrow();
        TerminalSize::new(state.cols, state.rows)
    }

    /// Feeds the program's output without a terminal element showing it:
    /// what an inactive tab's session does, so its screen is current when
    /// the tab is shown again. The events go to [`take_events`].
    pub fn feed_output(&self, bytes: &[u8]) {
        let state = self.state.borrow_mut();
        unsafe {
            ffi::ghostty_terminal_vt_write(state.terminal.as_ptr(), bytes.as_ptr(), bytes.len())
        };
    }
}

impl State {
    fn scrollback_rows(&self) -> usize {
        let mut rows: usize = 0;
        self.get(ffi::GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS, &mut rows);
        rows
    }

    fn get<T>(&self, data: ffi::GhosttyEnum, out: &mut T) {
        let result = unsafe {
            ffi::ghostty_terminal_get(self.terminal.as_ptr(), data, out as *mut T as *mut c_void)
        };
        debug_assert_eq!(
            result,
            ffi::GHOSTTY_SUCCESS,
            "ghostty_terminal_get({data}) failed: {result}"
        );
    }

    fn mode(&self, mode: u16) -> bool {
        let mut config = ffi::GhosttyTerminalModeConfig { mode, value: false };
        let result = unsafe {
            ffi::ghostty_terminal_get(
                self.terminal.as_ptr(),
                ffi::GHOSTTY_TERMINAL_DATA_MODE,
                &mut config as *mut _ as *mut c_void,
            )
        };
        result == ffi::GHOSTTY_SUCCESS && config.value
    }

    /// Row `index` of the whole scrollable grid (history first), as runs.
    fn row(&self, index: usize) -> Vec<(String, TerminalStyle)> {
        let mut cells = Vec::with_capacity(self.cols as usize);
        let mut reference = ffi::GhosttyGridRef::default();
        for x in 0..self.cols {
            let point = ffi::GhosttyPoint {
                tag: ffi::GHOSTTY_POINT_TAG_SCREEN,
                value: ffi::GhosttyPointValue {
                    coordinate: ffi::GhosttyPointCoordinate { x, y: index as u32 },
                },
            };
            let result =
                unsafe { ffi::ghostty_terminal_grid_ref(self.terminal.as_ptr(), point, &mut reference) };
            if result != ffi::GHOSTTY_SUCCESS {
                break; // past the last row: leave the rest blank
            }
            if let Some(cell) = self.cell(&reference) {
                cells.push(cell);
            }
        }
        cells
    }

    /// One cell as its text (a space when it has none) and its style.
    fn cell(&self, reference: &ffi::GhosttyGridRef) -> Option<(String, TerminalStyle)> {
        let mut cell: ffi::GhosttyCell = 0;
        if unsafe { ffi::ghostty_grid_ref_cell(reference, &mut cell) } != ffi::GHOSTTY_SUCCESS {
            return None;
        }

        let mut wide: ffi::GhosttyEnum = 0;
        get_cell(cell, ffi::GHOSTTY_CELL_DATA_WIDE, &mut wide);
        if wide == ffi::GHOSTTY_CELL_WIDE_SPACER_TAIL {
            // The right half of a wide character: the run before it covers it.
            return None;
        }

        let mut content: ffi::GhosttyEnum = ffi::GHOSTTY_CELL_CONTENT_CODEPOINT;
        get_cell(cell, ffi::GHOSTTY_CELL_DATA_CONTENT_TAG, &mut content);

        let mut style = ffi::GhosttyStyle::default();
        if unsafe { ffi::ghostty_grid_ref_style(reference, &mut style) } != ffi::GHOSTTY_SUCCESS {
            style = ffi::GhosttyStyle::default();
        }
        let mut style = to_style(&style);
        match content {
            ffi::GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE => {
                let mut palette: u8 = 0;
                get_cell(cell, ffi::GHOSTTY_CELL_DATA_COLOR_PALETTE, &mut palette);
                style.bg = Some(TerminalColor::Indexed(palette));
            }
            ffi::GHOSTTY_CELL_CONTENT_BG_COLOR_RGB => {
                let mut rgb = ffi::GhosttyColorRgb::default();
                get_cell(cell, ffi::GHOSTTY_CELL_DATA_COLOR_RGB, &mut rgb);
                style.bg = Some(TerminalColor::Rgb(rgb.r, rgb.g, rgb.b));
            }
            _ => {}
        }

        let text = self.grapheme(reference);
        Some((text, style))
    }

    /// The cell's grapheme cluster (its codepoints), a space when it has none.
    fn grapheme(&self, reference: &ffi::GhosttyGridRef) -> String {
        let mut stack = [0_u32; 8];
        let mut written = 0_usize;
        let mut result = unsafe {
            ffi::ghostty_grid_ref_graphemes(reference, stack.as_mut_ptr(), stack.len(), &mut written)
        };
        if result == ffi::GHOSTTY_OUT_OF_SPACE {
            // A long cluster: ask for the size, then read it into a heap buffer.
            let mut buf = vec![0_u32; written];
            result = unsafe {
                ffi::ghostty_grid_ref_graphemes(reference, buf.as_mut_ptr(), buf.len(), &mut written)
            };
            return chars(&buf[..written.min(buf.len())], result);
        }
        chars(&stack[..written.min(stack.len())], result)
    }
}

impl TerminalEmulator for GhosttyEmulator {
    fn feed(&mut self, bytes: &[u8]) {
        self.feed_output(bytes);
    }

    fn resize(&mut self, size: TerminalSize) {
        let cols = size.cols.max(1);
        let rows = size.rows.max(1);
        let mut state = self.state.borrow_mut();
        // The cell size in pixels only feeds image protocols and size
        // reports; NSH lays text out itself, so it is left unknown.
        let result = unsafe {
            ffi::ghostty_terminal_resize(state.terminal.as_ptr(), cols, rows, 0, 0)
        };
        debug_assert_eq!(result, ffi::GHOSTTY_SUCCESS);
        state.cols = cols;
        state.rows = rows;
    }

    fn line_count(&self) -> usize {
        let state = self.state.borrow();
        state.scrollback_rows() + state.rows as usize
    }

    fn line(&self, index: usize) -> TerminalLine {
        let state = self.state.borrow();
        if index >= state.scrollback_rows() + state.rows as usize {
            return TerminalLine::default();
        }
        let mut cells = state.row(index);
        // Trailing default blanks are left out, as NSH's own emulator does.
        let end = cells
            .iter()
            .rposition(|(text, style)| !(text == " " && *style == TerminalStyle::default()))
            .map_or(0, |i| i + 1);
        cells.truncate(end);

        let mut runs: Vec<TerminalRun> = Vec::new();
        for (text, style) in cells {
            match runs.last_mut() {
                Some(run) if run.style == style => run.text.push_str(&text),
                _ => runs.push(TerminalRun::new(text, style)),
            }
        }
        TerminalLine::new(runs)
    }

    fn cursor(&self) -> Option<TerminalCursor> {
        let state = self.state.borrow();
        let mut visible = false;
        state.get(ffi::GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE, &mut visible);
        if !visible {
            return None;
        }
        let (mut col, mut row): (u16, u16) = (0, 0);
        state.get(ffi::GHOSTTY_TERMINAL_DATA_CURSOR_X, &mut col);
        state.get(ffi::GHOSTTY_TERMINAL_DATA_CURSOR_Y, &mut row);
        let mut cursor = TerminalCursor::default();
        cursor.col = col.min(state.cols.saturating_sub(1));
        cursor.row = row.min(state.rows.saturating_sub(1));
        Some(cursor)
    }

    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent> {
        let state = self.state.borrow();
        mem::take(&mut *state.callbacks.events.borrow_mut())
    }

    fn modes(&self) -> TerminalModes {
        let state = self.state.borrow();
        let mut modes = TerminalModes::default();
        modes.application_cursor = state.mode(ffi::GHOSTTY_MODE_CURSOR_KEYS);
        modes.bracketed_paste = state.mode(ffi::GHOSTTY_MODE_BRACKETED_PASTE);
        modes
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe { ffi::ghostty_terminal_free(self.terminal.as_ptr()) }
    }
}

/// A factory for a fresh terminal per NSH terminal element. Tabs use
/// [`GhosttyEmulator::factory`] instead, so hiding a tab keeps its state.
pub fn factory() -> TerminalEmulatorFactory {
    TerminalEmulatorFactory::new(|size, scrollback| {
        Box::new(GhosttyEmulator::new(size, scrollback))
    })
}

/// Calls `ghostty_terminal_set`, panicking on failure: every option set here
/// is one this module relies on.
unsafe fn set(terminal: ffi::GhosttyTerminal, option: ffi::GhosttyEnum, value: *const c_void) {
    let result = unsafe { ffi::ghostty_terminal_set(terminal, option, value) };
    assert_eq!(result, ffi::GHOSTTY_SUCCESS, "ghostty_terminal_set({option}) failed: {result}");
}

fn get_cell<T>(cell: ffi::GhosttyCell, data: ffi::GhosttyEnum, out: &mut T) {
    let result = unsafe { ffi::ghostty_cell_get(cell, data, out as *mut T as *mut c_void) };
    debug_assert_eq!(result, ffi::GHOSTTY_SUCCESS, "ghostty_cell_get({data}) failed: {result}");
}

fn chars(codepoints: &[u32], result: ffi::GhosttyResult) -> String {
    if result != ffi::GHOSTTY_SUCCESS || codepoints.is_empty() {
        return " ".into();
    }
    codepoints
        .iter()
        .filter_map(|&c| char::from_u32(c))
        .collect()
}

fn to_style(style: &ffi::GhosttyStyle) -> TerminalStyle {
    let mut out = TerminalStyle::default();
    out.fg = to_color(style.fg_color);
    out.bg = to_color(style.bg_color);
    let flags = style.flags;
    out.bold = flags & ffi::GHOSTTY_STYLE_FLAG_BOLD != 0;
    out.dim = flags & ffi::GHOSTTY_STYLE_FLAG_FAINT != 0;
    out.italic = flags & ffi::GHOSTTY_STYLE_FLAG_ITALIC != 0;
    out.underline = style.underline();
    out.strikethrough = flags & ffi::GHOSTTY_STYLE_FLAG_STRIKETHROUGH != 0;
    out.inverse = flags & ffi::GHOSTTY_STYLE_FLAG_INVERSE != 0;
    out.hidden = flags & ffi::GHOSTTY_STYLE_FLAG_INVISIBLE != 0;
    out
}

fn to_color(color: ffi::GhosttyStyleColor) -> Option<TerminalColor> {
    match color.tag {
        ffi::GHOSTTY_STYLE_COLOR_PALETTE => {
            Some(TerminalColor::Indexed(unsafe { color.value.palette }))
        }
        ffi::GHOSTTY_STYLE_COLOR_RGB => {
            let rgb = unsafe { color.value.rgb };
            Some(TerminalColor::Rgb(rgb.r, rgb.g, rgb.b))
        }
        _ => None,
    }
}

// ---- libghostty callbacks ----
//
// They run inside `ghostty_terminal_vt_write`, on the UI thread, with the
// emulator's boxed `Callbacks` as userdata.

unsafe fn callbacks<'a>(userdata: *mut c_void) -> Option<&'a Callbacks> {
    if userdata.is_null() {
        return None;
    }
    Some(unsafe { &*(userdata as *const Callbacks) })
}

extern "C" fn on_bell(_terminal: ffi::GhosttyTerminal, userdata: *mut c_void) {
    if let Some(callbacks) = unsafe { callbacks(userdata) } {
        callbacks
            .events
            .borrow_mut()
            .push(TerminalEmulatorEvent::Bell);
    }
}

extern "C" fn on_title_changed(terminal: ffi::GhosttyTerminal, userdata: *mut c_void) {
    let Some(callbacks) = (unsafe { callbacks(userdata) }) else {
        return;
    };
    let mut title = ffi::GhosttyString::default();
    let result = unsafe {
        ffi::ghostty_terminal_get(
            terminal,
            ffi::GHOSTTY_TERMINAL_DATA_TITLE,
            &mut title as *mut _ as *mut c_void,
        )
    };
    if result != ffi::GHOSTTY_SUCCESS || title.ptr.is_null() {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(title.ptr, title.len) };
    callbacks
        .events
        .borrow_mut()
        .push(TerminalEmulatorEvent::Title(
            String::from_utf8_lossy(bytes).into_owned(),
        ));
}

extern "C" fn on_write_pty(
    _terminal: ffi::GhosttyTerminal,
    userdata: *mut c_void,
    data: *const u8,
    len: usize,
) {
    let Some(callbacks) = (unsafe { callbacks(userdata) }) else {
        return;
    };
    if data.is_null() || len == 0 {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    callbacks
        .events
        .borrow_mut()
        .push(TerminalEmulatorEvent::Reply(bytes.to_vec()));
}

