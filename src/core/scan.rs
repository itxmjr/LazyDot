//! Build the package list from the dotfiles repo (tracked packages) and
//! from well-known locations in $HOME (untracked candidates).
//!
//! The repo layout is GNU Stow compatible:
//! `<repo>/<package>/<path relative to $HOME>`, e.g. `~/.dotfiles/nvim/.config/nvim/init.lua`.

use crate::config::Config;
use crate::core::model::{Entry, EntryState, Occupant, Package};
use crate::core::{apps, fs_ops};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Folders under $HOME shared by many apps. They are never "folded" into a
/// single symlink: if one is missing it is created as a real directory and
/// the package's contents are linked inside it. Without this, stowing one
/// package on a fresh machine would turn all of ~/.config into a link into
/// that package.
const SHARED_CONTAINERS: &[&str] = &[
    ".cache",
    ".config",
    ".local",
    ".local/bin",
    ".local/share",
    ".local/state",
    "Library",
    "Library/Application Support",
    "Library/Preferences",
];

/// Repo entries that are never treated as package contents (Stow ignores these too).
const IGNORED_REPO_NAMES: &[&str] = &[".git", ".stow-local-ignore", ".DS_Store"];

pub fn scan(config: &Config) -> Vec<Package> {
    let mut packages = scan_repo(config);

    let claimed: HashSet<PathBuf> = packages
        .iter()
        .flat_map(|p| p.entries.iter().map(|e| e.target.clone()))
        .collect();
    // An entry is claimed if it is a tracked target, lives inside one, or
    // contains one (e.g. a real ~/.config/nvim dir holding a linked init.lua).
    let is_claimed = |target: &Path| {
        claimed
            .iter()
            .any(|c| target.starts_with(c) || c.starts_with(target))
    };

    // Filter per entry, not per package: a v0.2 repo with a `zshrc` package
    // still leaves ~/.zshenv offered under the known `zsh` app.
    for mut pkg in discover(config) {
        pkg.entries.retain(|e| !is_claimed(&e.target));
        if !pkg.entries.is_empty() {
            packages.push(pkg);
        }
    }

    // Tracked first, then known apps, then everything else; alphabetical.
    packages.sort_by(|a, b| {
        b.tracked
            .cmp(&a.tracked)
            .then_with(|| b.known.is_some().cmp(&a.known.is_some()))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    packages
}

/// Packages that exist in the dotfiles repo, with real link status.
pub fn scan_repo(config: &Config) -> Vec<Package> {
    let Ok(read) = fs::read_dir(&config.dotfiles_repo) else {
        return Vec::new();
    };
    let catalog = apps::catalog();
    let mut packages: Vec<Package> = read
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| {
            let mut entries = Vec::new();
            let home = &config.home_dir;
            collect_units(&e.path(), home, home, config.folding, &mut entries);
            let name = e.file_name().to_string_lossy().into_owned();
            Package {
                known: catalog.get(&name),
                name,
                tracked: true,
                entries,
            }
        })
        .collect();
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// Walk a package directory like Stow does: descend while the matching home
/// path is a real directory; otherwise the node is a single link unit
/// (a file, or a whole "folded" directory).
fn collect_units(src_dir: &Path, target_dir: &Path, home: &Path, fold: bool, out: &mut Vec<Entry>) {
    let Ok(read) = fs::read_dir(src_dir) else {
        return;
    };
    let mut children: Vec<_> = read.flatten().collect();
    children.sort_by_key(|e| e.file_name());

    for child in children {
        let name = child.file_name();
        if IGNORED_REPO_NAMES.iter().any(|n| name == **n) {
            continue;
        }
        let source = child.path();
        let target = target_dir.join(&name);

        let source_is_real_dir = fs::symlink_metadata(&source)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        let target_is_real_dir = fs::symlink_metadata(&target)
            .map(|m| m.is_dir())
            .unwrap_or(false);

        // A missing folder is linked as a whole ("folded") unless folding is
        // off or it's a shared container like ~/.config.
        let unfold_missing =
            !fs_ops::exists_no_follow(&target) && (!fold || is_shared_container(&target, home));

        if source_is_real_dir && (target_is_real_dir || unfold_missing) {
            collect_units(&source, &target, home, fold, out);
        } else {
            let state = classify(&source, &target);
            out.push(Entry {
                target,
                source: Some(source),
                state,
            });
        }
    }
}

/// A package name for an arbitrary path in $HOME: skip shared containers,
/// then use the first remaining component without its leading dot.
/// `~/.ssh/config` → `ssh`, `~/.local/bin` → `bin`, `~/.config/foo/x` → `foo`.
fn package_name_for(path: &Path, home: &Path) -> String {
    let rel = path.strip_prefix(home).unwrap_or(path);
    let container = SHARED_CONTAINERS
        .iter()
        .map(Path::new)
        .filter(|c| rel.starts_with(c) && rel != *c)
        .max_by_key(|c| c.components().count());
    let rest = container.map_or(rel, |c| rel.strip_prefix(c).unwrap_or(rel));
    let first = rest
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = first.trim_start_matches('.');
    if name.is_empty() {
        rel.file_name()
            .map(|n| n.to_string_lossy().trim_start_matches('.').to_string())
            .unwrap_or_else(|| "home".into())
    } else {
        name.to_string()
    }
}

fn is_shared_container(target: &Path, home: &Path) -> bool {
    target
        .strip_prefix(home)
        .is_ok_and(|rel| SHARED_CONTAINERS.iter().any(|c| rel == Path::new(c)))
}

/// Determine the state of one repo file versus its home location.
pub fn classify(source: &Path, target: &Path) -> EntryState {
    let Ok(meta) = fs::symlink_metadata(target) else {
        return EntryState::NotLinked;
    };
    if meta.file_type().is_symlink() {
        return match fs_ops::resolve_link(target) {
            Ok(dest) if fs_ops::same_path(&dest, source) => EntryState::Linked,
            Ok(_) | Err(_) => {
                EntryState::Conflict(Occupant::Symlink(fs::read_link(target).unwrap_or_default()))
            }
        };
    }
    if meta.is_dir() {
        EntryState::Conflict(Occupant::Directory)
    } else {
        EntryState::Conflict(Occupant::File)
    }
}

/// Untracked config candidates in $HOME:
/// 1. known apps from `data/apps.toml` (one package per app, several entries),
/// 2. other `~/.config/*` folders and `~/.*rc` files (if `ui.show_unknown`),
/// 3. extra paths from the config file's `scan` list.
pub fn discover(config: &Config) -> Vec<Package> {
    let home = &config.home_dir;
    let catalog = apps::catalog();
    let mut packages: Vec<Package> = Vec::new();

    // Every known location, present or not, so generic discovery never
    // offers the same thing twice (e.g. ~/.config/Code around VS Code's
    // settings.json, or ~/.config/emacs around init.el).
    let mut known_paths: Vec<PathBuf> = Vec::new();
    for app in &catalog.apps {
        let mut entries = Vec::new();
        for loc in app.locations() {
            let target = config.expand(loc);
            known_paths.push(target.clone());
            if fs_ops::exists_no_follow(&target) {
                entries.push(candidate(target));
            }
        }
        if !entries.is_empty() {
            packages.push(Package {
                name: app.name.clone(),
                tracked: false,
                known: Some(app),
                entries,
            });
        }
    }
    let covered = |p: &Path| {
        known_paths
            .iter()
            .any(|k| k == p || k.starts_with(p) || p.starts_with(k))
    };

    let mut generic: Vec<(String, PathBuf)> = Vec::new();
    if config.show_unknown {
        if let Ok(read) = fs::read_dir(home.join(".config")) {
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                if path.is_dir() && !catalog.is_ignored_config_dir(&name) && !covered(&path) {
                    generic.push((name, path));
                }
            }
        }
        if let Ok(read) = fs::read_dir(home) {
            for entry in read.flatten() {
                let file_name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                let is_rc = file_name.starts_with('.') && file_name.ends_with("rc");
                if is_rc && path.is_file() && !covered(&path) {
                    generic.push((file_name.trim_start_matches('.').to_string(), path));
                }
            }
        }
    }
    for path in &config.extra_scan {
        if fs_ops::exists_no_follow(path) {
            generic.push((package_name_for(path, home), path.clone()));
        }
    }

    for (name, target) in generic {
        let already = packages
            .iter()
            .any(|p| p.entries.iter().any(|e| e.target == target));
        if already {
            continue;
        }
        // Same name as an existing candidate (e.g. ~/.config/vim next to the
        // known `vim` app): add to it instead of showing two rows.
        match packages.iter_mut().find(|p| p.name == name) {
            Some(pkg) => pkg.entries.push(candidate(target)),
            None => packages.push(Package {
                name,
                tracked: false,
                known: None,
                entries: vec![candidate(target)],
            }),
        }
    }

    for pkg in &mut packages {
        pkg.entries.retain(|e| {
            !config.is_ignored(&e.target)
                && !fs_ops::is_within(&e.target, &config.dotfiles_repo)
                && !fs_ops::is_within(&config.dotfiles_repo, &e.target)
                && !fs_ops::is_within(&e.target, &config.backup_dir)
        });
    }
    packages.retain(|p| !p.entries.is_empty());
    packages
}

fn candidate(target: PathBuf) -> Entry {
    let state = if fs_ops::is_symlink(&target) {
        EntryState::ForeignLink(fs::read_link(&target).unwrap_or_default())
    } else {
        EntryState::Untracked
    };
    Entry {
        target,
        source: None,
        state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names_for_extra_paths() {
        let h = Path::new("/h");
        assert_eq!(package_name_for(Path::new("/h/.ssh/config"), h), "ssh");
        assert_eq!(package_name_for(Path::new("/h/.local/bin"), h), "bin");
        assert_eq!(
            package_name_for(Path::new("/h/.local/bin/hello"), h),
            "hello"
        );
        assert_eq!(
            package_name_for(Path::new("/h/.config/foo/x.toml"), h),
            "foo"
        );
        assert_eq!(package_name_for(Path::new("/h/.vimrc"), h), "vimrc");
    }
}
