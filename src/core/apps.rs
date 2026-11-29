//! The built-in catalog of known apps (`data/apps.toml`).

use serde::Deserialize;
use std::sync::OnceLock;

const APPS_TOML: &str = include_str!("../../data/apps.toml");

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppInfo {
    pub name: String,
    pub display: String,
    pub paths: Vec<String>,
    #[serde(default)]
    pub macos: Vec<String>,
    #[serde(default = "yes")]
    pub fold: bool,
}

fn yes() -> bool {
    true
}

impl AppInfo {
    /// Config locations for the current OS, as `~/...` strings.
    pub fn locations(&self) -> impl Iterator<Item = &str> {
        let mac: &[String] = if cfg!(target_os = "macos") {
            &self.macos
        } else {
            &[]
        };
        self.paths.iter().chain(mac).map(String::as_str)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[serde(rename = "app")]
    pub apps: Vec<AppInfo>,
    pub ignore: IgnoreSection,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IgnoreSection {
    pub config_dirs: Vec<String>,
}

impl Catalog {
    pub fn get(&self, name: &str) -> Option<&AppInfo> {
        self.apps.iter().find(|a| a.name == name)
    }

    pub fn is_ignored_config_dir(&self, name: &str) -> bool {
        self.ignore.config_dirs.iter().any(|d| d == name)
    }
}

/// The parsed catalog. Parsing is checked by tests, so a bad data file
/// fails CI rather than panicking at runtime.
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| toml::from_str(APPS_TOML).expect("data/apps.toml is valid (see tests)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_parses() {
        let c: Catalog = toml::from_str(APPS_TOML).unwrap();
        assert!(c.apps.len() >= 35, "only {} apps", c.apps.len());
    }

    #[test]
    fn names_are_unique_sorted_and_lowercase() {
        let c = catalog();
        let names: Vec<&str> = c.apps.iter().map(|a| a.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "keep [[app]] entries sorted by name");
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
        for n in names {
            assert!(
                n.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{n}: use lowercase letters, digits and '-'"
            );
        }
    }

    #[test]
    fn paths_are_home_relative_unique_and_not_nested() {
        let c = catalog();
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for app in &c.apps {
            assert!(!app.paths.is_empty(), "{} has no paths", app.name);
            for p in app.paths.iter().chain(&app.macos) {
                assert!(p.starts_with("~/"), "{}: {p} must start with ~/", app.name);
                assert!(!p.ends_with('/'), "{}: {p} has a trailing /", app.name);
                for (other, q) in &seen {
                    let nested = p == q
                        || p.starts_with(&format!("{q}/"))
                        || q.starts_with(&format!("{p}/"));
                    assert!(!nested, "{} {p} overlaps {other} {q}", app.name);
                }
                seen.push((&app.name, p));
            }
        }
    }

    #[test]
    fn ignore_list_is_sorted_and_unique() {
        let dirs = &catalog().ignore.config_dirs;
        let mut sorted = dirs.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(
            dirs, &sorted,
            "keep [ignore] config_dirs sorted, without duplicates"
        );
    }
}
