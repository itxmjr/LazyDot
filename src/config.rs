//! Runtime configuration.
//!
//! Sources, highest priority first:
//! 1. CLI flags (`--repo`, `--no-mouse`) and `$LAZYDOT_REPO`
//! 2. The config file (`$XDG_CONFIG_HOME/lazydot/config.toml`, else
//!    `~/.config/lazydot/config.toml`, on Linux and macOS alike)
//! 3. Built-in defaults

use anyhow::{bail, Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

/// A commented starter config, written by `lazydot config init`.
pub const TEMPLATE: &str = r#"# LazyDot configuration
# Docs: https://github.com/itxmjr/LazyDot#%EF%B8%8F-configuration

# Where your dotfiles repo lives. `--repo` and $LAZYDOT_REPO take priority.
# repo = "~/.dotfiles"

# Paths to hide from discovery. "~/..." and "/..." are absolute; anything
# else is relative to your home folder. Globs: *  **  ?  [abc]
# ignore = ["~/.config/discord", "**/Cache/**"]

# Extra files or folders (inside your home folder) to offer for adoption.
# scan = ["~/.ssh/config", "~/.local/bin"]

[stow]
# Link whole folders when nothing is in the way (GNU Stow "tree folding").
# Set to false to always create real folders and link individual files.
folding = true

[ui]
# Capture the mouse (wheel scrolls, click selects). `--no-mouse` overrides.
mouse = true
# Also list ~/.config folders and ~/.*rc files that aren't in LazyDot's
# list of known apps.
show_unknown = true
"#;

/// The config file as written by the user. Unknown keys are an error so
/// typos don't silently do nothing.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FileConfig {
    pub repo: Option<String>,
    pub ignore: Vec<String>,
    pub scan: Vec<String>,
    pub stow: StowSection,
    pub ui: UiSection,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct StowSection {
    pub folding: bool,
}

impl Default for StowSection {
    fn default() -> Self {
        Self { folding: true }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UiSection {
    pub mouse: bool,
    pub show_unknown: bool,
}

impl Default for UiSection {
    fn default() -> Self {
        Self {
            mouse: true,
            show_unknown: true,
        }
    }
}

/// Resolved runtime configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub home_dir: PathBuf,
    pub dotfiles_repo: PathBuf,
    pub backup_dir: PathBuf,
    /// Compiled `ignore` globs, matched against absolute paths.
    pub ignore: GlobSet,
    /// Extra absolute paths to offer for adoption (`scan`).
    pub extra_scan: Vec<PathBuf>,
    /// GNU Stow tree folding (`stow.folding`).
    pub folding: bool,
    /// Mouse capture in the TUI (`ui.mouse`, before `--no-mouse`).
    pub mouse: bool,
    /// List `~/.config` folders and `~/.*rc` files that aren't known apps.
    pub show_unknown: bool,
    /// The config file that was loaded, if any.
    pub config_file: Option<PathBuf>,
    /// Non-fatal problems found while loading (shown in the log pane).
    pub warnings: Vec<String>,
}

impl Config {
    /// Build a config from explicit paths with default settings
    /// (used by tests and embedders).
    pub fn new(home_dir: PathBuf, dotfiles_repo: PathBuf, backup_dir: PathBuf) -> Self {
        Self {
            home_dir,
            dotfiles_repo,
            backup_dir,
            ignore: GlobSet::empty(),
            extra_scan: Vec::new(),
            folding: true,
            mouse: true,
            show_unknown: true,
            config_file: None,
            warnings: Vec::new(),
        }
    }

    /// Apply a parsed config file on top of this config.
    pub fn with_file(mut self, file: &FileConfig) -> Result<Self> {
        if let Some(repo) = &file.repo {
            self.dotfiles_repo = self.expand(repo);
        }
        self.ignore = self.compile_ignore(&file.ignore)?;
        self.extra_scan.clear();
        for raw in &file.scan {
            let path = self.expand(raw);
            if path.starts_with(&self.home_dir) {
                self.extra_scan.push(path);
            } else {
                self.warnings.push(format!(
                    "config: scan path {raw} is outside your home folder; ignored"
                ));
            }
        }
        self.folding = file.stow.folding;
        self.mouse = file.ui.mouse;
        self.show_unknown = file.ui.show_unknown;
        Ok(self)
    }

    /// Resolve the config for the current user.
    ///
    /// `repo_override` comes from `--repo` / `$LAZYDOT_REPO`;
    /// `config_override` from `--config` / `$LAZYDOT_CONFIG`.
    pub fn load(repo_override: Option<PathBuf>, config_override: Option<PathBuf>) -> Result<Self> {
        let home_dir =
            dirs::home_dir().context("could not determine your home directory (is $HOME set?)")?;
        let backup_dir = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| home_dir.join(".local").join("state"))
            .join("lazydot")
            .join("backups");
        let mut config = Self::new(home_dir.clone(), home_dir.join(".dotfiles"), backup_dir);

        let (path, explicit) = match config_override {
            Some(p) => (absolutize(&p)?, true),
            None => (default_config_path(&home_dir), false),
        };
        match fs::read_to_string(&path) {
            Ok(text) => {
                let file = parse(&text).with_context(|| format!("in {}", path.display()))?;
                config = config.with_file(&file)?;
                config.config_file = Some(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !explicit => {}
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        }

        if let Some(repo) = repo_override {
            config.dotfiles_repo = absolutize(&config.expand_path(&repo))?;
        }
        Ok(config)
    }

    /// Render a path relative to `$HOME` as `~/...` for display.
    pub fn display_path(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home_dir) {
            Ok(rel) if rel.as_os_str().is_empty() => "~".to_string(),
            Ok(rel) => format!("~/{}", rel.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// Should discovery hide this path?
    pub fn is_ignored(&self, path: &Path) -> bool {
        self.ignore.is_match(path)
    }

    /// Expand `~` and make a config-file path absolute. Relative paths are
    /// taken relative to the home folder.
    pub fn expand(&self, raw: &str) -> PathBuf {
        if raw == "~" {
            self.home_dir.clone()
        } else if let Some(rest) = raw.strip_prefix("~/") {
            self.home_dir.join(rest)
        } else if Path::new(raw).is_absolute() {
            PathBuf::from(raw)
        } else {
            self.home_dir.join(raw)
        }
    }

    /// Expand a leading `~` in a CLI path (shells usually do this already).
    fn expand_path(&self, p: &Path) -> PathBuf {
        match p.strip_prefix("~") {
            Ok(rest) => self.home_dir.join(rest),
            Err(_) => p.to_path_buf(),
        }
    }

    fn compile_ignore(&self, patterns: &[String]) -> Result<GlobSet> {
        let mut builder = GlobSetBuilder::new();
        for raw in patterns {
            let pattern = if raw.starts_with("**") {
                format!("{}/{raw}", self.home_dir.display())
            } else {
                self.expand(raw).display().to_string()
            };
            let glob = Glob::new(&pattern)
                .with_context(|| format!("config: invalid ignore pattern {raw:?}"))?;
            builder.add(glob);
        }
        Ok(builder.build()?)
    }
}

/// Parse config file text.
pub fn parse(text: &str) -> Result<FileConfig> {
    toml::from_str(text).map_err(|e| anyhow::anyhow!("invalid config: {e}"))
}

/// `$XDG_CONFIG_HOME/lazydot/config.toml`, else `~/.config/lazydot/config.toml`.
pub fn default_config_path(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("lazydot")
        .join("config.toml")
}

/// Write [`TEMPLATE`] to `path`. Never overwrites an existing file.
pub fn write_template(path: &Path) -> Result<()> {
    if path.exists() {
        bail!("{} already exists; not overwriting it", path.display());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, TEMPLATE.as_bytes()))
        .with_context(|| format!("writing {}", path.display()))
}

fn absolutize(p: &Path) -> Result<PathBuf> {
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Config {
        Config::new("/h".into(), "/h/.dotfiles".into(), "/b".into())
    }

    #[test]
    fn display_path_shortens_home() {
        let c = base();
        assert_eq!(c.display_path(Path::new("/h/.bashrc")), "~/.bashrc");
        assert_eq!(c.display_path(Path::new("/h")), "~");
        assert_eq!(c.display_path(Path::new("/etc/x")), "/etc/x");
    }

    #[test]
    fn template_parses_to_defaults() {
        let f = parse(TEMPLATE).unwrap();
        assert!(f.repo.is_none() && f.ignore.is_empty() && f.scan.is_empty());
        assert!(f.stow.folding && f.ui.mouse);
    }

    #[test]
    fn unknown_keys_are_rejected_with_their_name() {
        let err = parse("repo = \"x\"\nignroe = []").unwrap_err().to_string();
        assert!(err.contains("ignroe"), "{err}");
        let err = parse("[ui]\nmose = false").unwrap_err().to_string();
        assert!(err.contains("mose"), "{err}");
    }

    #[test]
    fn file_values_are_applied_and_expanded() {
        let f = parse(
            r#"
            repo = "~/dots"
            ignore = ["~/.config/discord", ".config/Slack", "**/Cache/**"]
            scan = ["~/.ssh/config", "/etc/hosts"]
            [stow]
            folding = false
            [ui]
            mouse = false
            "#,
        )
        .unwrap();
        let c = base().with_file(&f).unwrap();
        assert_eq!(c.dotfiles_repo, Path::new("/h/dots"));
        assert!(c.is_ignored(Path::new("/h/.config/discord")));
        assert!(c.is_ignored(Path::new("/h/.config/Slack")));
        assert!(c.is_ignored(Path::new("/h/.config/foo/Cache/x")));
        assert!(!c.is_ignored(Path::new("/h/.config/nvim")));
        assert_eq!(c.extra_scan, vec![PathBuf::from("/h/.ssh/config")]);
        assert_eq!(c.warnings.len(), 1, "/etc/hosts is outside home");
        assert!(!c.folding && !c.mouse);
    }

    #[test]
    fn bad_glob_is_an_error() {
        let f = parse("ignore = [\"[unclosed\"]").unwrap();
        assert!(base().with_file(&f).is_err());
    }

    #[test]
    fn write_template_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("lazydot/config.toml");
        write_template(&p).unwrap();
        fs::write(&p, "repo = \"mine\"").unwrap();
        assert!(write_template(&p).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "repo = \"mine\"");
    }
}
