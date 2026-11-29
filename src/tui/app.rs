//! TUI state machine. Contains no terminal I/O so it can be unit tested.

use crate::config::Config;
use crate::core::model::{Entry, Package, PackageStatus};
use crate::core::{ops, scan, Plan};
use crate::tui::fuzzy::Fuzzy;
use crate::tui::input::{InputEvent, LineInput};
use crate::tui::keymap::{self, Cmd};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ratatui::widgets::ListState;
use std::fs;
use std::io::Read;
use std::path::Path;

const PREVIEW_LIMIT: u64 = 64 * 1024;
const LOG_CAPACITY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Packages,
    Files,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Help,
    Confirm(Plan),
    /// Typing in the `/` filter.
    Filter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub level: Level,
    pub text: String,
}

/// Screen areas from the last draw, used for mouse hit-testing and paging.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaneAreas {
    pub packages: Rect,
    pub files: Rect,
    pub preview: Rect,
}

const MOUSE_SCROLL_LINES: u16 = 3;

#[derive(Debug, Clone, Copy)]
enum Op {
    Adopt,
    Stow,
    Unstow,
    Restore,
}

pub struct App {
    pub config: Config,
    pub packages: Vec<Package>,
    /// Indices into `packages` that pass the filter, in display order.
    /// `package_state` selects within this list.
    pub visible: Vec<usize>,
    pub filter: LineInput,
    pub package_state: ListState,
    pub file_state: ListState,
    pub focus: Focus,
    pub mode: Mode,
    pub preview: String,
    pub preview_scroll: u16,
    pub help_scroll: u16,
    /// Filled in by `ui::draw` every frame.
    pub areas: PaneAreas,
    pub log: Vec<LogLine>,
    pub dry_run: bool,
    pub should_quit: bool,
}

impl App {
    pub fn new(config: Config, dry_run: bool) -> Self {
        let mut app = Self {
            config,
            packages: Vec::new(),
            visible: Vec::new(),
            filter: LineInput::default(),
            package_state: ListState::default(),
            file_state: ListState::default(),
            focus: Focus::Packages,
            mode: Mode::Normal,
            preview: String::new(),
            preview_scroll: 0,
            help_scroll: 0,
            areas: PaneAreas::default(),
            log: Vec::new(),
            dry_run,
            should_quit: false,
        };
        app.refresh();
        let tracked = app.packages.iter().filter(|p| p.tracked).count();
        app.push_log(
            Level::Info,
            format!(
                "Repo: {}  ({} tracked, {} untracked)",
                app.config.display_path(&app.config.dotfiles_repo),
                tracked,
                app.packages.len() - tracked
            ),
        );
        if let Some(path) = app.config.config_file.clone() {
            let shown = app.config.display_path(&path);
            app.push_log(Level::Info, format!("Config: {shown}"));
        }
        for warning in app.config.warnings.clone() {
            app.push_log(Level::Warn, warning);
        }
        if dry_run {
            app.push_log(Level::Warn, "Dry-run mode: no changes will be made");
        }
        app
    }

    pub fn selected_package(&self) -> Option<&Package> {
        self.package_state
            .selected()
            .and_then(|i| self.visible.get(i))
            .and_then(|&p| self.packages.get(p))
    }

    /// Packages shown in the list (after the filter), in order.
    pub fn visible_packages(&self) -> impl Iterator<Item = &Package> {
        self.visible.iter().filter_map(|&i| self.packages.get(i))
    }

    /// Recompute `visible` from the filter text, keeping the selected
    /// package selected if it still matches.
    fn apply_filter(&mut self) {
        let keep = self.selected_package().map(|p| (p.name.clone(), p.tracked));
        let mut fuzzy = Fuzzy::new(self.filter.text());
        self.visible = self
            .packages
            .iter()
            .enumerate()
            .filter(|(_, p)| fuzzy.score(&filter_haystack(p)).is_some())
            .map(|(i, _)| i)
            .collect();
        let idx = keep.and_then(|key| self.position_visible(&key));
        self.select_package(idx.or(Some(0)));
    }

    fn position_visible(&self, (name, tracked): &(String, bool)) -> Option<usize> {
        let pkgs: Vec<&Package> = self.visible_packages().collect();
        pkgs.iter()
            .position(|p| &p.name == name && p.tracked == *tracked)
            .or_else(|| pkgs.iter().position(|p| &p.name == name))
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        let pkg = self.selected_package()?;
        pkg.entries.get(self.file_state.selected()?)
    }

    pub fn push_log(&mut self, level: Level, text: impl Into<String>) {
        self.log.push(LogLine {
            level,
            text: text.into(),
        });
        if self.log.len() > LOG_CAPACITY {
            self.log.drain(..self.log.len() - LOG_CAPACITY);
        }
    }

    /// Rescan disk, keeping the selected package (by name) when possible.
    pub fn refresh(&mut self) {
        let keep = self.selected_package().map(|p| (p.name.clone(), p.tracked));
        let previous = self.package_state.selected();
        self.packages = scan::scan(&self.config);
        let mut fuzzy = Fuzzy::new(self.filter.text());
        self.visible = (0..self.packages.len())
            .filter(|&i| fuzzy.score(&filter_haystack(&self.packages[i])).is_some())
            .collect();
        let idx = keep
            .and_then(|key| self.position_visible(&key))
            .or(previous);
        self.select_package(idx);
    }

    fn select_package(&mut self, idx: Option<usize>) {
        let len = self.visible.len();
        let idx = if len == 0 {
            None
        } else {
            Some(idx.unwrap_or(0).min(len - 1))
        };
        self.package_state.select(idx);
        self.select_file(Some(0));
    }

    fn select_file(&mut self, idx: Option<usize>) {
        let len = self.selected_package().map_or(0, |p| p.entries.len());
        let idx = if len == 0 {
            None
        } else {
            Some(idx.unwrap_or(0).min(len - 1))
        };
        self.file_state.select(idx);
        self.update_preview();
    }

    fn move_selection(&mut self, delta: isize) {
        let (len, current) = match self.focus {
            Focus::Packages => (self.visible.len(), self.package_state.selected()),
            Focus::Files => (
                self.selected_package().map_or(0, |p| p.entries.len()),
                self.file_state.selected(),
            ),
        };
        if len == 0 {
            return;
        }
        let next = match current {
            Some(i) => (i as isize + delta).rem_euclid(len as isize) as usize,
            None => 0,
        };
        match self.focus {
            Focus::Packages => self.select_package(Some(next)),
            Focus::Files => self.select_file(Some(next)),
        }
    }

    fn jump(&mut self, to_end: bool) {
        let idx = if to_end { usize::MAX } else { 0 };
        match self.focus {
            Focus::Packages => self.select_package(Some(idx)),
            Focus::Files => self.select_file(Some(idx)),
        }
    }

    pub fn update_preview(&mut self) {
        self.preview_scroll = 0;
        self.preview = match self.selected_entry() {
            None => String::new(),
            Some(entry) => {
                let path = entry
                    .source
                    .as_deref()
                    .filter(|s| s.exists())
                    .unwrap_or(&entry.target);
                render_preview(path)
            }
        };
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            // Ctrl-c always quits, whatever popup is open.
            self.should_quit = true;
            return;
        }
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Help => match key.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') => self.help_scroll = 0,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.help_scroll = self.help_scroll.saturating_add(1);
                    self.mode = Mode::Help;
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                    self.mode = Mode::Help;
                }
                _ => self.mode = Mode::Help,
            },
            Mode::Confirm(plan) => match key.code {
                KeyCode::Char('y') | KeyCode::Enter => self.execute(plan),
                KeyCode::Char('n') | KeyCode::Esc | KeyCode::Char('q') => {
                    self.push_log(Level::Info, format!("{}: cancelled", plan.title));
                }
                _ => self.mode = Mode::Confirm(plan),
            },
            Mode::Filter => match key.code {
                // Arrows still move through the narrowed list while typing.
                KeyCode::Down => {
                    self.move_selection(1);
                    self.mode = Mode::Filter;
                }
                KeyCode::Up => {
                    self.move_selection(-1);
                    self.mode = Mode::Filter;
                }
                _ => match self.filter.handle(key) {
                    InputEvent::Submit => {}
                    InputEvent::Cancel => self.clear_filter(),
                    InputEvent::Edited => {
                        self.apply_filter();
                        self.mode = Mode::Filter;
                    }
                    InputEvent::Ignored => self.mode = Mode::Filter,
                },
            },
            Mode::Normal => {
                if let Some(cmd) = keymap::lookup(&key) {
                    self.run_cmd(cmd);
                }
            }
        }
    }

    /// Execute a normal-mode command. Every [`Cmd`] is handled here.
    pub fn run_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Quit => self.should_quit = true,
            Cmd::Help => self.mode = Mode::Help,
            Cmd::Rescan => {
                self.refresh();
                self.push_log(Level::Info, "Rescanned");
            }
            Cmd::FocusPackages => self.focus = Focus::Packages,
            Cmd::FocusFiles => self.focus = Focus::Files,
            Cmd::NextPane => {
                self.focus = match self.focus {
                    Focus::Packages => Focus::Files,
                    Focus::Files => Focus::Packages,
                }
            }
            // Clears an active filter. Deliberately never quits.
            Cmd::Cancel => {
                if !self.filter.is_empty() {
                    self.clear_filter();
                }
            }
            Cmd::Filter => {
                self.focus = Focus::Packages;
                self.mode = Mode::Filter;
            }
            Cmd::Down => self.move_selection(1),
            Cmd::Up => self.move_selection(-1),
            Cmd::Top => self.jump(false),
            Cmd::Bottom => self.jump(true),
            Cmd::PreviewDown => self.scroll_preview(10),
            Cmd::PreviewUp => self.scroll_preview(-10),
            Cmd::HalfPageDown => self.scroll_preview(self.half_page()),
            Cmd::HalfPageUp => self.scroll_preview(-self.half_page()),
            Cmd::Adopt => self.propose(Op::Adopt),
            Cmd::Stow => self.propose(Op::Stow),
            Cmd::StowAll => self.propose_stow_all(),
            Cmd::Unstow => self.propose(Op::Unstow),
            Cmd::Restore => self.propose(Op::Restore),
        }
    }

    /// Is this command meaningful for the current selection? Drives the
    /// context-sensitive hints in the status bar.
    pub fn cmd_available(&self, cmd: Cmd) -> bool {
        let status = self.selected_package().map(|p| p.status());
        match cmd {
            Cmd::Adopt => status == Some(PackageStatus::Untracked),
            Cmd::Stow => matches!(
                status,
                Some(PackageStatus::Unstowed | PackageStatus::Partial | PackageStatus::Conflict)
            ),
            Cmd::Unstow => matches!(
                status,
                Some(PackageStatus::Stowed | PackageStatus::Partial | PackageStatus::Conflict)
            ),
            Cmd::Restore => status.is_some_and(|s| s != PackageStatus::Untracked),
            Cmd::StowAll => self
                .packages
                .iter()
                .any(|p| p.tracked && p.status() != PackageStatus::Stowed),
            _ => true,
        }
    }

    fn clear_filter(&mut self) {
        self.filter.clear();
        self.apply_filter();
    }

    fn half_page(&self) -> i32 {
        (i32::from(self.areas.preview.height.saturating_sub(2)) / 2).max(1)
    }

    fn scroll_preview(&mut self, delta: i32) {
        let lines = self.preview.lines().count() as i32;
        let visible = i32::from(self.areas.preview.height.saturating_sub(2));
        let max = (lines - visible).max(0);
        let next = (i32::from(self.preview_scroll) + delta).clamp(0, max);
        self.preview_scroll = next as u16;
    }

    pub fn handle_mouse(&mut self, ev: MouseEvent) {
        if self.mode != Mode::Normal {
            return;
        }
        let pos = Position::new(ev.column, ev.row);
        let a = self.areas;
        let pane = if a.packages.contains(pos) {
            Some(Focus::Packages)
        } else if a.files.contains(pos) {
            Some(Focus::Files)
        } else {
            None
        };
        let in_preview = a.preview.contains(pos);
        let lines = MOUSE_SCROLL_LINES as isize;

        match ev.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let dir = if ev.kind == MouseEventKind::ScrollDown {
                    1
                } else {
                    -1
                };
                if in_preview {
                    self.scroll_preview(dir * i32::from(MOUSE_SCROLL_LINES));
                } else if let Some(focus) = pane {
                    self.focus = focus;
                    for _ in 0..lines {
                        self.step_selection(dir as isize);
                    }
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(focus) = pane else { return };
                self.focus = focus;
                let (area, state) = match focus {
                    Focus::Packages => (a.packages, &self.package_state),
                    Focus::Files => (a.files, &self.file_state),
                };
                // Row 0 of the area is the border; rows map onto the scrolled list.
                if ev.row <= area.y || ev.row + 1 >= area.y + area.height {
                    return;
                }
                let idx = state.offset() + usize::from(ev.row - area.y - 1);
                match focus {
                    Focus::Packages if idx < self.visible.len() => self.select_package(Some(idx)),
                    Focus::Files
                        if idx < self.selected_package().map_or(0, |p| p.entries.len()) =>
                    {
                        self.select_file(Some(idx))
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Move selection without wrapping (used for mouse wheel).
    fn step_selection(&mut self, delta: isize) {
        let (len, current) = match self.focus {
            Focus::Packages => (self.visible.len(), self.package_state.selected()),
            Focus::Files => (
                self.selected_package().map_or(0, |p| p.entries.len()),
                self.file_state.selected(),
            ),
        };
        if len == 0 {
            return;
        }
        let next = (current.unwrap_or(0) as isize + delta).clamp(0, len as isize - 1) as usize;
        if Some(next) == current {
            return;
        }
        match self.focus {
            Focus::Packages => self.select_package(Some(next)),
            Focus::Files => self.select_file(Some(next)),
        }
    }

    fn propose_stow_all(&mut self) {
        let mut all = Plan::new("Stow all packages");
        for pkg in self.packages.iter().filter(|p| p.tracked) {
            let plan = ops::plan_stow(&self.config, pkg);
            all.actions.extend(plan.actions);
            all.skipped.extend(plan.skipped);
        }
        if all.is_noop() {
            self.push_log(Level::Warn, "Stow all: everything is already stowed");
            return;
        }
        self.mode = Mode::Confirm(all);
    }

    fn propose(&mut self, op: Op) {
        let Some(pkg) = self.selected_package() else {
            return;
        };
        let plan = match op {
            Op::Adopt => ops::plan_adopt(&self.config, pkg),
            Op::Stow => ops::plan_stow(&self.config, pkg),
            Op::Unstow => ops::plan_unstow(&self.config, pkg),
            Op::Restore => ops::plan_restore(&self.config, pkg),
        };
        if plan.is_noop() {
            let reason = if plan.skipped.is_empty() {
                match (op, pkg.status()) {
                    (Op::Stow, PackageStatus::Stowed) => "already stowed".to_string(),
                    (Op::Unstow, _) => "nothing is linked".to_string(),
                    _ => "nothing to do".to_string(),
                }
            } else {
                plan.skipped.join("; ")
            };
            self.push_log(Level::Warn, format!("{}: {reason}", plan.title));
            return;
        }
        self.mode = Mode::Confirm(plan);
    }

    fn execute(&mut self, plan: Plan) {
        if self.dry_run {
            self.push_log(
                Level::Warn,
                format!(
                    "{}: dry run, {} step(s) not executed",
                    plan.title,
                    plan.actions.len()
                ),
            );
            return;
        }
        match plan.execute() {
            Ok(()) => {
                self.push_log(Level::Success, format!("{}: done", plan.title));
                for note in &plan.skipped {
                    self.push_log(Level::Warn, format!("  skipped: {note}"));
                }
            }
            Err(e) => self.push_log(Level::Error, format!("{e:#}")),
        }
        self.refresh();
    }
}

/// What the filter matches against: the package name, then the app's
/// display name (so `/neo` finds `nvim`).
pub fn filter_haystack(p: &Package) -> String {
    match p.known {
        Some(app) => format!("{} {}", p.name, app.display),
        None => p.name.clone(),
    }
}

/// Text preview for a file or directory. Bounded in size; binary-safe.
fn render_preview(path: &Path) -> String {
    let Ok(meta) = fs::metadata(path) else {
        return match fs::read_link(path) {
            Ok(dest) => format!("Broken symlink → {}", dest.display()),
            Err(e) => format!("Cannot read {}: {e}", path.display()),
        };
    };
    if meta.is_dir() {
        let mut names: Vec<String> = fs::read_dir(path)
            .map(|rd| {
                rd.flatten()
                    .map(|e| {
                        let dir = e.path().is_dir();
                        format!(
                            "{}{}",
                            e.file_name().to_string_lossy(),
                            if dir { "/" } else { "" }
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort_by_key(|n| n.to_lowercase());
        let total = names.len();
        names.truncate(500);
        let mut out = format!("{}/  ({total} entries)\n\n", path.display());
        for n in names {
            out.push_str("  ");
            out.push_str(&n);
            out.push('\n');
        }
        return out;
    }

    let mut buf = Vec::new();
    match fs::File::open(path).and_then(|f| f.take(PREVIEW_LIMIT).read_to_end(&mut buf)) {
        Err(e) => format!("Cannot read {}: {e}", path.display()),
        Ok(_) if buf.iter().take(8192).any(|&b| b == 0) => {
            format!("Binary file ({} bytes)", meta.len())
        }
        Ok(_) => {
            let mut text = String::from_utf8_lossy(&buf).into_owned();
            if meta.len() > PREVIEW_LIMIT {
                text.push_str(&format!(
                    "\n… truncated ({} of {} bytes shown)",
                    PREVIEW_LIMIT,
                    meta.len()
                ));
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn key(c: char) -> KeyEvent {
        KeyEvent::from(KeyCode::Char(c))
    }

    fn app_with(configs: &[&str]) -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        for c in configs {
            fs::create_dir_all(home.join(".config").join(c)).unwrap();
            fs::write(home.join(".config").join(c).join("conf"), "x").unwrap();
        }
        let config = Config::new(home.clone(), home.join(".dotfiles"), dir.path().join("bk"));
        (dir, App::new(config, false))
    }

    /// C7: selection must stay in bounds when the list shrinks.
    #[test]
    fn selection_is_clamped_after_refresh() {
        let (dir, mut app) = app_with(&["a", "b", "c"]);
        app.handle_key(key('G'));
        assert_eq!(app.package_state.selected(), Some(2));
        fs::remove_dir_all(dir.path().join("home/.config/c")).unwrap();
        fs::remove_dir_all(dir.path().join("home/.config/b")).unwrap();
        app.handle_key(key('r'));
        assert_eq!(app.package_state.selected(), Some(0));
        assert!(app.selected_package().is_some());
    }

    #[test]
    fn empty_home_does_not_panic() {
        let (_dir, mut app) = app_with(&[]);
        for c in ['j', 'k', 'l', 'j', 'a', 's', 'u', 'R', 'G', 'g'] {
            app.handle_key(key(c));
        }
        assert!(app.selected_package().is_none());
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn adopt_goes_through_confirm_and_can_be_cancelled() {
        let (_dir, mut app) = app_with(&["nvim"]);
        app.handle_key(key('a'));
        assert!(matches!(app.mode, Mode::Confirm(_)));
        app.handle_key(key('n'));
        assert_eq!(app.mode, Mode::Normal);
        assert!(!app.packages[0].tracked);

        app.handle_key(key('a'));
        app.handle_key(key('y'));
        assert!(app.packages[0].tracked, "log: {:?}", app.log);
        assert_eq!(app.packages[0].status(), PackageStatus::Stowed);
    }

    #[test]
    fn dry_run_never_executes() {
        let (dir, _) = app_with(&["nvim"]);
        let home = dir.path().join("home");
        let mut app = App::new(
            Config::new(home.clone(), home.join(".dotfiles"), dir.path().join("bk")),
            true,
        );
        app.handle_key(key('a'));
        app.handle_key(key('y'));
        assert!(!home.join(".config/nvim").is_symlink());
    }

    #[test]
    fn preview_is_bounded_and_binary_safe() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big");
        fs::write(&big, "a".repeat(200_000)).unwrap();
        assert!(render_preview(&big).contains("truncated"));
        let bin = dir.path().join("bin");
        fs::write(&bin, [0u8, 1, 2, 3]).unwrap();
        assert!(render_preview(&bin).starts_with("Binary file"));
    }

    #[test]
    fn esc_does_not_quit_but_q_and_ctrl_c_do() {
        let (_dir, mut app) = app_with(&["nvim"]);
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(!app.should_quit);
        app.handle_key(key('?'));
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.should_quit, "Ctrl-c quits even from a popup");
        let (_dir, mut app) = app_with(&["nvim"]);
        app.handle_key(key('q'));
        assert!(app.should_quit);
    }

    #[test]
    fn half_page_scroll_is_clamped() {
        let (dir, mut app) = app_with(&["big"]);
        let lines: String = (0..100).map(|i| format!("line {i}\n")).collect();
        fs::write(dir.path().join("home/.config/big/conf"), lines).unwrap();
        app.focus = Focus::Files;
        app.update_preview();
        app.preview = render_preview(&dir.path().join("home/.config/big/conf"));
        app.areas.preview = Rect::new(0, 0, 40, 22); // 20 visible lines
        app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
        assert_eq!(app.preview_scroll, 10);
        for _ in 0..20 {
            app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
        }
        assert_eq!(app.preview_scroll, 80, "stops at the last full page");
        app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(app.preview_scroll, 70);
    }

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn mouse_click_selects_and_wheel_scrolls() {
        let (_dir, mut app) = app_with(&["a", "b", "c", "d"]);
        app.areas = PaneAreas {
            packages: Rect::new(0, 0, 20, 10),
            files: Rect::new(20, 0, 20, 10),
            preview: Rect::new(40, 0, 40, 10),
        };
        // Row 0 is the border; row 3 is the third item.
        app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), 5, 3));
        assert_eq!(app.package_state.selected(), Some(2));
        // Clicking the border or past the end does nothing.
        app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), 5, 0));
        app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), 5, 8));
        assert_eq!(app.package_state.selected(), Some(2));
        // The wheel moves without wrapping.
        app.handle_mouse(mouse(MouseEventKind::ScrollDown, 5, 5));
        assert_eq!(app.package_state.selected(), Some(3));
        app.handle_mouse(mouse(MouseEventKind::ScrollUp, 5, 5));
        assert_eq!(app.package_state.selected(), Some(0));
        // Clicking the files pane focuses it.
        app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), 25, 1));
        assert_eq!(app.focus, Focus::Files);
    }

    #[test]
    fn stow_all_links_every_tracked_package() {
        let (dir, mut app) = app_with(&[]);
        let repo = dir.path().join("home/.dotfiles");
        for p in ["nvim", "kitty"] {
            let d = repo.join(p).join(".config").join(p);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("conf"), "x").unwrap();
        }
        app.refresh();
        assert!(app.cmd_available(Cmd::StowAll));
        app.handle_key(key('S'));
        let Mode::Confirm(plan) = &app.mode else {
            panic!("expected a confirm dialog")
        };
        assert_eq!(plan.actions.len(), 2);
        app.handle_key(key('y'));
        assert!(app
            .packages
            .iter()
            .all(|p| p.status() == PackageStatus::Stowed));
        assert!(!app.cmd_available(Cmd::StowAll));
    }

    #[test]
    fn status_hints_follow_selection() {
        let (_dir, app) = app_with(&["nvim"]);
        assert!(app.cmd_available(Cmd::Adopt));
        assert!(!app.cmd_available(Cmd::Stow));
        assert!(!app.cmd_available(Cmd::Unstow));
    }

    fn type_str(app: &mut App, s: &str) {
        for c in s.chars() {
            app.handle_key(key(c));
        }
    }

    fn visible_names(app: &App) -> Vec<String> {
        app.visible_packages().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn filter_narrows_matches_display_names_and_clears() {
        let (_dir, mut app) = app_with(&["nvim", "kitty", "helix", "mystery"]);
        app.handle_key(key('/'));
        assert_eq!(app.mode, Mode::Filter);
        type_str(&mut app, "neo"); // matches nvim's display name "Neovim"
        assert_eq!(visible_names(&app), vec!["nvim"]);
        assert_eq!(app.selected_package().unwrap().name, "nvim");

        // Enter keeps the filter and returns to normal mode; keys work again.
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(visible_names(&app), vec!["nvim"]);
        app.handle_key(key('j')); // wraps within the single match
        assert_eq!(app.selected_package().unwrap().name, "nvim");

        // Esc in normal mode clears it, without quitting.
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(!app.should_quit);
        assert_eq!(app.visible.len(), 4);
        assert_eq!(
            app.selected_package().unwrap().name,
            "nvim",
            "selection kept"
        );
    }

    #[test]
    fn filter_with_no_matches_and_arrows_while_typing() {
        let (_dir, mut app) = app_with(&["alacritty", "atuin", "kitty"]);
        app.handle_key(key('/'));
        type_str(&mut app, "a");
        assert_eq!(app.visible.len(), 2, "{:?}", visible_names(&app));
        app.handle_key(KeyEvent::from(KeyCode::Down));
        assert_eq!(app.mode, Mode::Filter, "arrows don't leave the filter");
        assert_eq!(app.selected_package().unwrap().name, "atuin");
        // Typing 'j' while filtering is text, not "move down".
        type_str(&mut app, "zzz");
        assert!(app.visible.is_empty());
        assert!(app.selected_package().is_none());
        for c in ['a', 's', 'R'] {
            app.handle_key(key(c)); // typed into the filter, no panic, no action
        }
        assert_eq!(app.filter.text(), "azzzasR");
        // Esc while typing clears and leaves filter mode.
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.visible.len(), 3);
    }

    #[test]
    fn filter_survives_rescan_and_actions() {
        let (_dir, mut app) = app_with(&["nvim", "kitty"]);
        app.handle_key(key('/'));
        type_str(&mut app, "kit");
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        app.handle_key(key('a'));
        app.handle_key(key('y'));
        assert_eq!(visible_names(&app), vec!["kitty"]);
        assert!(app.selected_package().unwrap().tracked);
    }

    #[test]
    fn renders_without_panicking() {
        use ratatui::{backend::TestBackend, Terminal};
        let (_dir, mut app) = app_with(&["nvim", "kitty"]);
        let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
        term.draw(|f| crate::tui::ui::draw(f, &mut app)).unwrap();
        app.handle_key(key('?'));
        term.draw(|f| crate::tui::ui::draw(f, &mut app)).unwrap();
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        app.handle_key(key('a'));
        term.draw(|f| crate::tui::ui::draw(f, &mut app)).unwrap();
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("Adopt"));
        // Tiny terminals must not panic either.
        let mut tiny = Terminal::new(TestBackend::new(10, 4)).unwrap();
        tiny.draw(|f| crate::tui::ui::draw(f, &mut app)).unwrap();
    }
}
