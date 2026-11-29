# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- Mouse support: the wheel scrolls lists and the preview, a click selects and focuses a pane. `--no-mouse` turns it off (#4).
- `Ctrl-d` / `Ctrl-u` scroll the preview by half a page (#5).
- `S` stows every package in the repo at once.
- `1` / `2` focus the packages / files pane.
- `lazydot completions <shell>` prints completions for bash, zsh, fish, elvish and PowerShell (#8).
- The help popup is grouped by section and scrolls with `j` / `k`.
- Built-in catalog of about 50 known apps (`data/apps.toml`). Each app's files are grouped into one package (`zsh` = `.zshrc` + `.zshenv` + `~/.config/zsh`), known apps are listed first with their display name, and other folders are marked `?`. Adds WezTerm, Ghostty and Zed (#1), hides many more cache/state folders (#2), and makes adding an app a one-entry PR (#10).
- `ui.show_unknown = false` lists only known apps.
- `/` fuzzy-filters the package list by name or app name (`/neo` finds `nvim`), with matched letters highlighted. `Enter` keeps the filter, `Esc` clears it, arrow keys move while typing (#12).
- Config file `~/.config/lazydot/config.toml` with `repo`, `ignore` globs, extra `scan` paths, `stow.folding` and `ui.mouse`. `lazydot config init` writes a commented starter file, `lazydot config path` shows its location, and `--config` / `LAZYDOT_CONFIG` point at another file. Unknown keys are errors (#9).

### Fixed
- Stowing on a machine without `~/.config` (or `~/.local/bin`, `~/Library/...`) no longer turns that whole folder into a symlink into one package. Shared folders are created as real directories and packages are linked inside them.

### Changed
- All keybindings live in one table (`src/tui/keymap.rs`); the help popup, status-bar hints and README table are generated from it, and a test keeps the README in sync (#3).
- **`Esc` no longer quits.** It closes popups and cancels; use `q` or `Ctrl-c` to quit.
- Untracked `~/.bashrc` is now offered as the `bash` package (with `.bash_profile` etc.) instead of `bashrc`. Existing repos keep their package names and keep working.

## [0.2.0] - 2026-11-25

A safety-focused rewrite. **Upgrading from 0.1.x is strongly recommended.**

### Fixed
- Stowing a package that exists only in the repo (the new-machine case) no longer moves the repo folder to `.bak` and leaves a dangling link.
- Files in the way are no longer renamed to `<name>.bak` beside the original (which overwrote earlier backups). They are moved to `$XDG_STATE_HOME/lazydot/backups/<timestamp>/`.
- Adopting a symlink owned by another tool (Nix, home-manager, …) no longer replaces it with a dangling link. It is skipped with an explanation.
- Moving across filesystems falls back to copy + delete instead of failing.
- A failure partway through an operation rolls back the steps already done.
- Errors are shown in the new log pane instead of being ignored.
- The terminal is restored on errors and panics.
- Selecting a package after the list shrinks no longer panics.
- Unstow removes dangling links too, and only ever removes links that point into the repo.

### Added
- Real per-file link status read from disk: linked, not linked, conflict, untracked, managed by another tool. Packages show stowed / partial / unstowed / conflict.
- GNU Stow compatible repo scanning, including Stow's relative symlinks.
- Confirm dialog listing every move, link and backup before anything happens.
- `R` restore: move a package back out of the repo as regular files.
- Log pane, context key hints, `r` rescan, `g`/`G`, preview scrolling.
- CLI: `status`, `adopt`, `stow [--all]`, `unstow`, `restore`, `--repo`, `--dry-run`, `--version`.
- Preview is size-limited and detects binary files.
- Discovery hides browser profiles and caches, and covers more common files.

### Changed
- Removed unused dependencies (`tokio`, `serde`, `serde_json`, `toml`). Upgraded to ratatui 0.30.
- Mouse capture is off, so normal terminal text selection works.
- Clear compile error on unsupported platforms (Windows).

## [0.1.1] - 2026-03-24
## [0.1.0] - 2026-03-23
- Initial release.

[Unreleased]: https://github.com/itxmjr/LazyDot/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/itxmjr/LazyDot/compare/v0.1.1...v0.2.0
