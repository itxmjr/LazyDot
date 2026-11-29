# 🟢 LazyDot

![Rust](https://img.shields.io/badge/Rust-1.88+-orange.svg?style=for-the-badge&logo=rust&logoColor=white)
![Ratatui](https://img.shields.io/badge/Ratatui-0.30-5f87ff.svg?style=for-the-badge)
[![Crates.io](https://img.shields.io/crates/v/lazydot.svg?style=for-the-badge&logo=rust)](https://crates.io/crates/lazydot)
[![CI](https://img.shields.io/github/actions/workflow/status/itxmjr/LazyDot/ci.yml?branch=main&style=for-the-badge&logo=github)](https://github.com/itxmjr/LazyDot/actions)
![License](https://img.shields.io/badge/License-MIT-green.svg?style=for-the-badge)

A lazygit-style terminal UI for your dotfiles. LazyDot finds the configs in your home directory, moves them into a git-friendly **`~/.dotfiles`** repo with one keypress, and symlinks them back. The repo uses the **GNU Stow** layout, so there is no lock-in: an existing Stow repo works on day one, and you can stop using LazyDot at any time.

[Report Bug](https://github.com/itxmjr/LazyDot/issues/new?template=bug_report.yml) · [Request Feature](https://github.com/itxmjr/LazyDot/issues/new?template=feature_request.yml) · [Discussions](https://github.com/itxmjr/LazyDot/discussions)

## ✨ Features

- **Knows your apps**: a built-in list of about 50 apps (shells, terminals, editors, window managers, git, tmux…) groups each app's files into one package, e.g. `.zshrc`, `.zshenv` and `~/.config/zsh` become `zsh`. Other `~/.config` folders are listed too, while browser profiles, caches and credential stores are hidden.
- **Real link status**: every file shows as linked, not linked, conflict, untracked or managed by another tool. Status is read from the filesystem, never guessed.
- **Adopt / Stow / Unstow / Restore**: move configs into the repo, link them on a new machine, remove links, or move everything back out.
- **Preview before change**: every action shows the exact moves and links it will make and waits for `y`.
- **Never destroys data**: files in the way are moved to a timestamped backup folder. A failed step rolls back the steps before it. Links owned by other tools (Nix, home-manager) are left alone.
- **GNU Stow compatible**: same `<repo>/<package>/<path from $HOME>` layout, and understands the relative links Stow creates.
- **Scriptable CLI**: `status`, `adopt`, `stow`, `unstow`, `restore`, all with `--dry-run`.

## 🛠️ Tech Stack

- [Rust](https://www.rust-lang.org/): single static binary, no runtime.
- [Ratatui](https://ratatui.rs/) + [crossterm](https://github.com/crossterm-rs/crossterm): terminal UI.
- [clap](https://github.com/clap-rs/clap): command-line parsing.

## 📦 Installation

Prerequisites: Linux or macOS, and Rust 1.88+ if you build from source.

1. Install from crates.io:

   ```bash
   cargo install lazydot
   ```

2. Or build from source:

   ```bash
   git clone https://github.com/itxmjr/LazyDot.git
   cd LazyDot
   cargo install --path .
   ```

3. Optional: enable shell completions:

   ```bash
   # zsh (any directory on your $fpath)
   lazydot completions zsh > ~/.zfunc/_lazydot
   # bash
   lazydot completions bash > ~/.local/share/bash-completion/completions/lazydot
   # fish
   lazydot completions fish > ~/.config/fish/completions/lazydot.fish
   ```

## 🎮 Usage

1. Open the TUI:

   ```bash
   lazydot
   ```

2. Pick a config in the **Packages** pane (`+` means untracked) and press `a` to adopt it. Check the plan and press `y`.
3. On a new machine, clone your dotfiles repo to `~/.dotfiles`, run `lazydot`, select a package and press `s` to stow it. Or link everything at once:

   ```bash
   lazydot stow --all
   ```

4. Try anything safely first with `--dry-run`:

   ```bash
   lazydot --dry-run adopt nvim zshrc
   lazydot status
   ```

### Keybindings

Press `?` inside LazyDot for the same list. The mouse works too: the wheel scrolls and a click selects (run with `--no-mouse` to keep your terminal's own text selection; most terminals also allow selection while holding `Shift`).

| Key | Action |
|---|---|
| `q` / `Ctrl-c` | Quit |
| `?` | Show keybindings |
| `r` | Rescan disk |
| `1` | Focus the packages pane |
| `2` | Focus the files pane |
| `Tab` / `h` / `l` / `←` / `→` | Switch pane |
| `/` | Filter packages (fuzzy) |
| `Esc` | Clear the filter, close popup or cancel |
| `j` / `↓` | Move down |
| `k` / `↑` | Move up |
| `g` / `Home` | Jump to top |
| `G` / `End` | Jump to bottom |
| `J` / `PgDn` | Scroll preview down |
| `K` / `PgUp` | Scroll preview up |
| `Ctrl-d` | Scroll preview half a page down |
| `Ctrl-u` | Scroll preview half a page up |
| `a` | Adopt: move into the repo and symlink back |
| `s` | Stow: link repo files into $HOME (conflicts are backed up) |
| `S` | Stow every package in the repo |
| `u` / `D` | Unstow: remove links (repo untouched) |
| `R` | Restore: move files back out of the repo |



### Status icons

`✓` stowed · `◐` partially stowed · `○` unstowed · `!` conflict · `+` untracked · `?` untracked, not a known app

## ⚙️ Configuration

LazyDot works without a config file. To customize it, create one:

```bash
lazydot config init   # writes a commented starter file
lazydot config path   # shows where it lives
```

The file lives at `$XDG_CONFIG_HOME/lazydot/config.toml` (usually `~/.config/lazydot/config.toml`, on Linux and macOS):

```toml
repo = "~/.dotfiles"                          # where your dotfiles repo lives
ignore = ["~/.config/discord", "**/Cache/**"] # hide from discovery (globs)
scan = ["~/.ssh/config", "~/.local/bin"]      # extra paths to offer for adoption

[stow]
folding = true   # link whole folders when possible; false = link files one by one

[ui]
mouse = true
show_unknown = true   # also list folders that aren't known apps
```

| Setting | Default | Description |
|---|---|---|
| `repo` / `--repo` / `LAZYDOT_REPO` | `~/.dotfiles` | Location of your dotfiles repo (flag and env var win over the file) |
| `ignore` | `[]` | Paths hidden from discovery. `~/...` and `/...` are absolute, anything else is relative to your home folder |
| `scan` | `[]` | Extra files or folders inside your home folder to offer for adoption |
| `stow.folding` | `true` | GNU Stow tree folding. Shared folders like `~/.config` and `~/.local/bin` are never folded |
| `ui.mouse` / `--no-mouse` | `true` | Mouse support in the TUI |
| `ui.show_unknown` | `true` | Also list `~/.config` folders and `~/.*rc` files that aren't [known apps](data/apps.toml) |
| `--config` / `LAZYDOT_CONFIG` | | Use a different config file |
| `--dry-run` | off | Show plans without changing files |
| Backups | `$XDG_STATE_HOME/lazydot/backups/<timestamp>/` | Where files that were in the way are moved |

Unknown keys are reported as errors, so a typo never silently does nothing.

## 📂 Project Structure

```text
data/
└── apps.toml        # Known apps + ignored folders (easy to contribute to)
src/
├── main.rs          # Binary entry point
├── lib.rs           # Library root
├── cli.rs           # clap CLI and subcommands
├── config.rs        # Config file, paths, precedence
├── core/            # Filesystem logic, no UI code
│   ├── model.rs     # Package / Entry / status types
│   ├── apps.rs      # Loads the known-apps catalog
│   ├── scan.rs      # Repo walk (Stow-style) + $HOME discovery
│   ├── ops.rs       # adopt / stow / unstow / restore → Plan
│   ├── plan.rs      # Plan execution with rollback
│   └── fs_ops.rs    # Safe move, backups, timestamps
└── tui/             # Ratatui front end
    ├── app.rs       # State machine (testable, no I/O)
    ├── keymap.rs    # Every keybinding (help + README are generated from it)
    ├── ui.rs        # Rendering
    └── theme.rs     # Colors
tests/
└── safety.rs        # End-to-end tests against a fake $HOME
```

## 🤝 Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and issues labeled [`good first issue`](https://github.com/itxmjr/LazyDot/labels/good%20first%20issue).

1. Fork the repository.
2. Create your feature branch (`git checkout -b feature/AmazingFeature`).
3. Commit your changes (`git commit -m 'Add some AmazingFeature'`).
4. Push to the branch (`git push origin feature/AmazingFeature`).
5. Open a Pull Request.

## 📜 License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

---

## 🌐 Connect

<div align="center">

<a href="https://mjawad.tech"><img src="https://img.shields.io/badge/M%20Jawad-Portfolio-39ff14?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=000000" alt="Portfolio" /></a>
<a href="https://linkedin.com/in/itxmjr"><img src="https://img.shields.io/badge/LinkedIn-0A66C2?style=for-the-badge&logo=linkedin&logoColor=white" alt="LinkedIn" /></a>
<a href="https://github.com/itxmjr"><img src="https://img.shields.io/badge/GitHub-181717?style=for-the-badge&logo=github&logoColor=white" alt="GitHub" /></a>
<a href="https://youtube.com/@aibymjr"><img src="https://img.shields.io/badge/YouTube-FF0000?style=for-the-badge&logo=youtube&logoColor=white" alt="YouTube" /></a>
<a href="https://www.fiverr.com/aibymjr"><img src="https://img.shields.io/badge/Fiverr-1DBF73?style=for-the-badge&logo=fiverr&logoColor=white" alt="Fiverr" /></a>
<a href="https://www.upwork.com/freelancers/~011c75cbed1d1a6c4b"><img src="https://img.shields.io/badge/Upwork-14A800?style=for-the-badge&logo=upwork&logoColor=white" alt="Upwork" /></a>

<sub>Built with ❤️ by M Jawad ur Rehman.</sub>

</div>
