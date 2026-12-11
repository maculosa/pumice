//! Pumice's one window: a strip of terminal tabs over the terminal itself.
//!
//! Each tab owns a pseudo-terminal (its shell), a Ghostty terminal state and
//! the terminal element's ref. Only the active tab's element is mounted: a
//! hidden tab's output still goes into its own terminal state, so switching
//! back finds its screen and scrollback as they were.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::Path,
    rc::Rc,
};

use nsh_base::{
    Terminal, TerminalApi, TerminalEmulator, TerminalEmulatorEvent, TerminalEvent, TerminalSize,
    tabs, terminal, theme,
};
use nsh_core::prelude::*;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
    config::Config,
    ghostty::GhosttyEmulator,
    pty::{Message, PtySession},
    ui::{IconButton, IconName, tabs::terminal_tab},
    utf8::Utf8Decoder,
};

/// One tab of the window: its id and the title the program set.
#[derive(Clone, PartialEq, Debug)]
pub struct TabInfo {
    /// Names the tab and its row.
    pub id: u64,
    /// The program's title (its shell's name before one is set).
    pub title: Signal<String>,
}

/// What a tab runs: its shell, its terminal state, and the ref of the
/// element that shows it.
struct TabRuntime {
    emulator: GhosttyEmulator,
    pty: Option<PtySession>,
    term_ref: ComponentRef<Terminal>,
}

/// The window's tabs and which one shows.
#[derive(Clone)]
pub struct TabsState {
    tabs: Signal<Vec<TabInfo>>,
    active: Signal<u64>,
    next_id: Rc<Cell<u64>>,
    runtimes: Rc<RefCell<HashMap<u64, Rc<TabRuntime>>>>,
    config: Rc<Config>,
}

impl TabsState {
    fn new(config: Config) -> Rc<Self> {
        let state = Rc::new(Self {
            tabs: signal(Vec::new()),
            active: signal(0),
            next_id: Rc::new(Cell::new(1)),
            runtimes: Rc::new(RefCell::new(HashMap::new())),
            config: Rc::new(config),
        });
        state.open();
        state
    }

    /// Opens a tab (a new shell) and selects it.
    fn open(self: &Rc<Self>) {
        let id = self.next_id.get();
        self.next_id.set(id + 1);

        let size = TerminalSize::default();
        let emulator = GhosttyEmulator::new(size, self.config.scrollback as usize);
        let term_ref = component_ref::<Terminal>();

        let (pty, rx) = match PtySession::spawn(&self.config, size) {
            Ok((session, rx)) => (Some(session), Some(rx)),
            Err(error) => {
                log::error!("pumice: {error}");
                emulator.feed_output(format!("pumice: {error}\r\n\r\n").as_bytes());
                (None, None)
            }
        };

        let shell = self.config.command().0;
        let name = Path::new(&shell)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or(shell);

        self.runtimes.borrow_mut().insert(
            id,
            Rc::new(TabRuntime {
                emulator: emulator.clone(),
                pty: pty.clone(),
                term_ref,
            }),
        );
        self.tabs.update(|tabs| {
            tabs.push(TabInfo {
                id,
                title: signal(name),
            })
        });
        self.active.set(id);

        if let (Some(pty), Some(rx)) = (pty, rx) {
            spawn_pump(Rc::clone(self), id, emulator, pty, rx);
        }
    }

    /// Makes `id` the tab that shows.
    fn select(&self, id: u64) {
        if self.tabs.get_untracked().iter().any(|tab| tab.id == id) {
            self.active.set(id);
        }
    }

    /// Selects the tab at `index` (0 the first), as `Cmd+1` … `Cmd+9` do.
    fn select_index(&self, index: usize) {
        if let Some(id) = self.tabs.get_untracked().get(index).map(|tab| tab.id) {
            self.active.set(id);
        }
    }

    /// Selects the tab `delta` places after the current one, around the
    /// ends.
    fn cycle(&self, delta: isize) {
        let tabs = self.tabs.get_untracked();
        if tabs.is_empty() {
            return;
        }
        let current = tabs
            .iter()
            .position(|tab| tab.id == self.active.get_untracked())
            .unwrap_or(0);
        let next = (current as isize + delta).rem_euclid(tabs.len() as isize) as usize;
        self.active.set(tabs[next].id);
    }

    /// Closes a tab, hanging its shell up. Closing the last one opens a new
    /// tab, so the window never sits empty.
    fn close(self: &Rc<Self>, id: u64) {
        if let Some(runtime) = self.runtimes.borrow_mut().remove(&id)
            && let Some(pty) = &runtime.pty
        {
            pty.kill();
        }
        let was_active = self.active.get_untracked() == id;
        self.tabs.update(|tabs| {
            if let Some(index) = tabs.iter().position(|tab| tab.id == id) {
                tabs.remove(index);
            }
        });
        if was_active {
            let next = self
                .tabs
                .get_untracked()
                .last()
                .map(|tab| tab.id)
                .unwrap_or(0);
            self.active.set(next);
        }
        if self.tabs.get_untracked().is_empty() {
            self.open();
        }
    }

    /// The title the program set for tab `id`.
    fn set_title(&self, id: u64, title: String) {
        if title.is_empty() {
            return;
        }
        if let Some(tab) = self.tabs.get_untracked().iter().find(|tab| tab.id == id) {
            tab.title.set(title);
        }
    }
}

/// Feeds one tab's output into its terminal state, and into the terminal
/// element while it shows it.
fn spawn_pump(
    state: Rc<TabsState>,
    id: u64,
    mut emulator: GhosttyEmulator,
    pty: PtySession,
    mut rx: UnboundedReceiver<Message>,
) {
    let term_ref = state
        .runtimes
        .borrow()
        .get(&id)
        .map(|runtime| runtime.term_ref)
        .expect("the tab was just added");
    spawn(async move {
        let mut decoder = Utf8Decoder::default();
        while let Some(message) = rx.recv().await {
            match message {
                Message::Output(bytes) => {
                    let text = decoder.push(&bytes);
                    if text.is_empty() {
                        continue;
                    }
                    match term_ref.api::<TerminalApi>() {
                        // The element feeds the same terminal state and
                        // reports titles, bells and replies itself.
                        Some(api) => api.write(text),
                        // The tab is hidden: keep its screen current.
                        None => {
                            emulator.feed_output(text.as_bytes());
                            for event in emulator.take_events() {
                                match event {
                                    TerminalEmulatorEvent::Reply(bytes) => pty.write(&bytes),
                                    TerminalEmulatorEvent::Title(title) => {
                                        state.set_title(id, title)
                                    }
                                    TerminalEmulatorEvent::Bell => {}
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                Message::Exited => {
                    state.close(id);
                    break;
                }
            }
        }
    });
}

/// The app's root component.
#[component]
pub fn App() -> impl IntoElement {
    let state = TabsState::new(Config::read());
    bind_keys(&state);

    view()
        .flex_1()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .flex_col()
        .child(tab_strip(state.clone()))
        .child(terminal_area(state))
}

/// The window's keyboard: tabs and their pages, as every terminal app has
/// them (`DESIGN.md`, "Keyboard").
fn bind_keys(state: &Rc<TabsState>) {
    let open = state.clone();
    on_key("mod+t", move |_| open.open());

    let close = state.clone();
    on_key("mod+w", move |_| {
        let active = close.active.get_untracked();
        close.close(active);
    });

    for number in 1..=9_u64 {
        let select = state.clone();
        on_key(&format!("mod+{number}"), move |_| {
            select.select_index((number - 1) as usize);
        });
    }

    let next = state.clone();
    on_key("ctrl+tab", move |_| next.cycle(1));
    let previous = state.clone();
    on_key("ctrl+shift+tab", move |_| previous.cycle(-1));
}

/// The tab strip: one tab per shell, and the button that opens another.
fn tab_strip(state: Rc<TabsState>) -> impl IntoElement {
    let list = state.clone();
    let active = state.active;
    let add = {
        let state = state.clone();
        IconButton::new(IconName::Plus, "New tab").on_press(move || state.open())
    };

    view()
        .flex_row()
        .items_center()
        .gap_1()
        .h(px(38.0))
        .ps(px(8.0))
        .pe(px(8.0))
        .bg(move || theme().card)
        .border_b(px(1.0))
        .border_color(move || theme().border)
        .child(
            tabs()
                .flex_row()
                .items_center()
                .gap_1()
                .flex_1()
                .min_w(px(0.0))
                .child(each(
                    move || list.tabs.get(),
                    |tab: &TabInfo| tab.id,
                    move |item: ReadSignal<TabInfo>, _index: ReadSignal<usize>| {
                        let info = item.get();
                        let (id, title) = (info.id, info.title);
                        let select = state.clone();
                        let close = state.clone();
                        terminal_tab(
                            title,
                            move || active.get() == id,
                            move || select.select(id),
                            move || close.close(id),
                        )
                        .into_element()
                    },
                )),
        )
        .child(add)
}

/// The terminal itself: the active tab's, mounted while it is active.
fn terminal_area(state: Rc<TabsState>) -> impl IntoElement {
    let active = state.active;
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(each(
            move || vec![active.get()],
            |id| *id,
            move |item: ReadSignal<u64>, _index: ReadSignal<usize>| {
                let id = item.get();
                let runtime = state.runtimes.borrow().get(&id).cloned();
                match runtime {
                    Some(runtime) => terminal_pane(state.clone(), id, runtime),
                    None => view().into_element(),
                }
            },
        ))
}

/// One tab's terminal element: its own Ghostty state through context, its
/// shell through the events, its title through the program.
fn terminal_pane(state: Rc<TabsState>, id: u64, runtime: Rc<TabRuntime>) -> AnyElement {
    // The element below looks the emulator up in its own scope: this row's.
    provide_context(runtime.emulator.factory());

    let config = state.config.clone();
    let focus = runtime.term_ref;
    // A terminal takes the keyboard when it shows, as terminal apps do. The
    // element registers its ref's methods only once the turn's views are
    // mounted, so the focus is asked for after the commit.
    spawn(async move {
        let _ = run_on_main_thread(|| ()).await;
        if let Some(api) = focus.api::<TerminalApi>() {
            api.focus();
        }
    });
    let typing = runtime.pty.clone();
    let resizing = runtime.pty.clone();
    let titles = state.clone();

    terminal()
        .component_ref(&runtime.term_ref)
        .scrollback(config.scrollback)
        .font_size(px(config.font.size))
        .line_height(px(config.font.line_height))
        .cursor_class("bg-foreground/60")
        .accessibility_label("Terminal")
        .flex_1()
        .min_h(px(0.0))
        .on_data(move |data: &SharedString| {
            if let Some(pty) = &typing {
                pty.write(data.as_bytes());
            }
        })
        .on_resize(move |event: &TerminalEvent| {
            if let TerminalEvent::Resize(cols, rows) = event
                && let Some(pty) = &resizing
            {
                pty.resize(TerminalSize::new(*cols as u16, *rows as u16));
            }
        })
        .on_title_change(move |title: &SharedString| titles.set_title(id, title.to_string()))
        .into_element()
}
