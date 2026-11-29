//! Terminal front end.

pub mod app;
pub mod fuzzy;
pub mod input;
pub mod keymap;
pub mod theme;
pub mod ui;

use crate::config::Config;
use anyhow::Result;
use app::App;
use ratatui::crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind},
    execute,
};
use std::io::stdout;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub dry_run: bool,
    pub mouse: bool,
}

/// Run the interactive UI. The terminal is restored on normal exit, on
/// error, and on panic (ratatui installs a panic hook in `init`).
pub fn run(config: Config, opts: Options) -> Result<()> {
    let mut app = App::new(config, opts.dry_run);
    let mut terminal = ratatui::init();
    if opts.mouse {
        execute!(stdout(), EnableMouseCapture)?;
    }
    let result = (|| -> Result<()> {
        while !app.should_quit {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            if event::poll(Duration::from_millis(250))? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => app.handle_key(key),
                    Event::Mouse(m) if opts.mouse => app.handle_mouse(m),
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    if opts.mouse {
        let _ = execute!(stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    result
}
