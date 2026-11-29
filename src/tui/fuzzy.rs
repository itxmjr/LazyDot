//! Fuzzy matching for the `/` filter (smart case: lowercase queries match
//! any case, a capital letter makes the query case-sensitive).

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

pub struct Fuzzy {
    matcher: Matcher,
    pattern: Pattern,
    buf: Vec<char>,
}

impl Fuzzy {
    pub fn new(query: &str) -> Self {
        Self {
            matcher: Matcher::new(Config::DEFAULT),
            pattern: Pattern::parse(query, CaseMatching::Smart, Normalization::Smart),
            buf: Vec::new(),
        }
    }

    /// `Some(score)` if `haystack` matches. An empty query matches everything.
    pub fn score(&mut self, haystack: &str) -> Option<u32> {
        self.pattern
            .score(Utf32Str::new(haystack, &mut self.buf), &mut self.matcher)
    }

    /// Character positions in `haystack` that matched, for highlighting.
    pub fn indices(&mut self, haystack: &str) -> Vec<usize> {
        let mut idx = Vec::new();
        self.pattern.indices(
            Utf32Str::new(haystack, &mut self.buf),
            &mut self.matcher,
            &mut idx,
        );
        let mut idx: Vec<usize> = idx.into_iter().map(|i| i as usize).collect();
        idx.sort_unstable();
        idx.dedup();
        idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_subsequences_with_smart_case() {
        let mut f = Fuzzy::new("nv");
        assert!(f.score("nvim Neovim").is_some());
        assert!(f.score("kitty").is_none());
        assert!(Fuzzy::new("NEO").score("nvim Neovim").is_none());
        assert!(Fuzzy::new("").score("anything").is_some());
    }

    #[test]
    fn indices_point_at_matched_chars() {
        assert_eq!(Fuzzy::new("zh").indices("zsh"), vec![0, 2]);
    }
}
