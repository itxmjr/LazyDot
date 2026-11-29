//! The single source of truth for keybindings.
//!
//! Key handling, the `?` help popup, the status-bar hints and the README
//! keybinding table are all derived from [`KEYMAP`]. To add a binding, add a
//! [`Cmd`] variant, handle it in `App::run_cmd`, and add a row here.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Every action the user can trigger from the keyboard in normal mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Quit,
    Help,
    Rescan,
    FocusPackages,
    FocusFiles,
    NextPane,
    Filter,
    Cancel,
    Down,
    Up,
    Top,
    Bottom,
    PreviewDown,
    PreviewUp,
    HalfPageDown,
    HalfPageUp,
    Adopt,
    Stow,
    StowAll,
    Unstow,
    Restore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Global,
    Lists,
    Preview,
    Packages,
}

impl Scope {
    pub fn title(self) -> &'static str {
        match self {
            Scope::Global => "Global",
            Scope::Lists => "Lists",
            Scope::Preview => "Preview",
            Scope::Packages => "Packages",
        }
    }
}

/// A key plus whether Ctrl must be held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: KeyCode,
    pub ctrl: bool,
}

const fn k(c: char) -> Key {
    Key {
        code: KeyCode::Char(c),
        ctrl: false,
    }
}
const fn ctrl(c: char) -> Key {
    Key {
        code: KeyCode::Char(c),
        ctrl: true,
    }
}
const fn code(code: KeyCode) -> Key {
    Key { code, ctrl: false }
}

impl Key {
    /// Human-readable name, e.g. `j`, `↓`, `PgDn`, `Ctrl-d`.
    pub fn name(self) -> String {
        let base = match self.code {
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Up => "↑".into(),
            KeyCode::Down => "↓".into(),
            KeyCode::Left => "←".into(),
            KeyCode::Right => "→".into(),
            KeyCode::PageUp => "PgUp".into(),
            KeyCode::PageDown => "PgDn".into(),
            KeyCode::Home => "Home".into(),
            KeyCode::End => "End".into(),
            KeyCode::Tab => "Tab".into(),
            KeyCode::BackTab => "Shift-Tab".into(),
            KeyCode::Esc => "Esc".into(),
            KeyCode::Enter => "Enter".into(),
            KeyCode::Backspace => "Backspace".into(),
            other => format!("{other:?}"),
        };
        if self.ctrl {
            format!("Ctrl-{base}")
        } else {
            base
        }
    }

    fn matches(self, ev: &KeyEvent) -> bool {
        if self.ctrl != ev.modifiers.contains(KeyModifiers::CONTROL) {
            return false;
        }
        match (self.code, ev.code) {
            // Terminals report Shift+letter as the uppercase char, sometimes
            // with SHIFT set and sometimes not; compare the char only.
            (KeyCode::Char(a), KeyCode::Char(b)) => a == b,
            (a, b) => a == b,
        }
    }
}

pub struct Binding {
    pub keys: &'static [Key],
    pub cmd: Cmd,
    pub desc: &'static str,
    pub scope: Scope,
    /// Short label for the status bar; `None` keeps it out of the bar.
    pub hint: Option<&'static str>,
}

impl Binding {
    /// Keys joined for display, e.g. `j / ↓`.
    pub fn keys_label(&self) -> String {
        self.keys
            .iter()
            .map(|k| k.name())
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// Keys as a Markdown cell, e.g. `` `j` / `↓` ``.
    pub fn keys_markdown(&self) -> String {
        self.keys
            .iter()
            .map(|k| format!("`{}`", k.name()))
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// The first key, used in compact hints.
    pub fn primary(&self) -> String {
        self.keys[0].name()
    }
}

macro_rules! bind {
    ($scope:ident, $cmd:ident, [$($key:expr),+ $(,)?], $desc:expr) => {
        Binding { keys: &[$($key),+], cmd: Cmd::$cmd, desc: $desc, scope: Scope::$scope, hint: None }
    };
    ($scope:ident, $cmd:ident, [$($key:expr),+ $(,)?], $desc:expr, $hint:expr) => {
        Binding { keys: &[$($key),+], cmd: Cmd::$cmd, desc: $desc, scope: Scope::$scope, hint: Some($hint) }
    };
}

pub const KEYMAP: &[Binding] = &[
    bind!(Global, Quit, [k('q'), ctrl('c')], "Quit", "quit"),
    bind!(Global, Help, [k('?')], "Show keybindings", "help"),
    bind!(Global, Rescan, [k('r')], "Rescan disk", "rescan"),
    bind!(Global, FocusPackages, [k('1')], "Focus the packages pane"),
    bind!(Global, FocusFiles, [k('2')], "Focus the files pane"),
    bind!(
        Global,
        NextPane,
        [
            code(KeyCode::Tab),
            k('h'),
            k('l'),
            code(KeyCode::Left),
            code(KeyCode::Right)
        ],
        "Switch pane"
    ),
    bind!(
        Global,
        Filter,
        [k('/')],
        "Filter packages (fuzzy)",
        "filter"
    ),
    bind!(
        Global,
        Cancel,
        [code(KeyCode::Esc)],
        "Clear the filter, close popup or cancel"
    ),
    bind!(Lists, Down, [k('j'), code(KeyCode::Down)], "Move down"),
    bind!(Lists, Up, [k('k'), code(KeyCode::Up)], "Move up"),
    bind!(Lists, Top, [k('g'), code(KeyCode::Home)], "Jump to top"),
    bind!(
        Lists,
        Bottom,
        [k('G'), code(KeyCode::End)],
        "Jump to bottom"
    ),
    bind!(
        Preview,
        PreviewDown,
        [k('J'), code(KeyCode::PageDown)],
        "Scroll preview down"
    ),
    bind!(
        Preview,
        PreviewUp,
        [k('K'), code(KeyCode::PageUp)],
        "Scroll preview up"
    ),
    bind!(
        Preview,
        HalfPageDown,
        [ctrl('d')],
        "Scroll preview half a page down"
    ),
    bind!(
        Preview,
        HalfPageUp,
        [ctrl('u')],
        "Scroll preview half a page up"
    ),
    bind!(
        Packages,
        Adopt,
        [k('a')],
        "Adopt: move into the repo and symlink back",
        "adopt"
    ),
    bind!(
        Packages,
        Stow,
        [k('s')],
        "Stow: link repo files into $HOME (conflicts are backed up)",
        "stow"
    ),
    bind!(
        Packages,
        StowAll,
        [k('S')],
        "Stow every package in the repo",
        "stow all"
    ),
    bind!(
        Packages,
        Unstow,
        [k('u'), k('D')],
        "Unstow: remove links (repo untouched)",
        "unstow"
    ),
    bind!(
        Packages,
        Restore,
        [k('R')],
        "Restore: move files back out of the repo",
        "restore"
    ),
];

/// Find the command bound to a key event in normal mode.
pub fn lookup(ev: &KeyEvent) -> Option<Cmd> {
    KEYMAP
        .iter()
        .find(|b| b.keys.iter().any(|k| k.matches(ev)))
        .map(|b| b.cmd)
}

pub fn binding(cmd: Cmd) -> &'static Binding {
    KEYMAP
        .iter()
        .find(|b| b.cmd == cmd)
        .expect("every Cmd has a binding (checked by tests)")
}

/// The keybinding table as Markdown, exactly as it appears in README.md.
pub fn markdown_table() -> String {
    let mut out = String::from("| Key | Action |\n|---|---|\n");
    for b in KEYMAP {
        out.push_str(&format!("| {} | {} |\n", b.keys_markdown(), b.desc));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const ALL: &[Cmd] = &[
        Cmd::Quit,
        Cmd::Help,
        Cmd::Rescan,
        Cmd::FocusPackages,
        Cmd::FocusFiles,
        Cmd::NextPane,
        Cmd::Filter,
        Cmd::Cancel,
        Cmd::Down,
        Cmd::Up,
        Cmd::Top,
        Cmd::Bottom,
        Cmd::PreviewDown,
        Cmd::PreviewUp,
        Cmd::HalfPageDown,
        Cmd::HalfPageUp,
        Cmd::Adopt,
        Cmd::Stow,
        Cmd::StowAll,
        Cmd::Unstow,
        Cmd::Restore,
    ];

    #[test]
    fn every_cmd_has_exactly_one_binding() {
        for cmd in ALL {
            let n = KEYMAP.iter().filter(|b| b.cmd == *cmd).count();
            assert_eq!(n, 1, "{cmd:?} has {n} bindings");
        }
        assert_eq!(KEYMAP.len(), ALL.len(), "update ALL when adding a Cmd");
    }

    #[test]
    fn no_key_is_bound_twice() {
        let mut seen = HashSet::new();
        for b in KEYMAP {
            for key in b.keys {
                assert!(seen.insert(key.name()), "{} is bound twice", key.name());
            }
        }
    }

    #[test]
    fn lookup_handles_ctrl_and_shift() {
        assert_eq!(
            lookup(&KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            Some(Cmd::HalfPageDown)
        );
        assert_eq!(
            lookup(&KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT)),
            Some(Cmd::Unstow)
        );
        assert_eq!(lookup(&KeyEvent::from(KeyCode::Char('d'))), None);
        assert_eq!(lookup(&KeyEvent::from(KeyCode::Char('j'))), Some(Cmd::Down));
    }

    #[test]
    fn readme_keybinding_table_is_up_to_date() {
        let readme = include_str!("../../README.md");
        assert!(
            readme.contains(&markdown_table()),
            "README.md keybinding table is out of date. Replace it with:\n\n{}",
            markdown_table()
        );
    }
}
