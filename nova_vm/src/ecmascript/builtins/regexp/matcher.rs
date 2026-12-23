use std::sync::{Arc, OnceLock, Weak};

use hashbrown::HashTable;
use oxc_ast::ast::RegExpFlags;
use regress::{Error, Match, Regex};
use wtf8::{Wtf8, Wtf8Buf};

use crate::ecmascript::CodeUnits;

const COMPILED_FLAGS: RegExpFlags = RegExpFlags::I
    .union(RegExpFlags::M)
    .union(RegExpFlags::S)
    .union(RegExpFlags::U)
    .union(RegExpFlags::V);

#[derive(Debug)]
pub(crate) struct Matcher {
    source: Wtf8Buf,
    flags: RegExpFlags,
    search: Regex,
    at_index: OnceLock<Option<Regex>>,
}

impl Matcher {
    fn new(source: &Wtf8, flags: RegExpFlags) -> Result<Self, Error> {
        let search = compile(characters(source, flags), flags)?;
        let mut owned = Wtf8Buf::with_capacity(source.len());
        owned.push_wtf8(source);
        Ok(Self {
            source: owned,
            flags,
            search,
            at_index: OnceLock::new(),
        })
    }

    pub(crate) fn find(&self, text: CodeUnits<'_>, from: usize, sticky: bool) -> Option<Match> {
        if !sticky {
            return self.run(&self.search, text, from);
        }
        let Some(at_index) = self.at_index() else {
            return self
                .run(&self.search, text, from)
                .filter(|found| found.start() == from);
        };
        let mut found = self.run(at_index, text, from)?;
        match found.captures.pop() {
            Some(None) => Some(found),
            _ => None,
        }
    }

    fn run(&self, regex: &Regex, text: CodeUnits<'_>, from: usize) -> Option<Match> {
        match text {
            CodeUnits::Ascii(text) => regex.find_from_ascii(text, from).next(),
            CodeUnits::Utf16(units) if is_full_unicode(self.flags) => {
                regex.find_from_utf16(units, from).next()
            }
            CodeUnits::Utf16(units) => regex.find_from_ucs2(units, from).next(),
        }
    }

    fn at_index(&self) -> Option<&Regex> {
        self.at_index
            .get_or_init(|| {
                let source = characters(&self.source, self.flags);
                if !is_full_unicode(self.flags) && has_decimal_escape(&source) {
                    return None;
                }
                let mut wrapped = Vec::with_capacity(source.len() + 7);
                wrapped.extend("(?:".bytes().map(u32::from));
                wrapped.extend(source);
                wrapped.extend(")|()".bytes().map(u32::from));
                compile(wrapped, self.flags).ok()
            })
            .as_ref()
    }
}

fn is_full_unicode(flags: RegExpFlags) -> bool {
    flags.intersects(RegExpFlags::U.union(RegExpFlags::V))
}

fn characters(source: &Wtf8, flags: RegExpFlags) -> Vec<u32> {
    if is_full_unicode(flags) {
        source.code_points().map(|c| c.to_u32()).collect()
    } else {
        source.to_ill_formed_utf16().map(u32::from).collect()
    }
}

fn has_decimal_escape(source: &[u32]) -> bool {
    source
        .windows(2)
        .any(|pair| pair[0] == u32::from('\\') && (0x31..=0x39).contains(&pair[1]))
}

fn compile(source: Vec<u32>, flags: RegExpFlags) -> Result<Regex, Error> {
    let mut names = String::with_capacity(5);
    for (flag, name) in [
        (RegExpFlags::I, 'i'),
        (RegExpFlags::M, 'm'),
        (RegExpFlags::S, 's'),
        (RegExpFlags::U, 'u'),
        (RegExpFlags::V, 'v'),
    ] {
        if flags.contains(flag) {
            names.push(name);
        }
    }
    Regex::from_unicode(source.into_iter(), names.as_str())
}

#[derive(Debug, Clone)]
pub(crate) struct Matchers {
    table: HashTable<(u64, Weak<Matcher>)>,
    hasher: ahash::RandomState,
}

impl Matchers {
    const CAPACITY: usize = 512;

    pub(crate) fn new() -> Self {
        Self {
            table: HashTable::new(),
            hasher: ahash::RandomState::new(),
        }
    }

    pub(crate) fn get(&mut self, source: &Wtf8, flags: RegExpFlags) -> Result<Arc<Matcher>, Error> {
        let flags = flags & COMPILED_FLAGS;
        let hash = self.hasher.hash_one((source, flags.bits()));
        let mut known = None;
        self.table.find(hash, |(_, matcher)| {
            known = matcher
                .upgrade()
                .filter(|matcher| matcher.flags == flags && *matcher.source == *source);
            known.is_some()
        });
        if let Some(matcher) = known {
            return Ok(matcher);
        }
        let matcher = Arc::new(Matcher::new(source, flags)?);
        if self.table.len() >= Self::CAPACITY {
            self.table.clear();
        }
        self.table
            .insert_unique(hash, (hash, Arc::downgrade(&matcher)), |(hash, _)| *hash);
        Ok(matcher)
    }

    pub(crate) fn drop_unused(&mut self) {
        self.table.retain(|(_, matcher)| matcher.strong_count() > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATTERNS: [(&str, &str); 34] = [
        ("a", ""),
        ("", ""),
        ("b|ab", ""),
        ("(a)|(b)", ""),
        ("(a*)b", ""),
        ("(?:a|ab)(?:c|bcd)(d*)", ""),
        ("^b", "m"),
        ("a$", "m"),
        ("\\bb", ""),
        ("\\Bb", ""),
        ("(?<=a)b", ""),
        ("(?<!a)b", ""),
        ("a(?=b)", ""),
        ("a(?!b)", ""),
        ("(a)\\1", ""),
        ("(?<x>a)\\k<x>", ""),
        ("(?<x>a)|(?<y>b)", "u"),
        ("\\u017f", "iu"),
        ("\\u212a", "iu"),
        ("\\u017f", "i"),
        ("\\u212a", "i"),
        ("[\\u017f\\u212a]", "iu"),
        ("[^\\u017f]", "iu"),
        ("\\w+", "iu"),
        ("\\W", "iu"),
        ("[a-z]+", "i"),
        ("[^a-z]", "i"),
        ("(s)\\1", "iu"),
        (".", "s"),
        (".+", ""),
        ("[\\s\\S]{2,3}?", ""),
        ("\\p{Lu}", "u"),
        ("\\p{Lu}", "iv"),
        ("[[a-z]--[b]]", "v"),
    ];

    const TEXTS: [&str; 12] = [
        "", "a", "b", "ab", "aab\nb", "abcd", "xaabb", "sSkK", "ss kk SS", "A B\nab", "bbba",
        "\r\n",
    ];

    fn matcher(source: &str, names: &str) -> Matcher {
        let flags = names.chars().fold(RegExpFlags::empty(), |flags, name| {
            flags
                | match name {
                    'i' => RegExpFlags::I,
                    'm' => RegExpFlags::M,
                    's' => RegExpFlags::S,
                    'u' => RegExpFlags::U,
                    _ => RegExpFlags::V,
                }
        });
        Matcher::new(Wtf8::from_str(source), flags).unwrap()
    }

    fn summary(
        found: Option<Match>,
    ) -> Option<(std::ops::Range<usize>, Vec<Option<std::ops::Range<usize>>>)> {
        found.map(|found| (found.range(), found.captures))
    }

    #[test]
    fn ascii_text_matches_as_its_code_units_do() {
        for (source, names) in PATTERNS {
            let matcher = matcher(source, names);
            for text in TEXTS {
                let units: Vec<u16> = text.encode_utf16().collect();
                for from in 0..=text.len() {
                    for sticky in [false, true] {
                        let ascii = matcher.find(CodeUnits::Ascii(text), from, sticky);
                        let utf16 = matcher.find(CodeUnits::Utf16(&units), from, sticky);
                        assert_eq!(
                            summary(ascii),
                            summary(utf16),
                            "/{source}/{names} in {text:?} from {from}, sticky {sticky}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_sticky_match_is_the_match_that_starts_at_the_index() {
        for (source, names) in PATTERNS {
            let matcher = matcher(source, names);
            for text in TEXTS {
                for from in 0..=text.len() {
                    let text = CodeUnits::Ascii(text);
                    let expected = matcher
                        .find(text, from, false)
                        .filter(|found| found.start() == from);
                    assert_eq!(
                        summary(matcher.find(text, from, true)),
                        summary(expected),
                        "/{source}/{names} in {text:?} from {from}"
                    );
                }
            }
        }
    }

    #[test]
    fn matchers_are_shared_until_nothing_uses_them() {
        let mut matchers = Matchers::new();
        let source = Wtf8::from_str("a+");
        let first = matchers
            .get(source, RegExpFlags::I | RegExpFlags::G)
            .unwrap();
        let second = matchers
            .get(source, RegExpFlags::I | RegExpFlags::Y)
            .unwrap();
        let other = matchers.get(source, RegExpFlags::empty()).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&first, &other));
        drop(other);
        matchers.drop_unused();
        assert_eq!(matchers.table.len(), 1);
        let mut copy = matchers.clone();
        assert!(Arc::ptr_eq(
            &first,
            &copy.get(source, RegExpFlags::I).unwrap()
        ));
        drop((first, second));
        for matchers in [&mut matchers, &mut copy] {
            matchers.drop_unused();
            assert!(matchers.table.is_empty());
        }
    }
}
