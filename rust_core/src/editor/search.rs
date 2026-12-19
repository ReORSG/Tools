pub struct SearchQuery(Vec<String>);

impl SearchQuery {
    pub fn new(query: &str) -> Self {
        Self(query.split_whitespace().map(str::to_lowercase).collect())
    }

    /// WebView uses ECMAScript whitespace and the host's Unicode case mapping.
    pub fn browser(normalized: &str) -> Self {
        let words =
            normalized.split(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'));
        Self(
            words
                .filter(|word| !word.is_empty())
                .map(String::from)
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn matches_normalized(&self, text: &str) -> bool {
        self.0.iter().all(|word| text.contains(word))
    }

    pub fn matches(&self, text: &str) -> bool {
        self.is_empty() || self.matches_normalized(&text.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_preserves_ecmascript_whitespace_and_all_word_matching() {
        let query = SearchQuery::browser(" a\tb\u{feff}c ");
        assert!(query.matches_normalized("c b a"));
        assert!(!query.matches_normalized("a c"));
        assert!(!SearchQuery::browser("a\u{85}b").matches_normalized("a b"));
        assert!(SearchQuery::new("A\u{85}B").matches("b A"));
    }
}
