use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Utf32Str};

/// Scores text against one query. Every word of the query has to match.
pub struct Matcher {
    matcher: nucleo_matcher::Matcher,
    fuzzy: Pattern,
    substring: Pattern,
    buffer: Vec<char>,
}

impl Matcher {
    pub fn new(query: &str) -> Self {
        let pattern = |kind| Pattern::new(query, CaseMatching::Ignore, Normalization::Smart, kind);
        Self {
            matcher: nucleo_matcher::Matcher::new(Config::DEFAULT),
            fuzzy: pattern(AtomKind::Fuzzy),
            substring: pattern(AtomKind::Substring),
            buffer: Vec::new(),
        }
    }

    pub fn fuzzy(&mut self, text: &str) -> Option<u32> {
        self.fuzzy.score(Utf32Str::new(text, &mut self.buffer), &mut self.matcher)
    }

    pub fn substring(&mut self, text: &str) -> Option<u32> {
        self.substring.score(Utf32Str::new(text, &mut self.buffer), &mut self.matcher)
    }

    /// Matching items with their scores, best first. Ties, and everything when the query is
    /// empty, keep their order.
    pub fn rank<'a, T>(
        &mut self,
        items: &'a [T],
        score: impl Fn(&mut Self, &T) -> Option<u32>,
    ) -> Vec<(u32, &'a T)> {
        if self.fuzzy.atoms.is_empty() {
            return items.iter().map(|item| (0, item)).collect();
        }
        let mut ranked: Vec<_> =
            items.iter().filter_map(|item| Some((score(self, item)?, item))).collect();
        ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        ranked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks() {
        let items = ["LibreOffice Writer", "Firefox", "Profiler"];
        let search = |query| -> Vec<&&str> {
            let ranked = Matcher::new(query).rank(&items, |m, s| m.fuzzy(s));
            ranked.into_iter().map(|(_, item)| item).collect()
        };
        assert_eq!(search(""), [&items[0], &items[1], &items[2]]);
        assert_eq!(search("fire")[0], &"Firefox");
        assert_eq!(search("writer libre"), [&"LibreOffice Writer"]);
        assert!(search("zzz").is_empty());
    }
}
