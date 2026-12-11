//! The Ghostty-core emulator, driven through NSH's `TerminalEmulator` trait:
//! the behaviour every shell and full-screen program relies on.

use nsh_app_pumice::ghostty::GhosttyEmulator;
use nsh_base::{
    TerminalColor, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent, TerminalSize,
    TerminalStyle,
};

fn term(cols: u16, rows: u16) -> GhosttyEmulator {
    GhosttyEmulator::new(TerminalSize::new(cols, rows), 100)
}

fn screen(t: &GhosttyEmulator) -> Vec<String> {
    let first = t.line_count() - t.size().rows as usize;
    (first..t.line_count()).map(|i| t.line(i).text()).collect()
}

#[test]
fn prints_wraps_and_scrolls_into_scrollback() {
    let mut t = term(4, 2);
    t.feed(b"abcdef\r\nxy");
    assert_eq!(screen(&t), ["ef", "xy"]);
    assert_eq!(t.line(0).text(), "abcd");
    assert_eq!(t.line(1).text(), "ef");
    assert_eq!(t.cursor(), Some(cursor(2, 1)));
}

#[test]
fn colors_and_styles() {
    let mut t = term(10, 1);
    t.feed(b"\x1b[1;31mA\x1b[38;5;200mB\x1b[38;2;1;2;3mC\x1b[0mD");
    let runs = t.line(0).runs;
    assert_eq!(runs[0].style.fg, Some(TerminalColor::Indexed(1)));
    assert!(runs[0].style.bold);
    assert_eq!(runs[1].style.fg, Some(TerminalColor::Indexed(200)));
    assert_eq!(runs[2].style.fg, Some(TerminalColor::Rgb(1, 2, 3)));
    assert_eq!(runs[3].style, TerminalStyle::default());
}

#[test]
fn cursor_moves_and_erases() {
    let mut t = term(5, 2);
    t.feed(b"hello\r\nworld\x1b[1;3H\x1b[K\x1b[2;2H\x1b[1P");
    assert_eq!(screen(&t), ["he", "wrld"]);
}

#[test]
fn alternate_screen_restores_the_primary() {
    let mut t = term(5, 2);
    t.feed(b"shell\x1b[?1049h\x1b[2Jvim\x1b[?1049l");
    assert_eq!(screen(&t)[0], "shell");
}

#[test]
fn wide_characters_take_two_cells() {
    let mut t = term(4, 1);
    t.feed("中文".as_bytes());
    assert_eq!(t.line(0).text(), "中文");
    assert_eq!(t.cursor(), Some(cursor(3, 0)));
}

#[test]
fn answers_cursor_queries_and_reports_titles() {
    let mut t = term(5, 2);
    t.feed(b"\x1b]0;hi\x07ab\x1b[6n\x07");
    assert_eq!(
        t.take_events(),
        [
            TerminalEmulatorEvent::Title("hi".into()),
            TerminalEmulatorEvent::Reply(b"\x1b[1;3R".to_vec()),
            TerminalEmulatorEvent::Bell,
        ]
    );
}

#[test]
fn modes() {
    let mut t = term(5, 2);
    t.feed(b"\x1b[?1h\x1b[?2004h\x1b[?25l");
    assert!(t.modes().application_cursor && t.modes().bracketed_paste);
    assert_eq!(t.cursor(), None);
}

#[test]
fn resize_reflows_and_keeps_the_cursor() {
    let mut t = term(10, 3);
    t.feed(b"hello\r\nworld");
    t.resize(TerminalSize::new(6, 4));
    let first = t.line_count() - t.size().rows as usize;
    assert_eq!(t.line(first).text().trim_end(), "hello");
    assert_eq!(t.line(first + 1).text().trim_end(), "world");
}

#[test]
fn background_colors_cover_cells_without_text() {
    let mut t = term(4, 1);
    t.feed(b"-\x1b[41m  \x1b[0m-");
    let runs = t.line(0).runs;
    let bg = TerminalColor::Indexed(1);
    let styled: String = runs
        .iter()
        .filter(|r| r.style.bg == Some(bg))
        .map(|r| r.text.as_str())
        .collect();
    assert_eq!(styled, "  ");
}

fn cursor(col: u16, row: u16) -> TerminalCursor {
    let mut c = TerminalCursor::default();
    c.col = col;
    c.row = row;
    c
}
