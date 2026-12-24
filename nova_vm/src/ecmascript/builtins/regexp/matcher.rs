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
    ascii_text_as: Encoding,
    search: Regex,
    at_index: OnceLock<Option<Regex>>,
    named_groups: Vec<NamedGroup>,
}

/// A name in a pattern, with the places in the list of captures of the groups
/// that have it.
#[derive(Debug)]
pub(crate) struct NamedGroup {
    pub(crate) name: String,
    places: Vec<usize>,
}

impl NamedGroup {
    /// The place of the group with this name that took part in a match, or of
    /// the first one. No two of them take part in the same match.
    pub(crate) fn place_in(&self, found: &Match) -> usize {
        self.places
            .iter()
            .copied()
            .find(|&place| found.captures[place].is_some())
            .unwrap_or(self.places[0])
    }
}

/// An encoding in which `regress` searches a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ascii,
    Utf8,
    Utf16,
}

impl Matcher {
    fn new(source: &Wtf8, flags: RegExpFlags) -> Result<Self, Error> {
        let characters = characters(source, flags);
        let ascii_text_as = encoding_for_ascii_text(&characters);
        let named_groups = named_groups(&characters, flags.contains(RegExpFlags::V));
        let search = compile(characters, flags)?;
        let mut owned = Wtf8Buf::with_capacity(source.len());
        owned.push_wtf8(source);
        Ok(Self {
            source: owned,
            flags,
            ascii_text_as,
            search,
            at_index: OnceLock::new(),
            named_groups,
        })
    }

    /// The names of the groups in the order of the pattern.
    pub(crate) fn named_groups(&self) -> &[NamedGroup] {
        &self.named_groups
    }

    pub(crate) fn find(&self, text: CodeUnits<'_>, from: usize, sticky: bool) -> Option<Match> {
        let from = self.start_of_character(text, from);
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
            CodeUnits::Ascii(text) => match self.ascii_text_as {
                Encoding::Ascii => regex.find_from_ascii(text, from).next(),
                Encoding::Utf8 => regex.find_from(text, from).next(),
                Encoding::Utf16 => {
                    let units = text.bytes().map(u16::from).collect::<Vec<_>>();
                    self.run(regex, CodeUnits::Utf16(&units), from)
                }
            },
            CodeUnits::Utf16(units) if is_full_unicode(self.flags) => {
                regex.find_from_utf16(units, from).next()
            }
            CodeUnits::Utf16(units) => regex.find_from_ucs2(units, from).next(),
        }
    }

    /// With the flags `u` and `v`, a search from the second half of a surrogate
    /// pair starts at the pair. `regress` 0.12 must not be started inside of
    /// one: going back over the pair it leaves the text.
    fn start_of_character(&self, text: CodeUnits<'_>, index: usize) -> usize {
        match text {
            CodeUnits::Utf16(units)
                if is_full_unicode(self.flags)
                    && index > 0
                    && matches!(units.get(index), Some(0xdc00..=0xdfff))
                    && matches!(units[index - 1], 0xd800..=0xdbff) =>
            {
                index - 1
            }
            _ => index,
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
    let characters = source.code_points().map(|c| c.to_u32()).collect();
    if is_full_unicode(flags) {
        code_points(characters, flags.contains(RegExpFlags::V))
    } else {
        code_units(characters)
    }
}

/// With the flags `u` and `v`, `regress` 0.12 looks for the second half of a
/// surrogate pair behind every escaped first half, and loses its place when a
/// different escape stands there: `/\ud83d\ud83d\udc38/u`. In the classes of
/// the flag `v` it reads `\b` as a "b", refuses two different punctuation marks
/// side by side (`/[<>]/v`, only the same one twice is reserved), and forgets
/// what stands before a second character `&`: `/[a&]/v`.
fn code_points(characters: Vec<u32>, nested_classes: bool) -> Vec<u32> {
    let [
        backslash,
        bracket,
        closing_bracket,
        brace,
        b,
        u,
        caret,
        ampersand,
    ] = ['\\', '[', ']', '{', 'b', 'u', '^', '&'].map(u32::from);
    let is_reserved_twice = |character: u32| {
        char::from_u32(character).is_some_and(|character| "&!#$%*+,.:;<=>?@^`~".contains(character))
    };

    let mut points = Vec::with_capacity(characters.len());
    let mut class_depth = 0_usize;
    let mut rest = characters.as_slice();
    while let Some((&character, after)) = rest.split_first() {
        rest = after;
        if class_depth > 0 && is_reserved_twice(character) {
            let next = rest.first().copied();
            if character == ampersand && next == Some(ampersand) {
                points.push(character);
                rest = &rest[1..];
            } else if character == ampersand || next.is_some_and(is_reserved_twice) {
                points.push(backslash);
            }
        }
        points.push(character);
        if character == bracket && nested_classes {
            class_depth += 1;
            if let Some((&next, after)) = rest.split_first()
                && next == caret
            {
                points.push(caret);
                rest = after;
            }
        } else if character == closing_bracket {
            class_depth = class_depth.saturating_sub(1);
        } else if character == backslash
            && let Some((&escaped, after)) = rest.split_first()
        {
            rest = after;
            if escaped == b && class_depth > 0 {
                points.extend("x08".bytes().map(u32::from));
            } else if escaped == u
                && after.first() != Some(&brace)
                && let mut code_point @ 0xd800..=0xdbff = escaped_code_point(after)
            {
                rest = &after[4..];
                if let [first, second, third, second_half @ ..] = rest
                    && (*first, *second) == (backslash, u)
                    && *third != brace
                    && let low @ 0xdc00..=0xdfff = escaped_code_point(&rest[2..])
                {
                    code_point = 0x10000 + ((code_point - 0xd800) << 10) + (low - 0xdc00);
                    rest = &second_half[3..];
                }
                points.extend(format!("u{{{code_point:x}}}").bytes().map(u32::from));
            } else {
                points.push(escaped);
            }
        }
    }
    points
}

/// Without the flags `u` and `v` the characters of a pattern are code units:
/// `\ud83d\ude00` is two of them, and `\u{` is an escaped `u` and a brace. Only
/// the names of groups have code points. `regress` 0.12 reads code points from
/// the escapes in both cases.
fn code_units(characters: Vec<u32>) -> Vec<u32> {
    let [backslash, bracket, closing_bracket, brace, u, k] =
        ['\\', '[', ']', '{', 'u', 'k'].map(u32::from);
    let starts_name = |rest: &[u32]| {
        matches!(
            rest,
            &[open, question, less, next, ..]
                if [open, question, less] == ['(', '?', '<'].map(u32::from)
                    && !['=', '!'].map(u32::from).contains(&next)
        )
    };
    let push = |units: &mut Vec<u32>, character: u32| match char::from_u32(character) {
        Some(character) => {
            let mut pair = [0; 2];
            units.extend(
                character
                    .encode_utf16(&mut pair)
                    .iter()
                    .map(|&unit| u32::from(unit)),
            );
        }
        None => units.push(character),
    };

    let mut units = Vec::with_capacity(characters.len());
    let mut in_class = false;
    let mut in_name = false;
    let mut rest = characters.as_slice();
    while let Some((&character, after)) = rest.split_first() {
        if in_name {
            in_name = character != u32::from('>');
            units.push(character);
            rest = after;
            continue;
        }
        in_name = !in_class && starts_name(rest);
        rest = after;
        if character != backslash {
            in_class = character == bracket || in_class && character != closing_bracket;
            push(&mut units, character);
            continue;
        }
        let Some((&escaped, after)) = after.split_first() else {
            units.push(backslash);
            continue;
        };
        rest = after;
        if escaped == u && after.first() == Some(&brace) {
            units.push(u);
        } else if escaped == u
            && let surrogate @ 0xd800..=0xdfff = escaped_code_point(after)
        {
            units.push(surrogate);
            rest = &after[4..];
        } else {
            units.push(backslash);
            push(&mut units, escaped);
            in_name = !in_class && escaped == k && after.first() == Some(&u32::from('<'));
        }
    }
    units
}

/// `regress` 0.12 gives up on a repeated character that the encoding of the
/// text has no room for, instead of repeating it zero times: `/\d+\u20ac?/`
/// finds nothing in "12". An ASCII text is therefore searched in an encoding
/// that has room for all characters of the pattern.
fn encoding_for_ascii_text(pattern: &[u32]) -> Encoding {
    let mut encoding = Encoding::Ascii;
    let mut rest = pattern;
    while let Some((&first, after)) = rest.split_first() {
        rest = after;
        let mut character = first;
        if first == u32::from('\\')
            && let Some((&escaped, after)) = rest.split_first()
        {
            rest = after;
            character = if escaped == u32::from('u') {
                escaped_code_point(after)
            } else {
                escaped
            };
        }
        match character {
            0..=0xff => {}
            0xd800..=0xdfff => return Encoding::Utf16,
            _ => encoding = Encoding::Utf8,
        }
    }
    encoding
}

/// Reads the digits after `\u`.
fn escaped_code_point(digits: &[u32]) -> u32 {
    let (digits, max_length) = match digits.split_first() {
        Some((&first, rest)) if first == u32::from('{') => (rest, rest.len()),
        _ => (digits, 4),
    };
    digits
        .iter()
        .take(max_length)
        .map_while(|&digit| char::from_u32(digit)?.to_digit(16))
        .fold(0, |value: u32, digit| {
            value.saturating_mul(16).saturating_add(digit)
        })
}

/// Finds the names of the groups in a pattern. `regress` 0.12 gives them to the
/// wrong groups in a lookbehind, whose parts it matches from right to left.
fn named_groups(pattern: &[u32], nested_classes: bool) -> Vec<NamedGroup> {
    let start_of_name = ['(', '?', '<'].map(u32::from);
    if !pattern.windows(3).any(|part| part == start_of_name) {
        return Vec::new();
    }
    let characters = pattern
        .iter()
        .map(|&character| char::from_u32(character).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect::<Vec<_>>();
    let mut names: Vec<NamedGroup> = Vec::new();
    let mut groups = 0;
    let mut class_depth = 0_usize;
    let mut rest = characters.as_slice();
    while let Some((&first, mut after)) = rest.split_first() {
        match first {
            '\\' => after = after.get(1..).unwrap_or_default(),
            '[' => class_depth = if nested_classes { class_depth + 1 } else { 1 },
            ']' => class_depth = class_depth.saturating_sub(1),
            '(' if class_depth == 0 => match after {
                ['?', '<', next, ..] if !matches!(next, '=' | '!') => {
                    after = &after[2..];
                    let start = pattern.len() - after.len();
                    let length = after.iter().take_while(|&&next| next != '>').count();
                    let name = decode_name(&pattern[start..start + length]);
                    after = &after[length..];
                    match names.iter_mut().find(|known| known.name == name) {
                        Some(known) => known.places.push(groups),
                        None => names.push(NamedGroup {
                            name,
                            places: vec![groups],
                        }),
                    }
                    groups += 1;
                }
                ['?', ..] => {}
                _ => groups += 1,
            },
            _ => {}
        }
        rest = after;
    }
    names
}

/// Decodes the escapes in the name of a group.
fn decode_name(name: &[u32]) -> String {
    let mut units = Vec::with_capacity(name.len());
    let mut rest = name;
    while let Some((&first, mut after)) = rest.split_first() {
        let mut character = first;
        if first == u32::from('\\') {
            let digits = after.get(1..).unwrap_or_default();
            character = escaped_code_point(digits);
            let length = match digits.first() {
                Some(&brace) if brace == u32::from('{') => {
                    let end = u32::from('}');
                    digits.iter().take_while(|&&digit| digit != end).count() + 1
                }
                _ => 4,
            };
            after = digits.get(length..).unwrap_or_default();
        }
        match char::from_u32(character) {
            Some(character) => units.extend_from_slice(character.encode_utf16(&mut [0; 2])),
            None => units.push(character as u16),
        }
        rest = after;
    }
    String::from_utf16_lossy(&units)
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

    const PATTERNS: [(&str, &str); 53] = [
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
        ("a\u{201c}?", ""),
        ("\u{201c}?a", "i"),
        ("\u{201c}{0,2}?b", "u"),
        ("a\\u201c*b", ""),
        ("a\\u{201c}*b", "u"),
        ("a\\u{0}b", ""),
        ("[\\u{61}]b", ""),
        ("\\\\u{2}|b", ""),
        ("(?<\\u{61}>b)\\k<\\u{61}>", ""),
        ("(?<=\\u{0}?)b", ""),
        ("a\u{1f600}?", ""),
        ("a\u{1f600}*", "u"),
        ("a\\ud83d?", ""),
        ("a(?:\\ud83d\\ude00)?", ""),
        ("[\\ud83d\\ude00(?<]?a", ""),
        ("(?<\u{1d49c}>a)\\k<\u{1d49c}>", ""),
        ("a\\ud83d\\ude00?", "u"),
        ("[\\uac00-\\ud7a3]?a", ""),
        ("\u{17f}*s", "iu"),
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
    fn names_belong_to_their_groups() {
        for (source, names, expected) in [
            ("(?<=(?<a>x)(?<b>y))(?<c>z)", "", "a0 b1 c2"),
            ("(?<z>w)(?<=(?<a>x)(q)(?<b>w))(?<d>z)", "u", "z0 a1 b3 d4"),
            ("(?:(?<b>1)|(?<a>2)|(?<b>3))", "", "b02 a1"),
            (
                "[(?<x>](?<y>[)])(?:a)(?=b)(?!c)(?<!d)(\\()(?<x>.)",
                "",
                "y0 x2",
            ),
            ("[[a][?<x>\\(]](?<y>a)", "v", "y0"),
            ("(?<\\u{61}b>.)(?<\\ud835\\udc9c>.)", "", "ab0 \u{1d49c}1"),
            ("(?<\u{1d49c}>.)\\k<\u{1d49c}>", "u", "\u{1d49c}0"),
        ] {
            let found = matcher(source, names)
                .named_groups()
                .iter()
                .map(|group| {
                    let places = group.places.iter().map(usize::to_string);
                    group.name.clone() + &places.collect::<String>()
                })
                .collect::<Vec<_>>();
            assert_eq!(found.join(" "), expected, "/{source}/{names}");
        }
    }

    #[test]
    fn different_punctuation_marks_stand_side_by_side_in_classes() {
        for (source, text, expected) in [
            ("[<>]+", "a<><b", Some(1..4)),
            ("[^<>]+", "<ab>", Some(1..3)),
            ("[^^?]+", "^ab?", Some(1..3)),
            ("[x&!&?]+", "a&!?&x", Some(1..6)),
            ("[[!-~]&&[?<]]+", "a<?!", Some(1..3)),
            ("[[<?]&&[<>]&&<]+", "><?!", Some(1..2)),
            ("[<&&[<?]]+", "><?!", Some(1..2)),
            ("[a&]+", "<a&>", Some(1..3)),
            ("[\\q{<>|?!a}]", "<?!a", Some(1..4)),
            ("[.*[$^]]+", "a.$*^b", Some(1..5)),
            ("[!-<>]+", "a!:>?", Some(1..4)),
        ] {
            let text = CodeUnits::Ascii(text);
            let found = matcher(source, "v").find(text, 0, false);
            assert_eq!(found.map(|found| found.range()), expected, "/{source}/v");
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
