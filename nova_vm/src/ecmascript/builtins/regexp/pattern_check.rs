// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::borrow::Cow;

use oxc_allocator::Allocator;
use oxc_regular_expression::{LiteralParser, Options};

/// Checks a pattern and its flags, as steps 5 to 14 of
/// [22.2.3.3 RegExpInitialize ( obj, pattern, flags )](https://tc39.es/ecma262/#sec-regexpinitialize)
/// and the early errors of literals ask for. Returns what is wrong with them.
pub(crate) fn check_pattern(pattern: &str, flags: &str) -> Result<(), Cow<'static, str>> {
    // The parser accepts these when the pattern has the flag `u` or `v`.
    let backslashes = pattern
        .bytes()
        .rev()
        .take_while(|&byte| byte == b'\\')
        .count();
    if backslashes % 2 == 1 {
        return Err("Invalid regular expression: \\ at end of pattern".into());
    }
    let pattern = decode_for_parser(pattern, flags)?;
    let flags = Some(flags).filter(|flags| !flags.is_empty());
    LiteralParser::new(&Allocator::new(), &pattern, flags, Options::default())
        .parse()
        .map(|_| ())
        .map_err(|error| error.message.clone())
}

/// `oxc_regular_expression` 0.124 takes the `\c` in `[\cA]` for a backslash,
/// and compares the names of groups without decoding their escapes. Both get
/// a form here that it reads the way the standard does.
fn decode_for_parser<'a>(pattern: &'a str, flags: &str) -> Result<Cow<'a, str>, Cow<'static, str>> {
    let has_names = pattern.contains("(?<") && pattern.contains("\\u");
    if !has_names && !pattern.contains("\\c") {
        return Ok(Cow::Borrowed(pattern));
    }
    let nested_classes = flags.contains('v');
    let full_unicode = nested_classes || flags.contains('u');
    let mut text = String::with_capacity(pattern.len());
    let mut class_depth = 0_usize;
    let mut rest = pattern;
    while let Some(first) = rest.chars().next() {
        let mut length = first.len_utf8();
        if first == '\\' {
            let escaped = rest[1..].chars().next();
            length += escaped.map_or(0, char::len_utf8);
            if escaped == Some('c') && class_depth > 0 && !nested_classes {
                let letter = rest[2..].chars().next().filter(|&next| {
                    next.is_ascii_alphabetic()
                        || !full_unicode && (next.is_ascii_digit() || next == '_')
                });
                if let Some(letter) = letter {
                    text.push_str(&format!("\\x{:02x}", u32::from(letter) % 32));
                    rest = &rest[3..];
                    continue;
                }
                if full_unicode {
                    return Err("Invalid regular expression: Invalid class escape".into());
                }
            }
        } else if first == '[' {
            class_depth = if nested_classes { class_depth + 1 } else { 1 };
        } else if first == ']' {
            class_depth = class_depth.saturating_sub(1);
        }
        let starts_name = class_depth == 0
            && (rest.starts_with("(?<") && !rest.starts_with("(?<=") && !rest.starts_with("(?<!")
                || rest.starts_with("\\k<"));
        if starts_name
            && let Some(end) = rest.find('>')
            && let Some(name) = decode_name(&rest[3..end])
        {
            text.push_str(&rest[..3]);
            text.push_str(&name);
            rest = &rest[end..];
            continue;
        }
        text.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    Ok(Cow::Owned(text))
}

/// Decodes the name of a group. Returns None if it has no escapes, or one that
/// can't be part of a name, which the parser refuses.
pub(super) fn decode_name(name: &str) -> Option<String> {
    let mut decoded = String::with_capacity(name.len());
    let mut parts = name.split("\\u");
    decoded.push_str(parts.next()?);
    let mut first_half: Option<u32> = None;
    for part in parts {
        let (digits, after) = match part.strip_prefix('{') {
            Some(part) => part.split_once('}')?,
            None => part.split_at_checked(4)?,
        };
        if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        let code_point = u32::from_str_radix(digits, 16).ok()?;
        let code_point = match first_half.take() {
            Some(first_half) if (0xdc00..=0xdfff).contains(&code_point) => {
                0x10000 + ((first_half - 0xd800) << 10) + (code_point - 0xdc00)
            }
            Some(_) => return None,
            None if (0xd800..=0xdbff).contains(&code_point) && after.is_empty() => {
                first_half = Some(code_point);
                continue;
            }
            None => code_point,
        };
        let character = char::from_u32(code_point)?;
        if character.is_ascii() && !character.is_ascii_alphanumeric() && character != '_' {
            return None;
        }
        decoded.push(character);
        decoded.push_str(after);
    }
    (decoded.len() < name.len() && first_half.is_none()).then_some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_letters_in_classes() {
        for (pattern, flags) in [
            ("[\\cA-\\cZ]", ""),
            ("[\\cA-+]", ""),
            ("[\\cA-\\x1f]", "u"),
            ("[\\c0-\\c_]", ""),
            ("[\\c]", ""),
            ("[\\c*]", ""),
            ("\\c", ""),
            ("[\\ca]", "v"),
            ("[[\\ca]--[\\ca]]", "v"),
        ] {
            assert_eq!(check_pattern(pattern, flags), Ok(()), "/{pattern}/{flags}");
        }
        for (pattern, flags) in [
            ("[\\c]", "u"),
            ("[\\c0]", "u"),
            ("[\\cZ-\\cA]", ""),
            ("[+-\\cA]", ""),
            ("[\\c]", "v"),
            ("\\c", "u"),
        ] {
            assert!(check_pattern(pattern, flags).is_err(), "/{pattern}/{flags}");
        }
    }

    #[test]
    fn escapes_in_names_of_groups() {
        for (pattern, flags) in [
            ("(?<\\u0061>.)\\k<a>", ""),
            ("(?<a>.)\\k<\\u{61}>", "u"),
            ("(?<\\ud835\\udc9c>.)\\k<\u{1d49c}>", ""),
            ("(?<\u{1d49c}>.)\\k<\\u{1d49c}>", ""),
            ("(?<a\\u0062c>.)\\k<ab\\u0063>", "v"),
            ("(?<\\u0061>.)|(?<a>.)", ""),
            ("[(?<\\u0061>](?<a>.)", ""),
            ("(?<=\\u003e)(?<a>.)", ""),
        ] {
            assert_eq!(check_pattern(pattern, flags), Ok(()), "/{pattern}/{flags}");
        }
        for (pattern, flags) in [
            ("(?<\\u0061>.)(?<a>.)", ""),
            ("(?<a\\u003e>.)", ""),
            ("(?<a\\u{3e}>.)", "u"),
            ("(?<\\u0031>.)", ""),
            ("(?<\\ud835>.)", ""),
            ("(?<\\ud835b\\udc9c>.)", ""),
            ("(?<\\u{110000}>.)", ""),
            ("(?<\\u61>.)", ""),
            ("(?<a>.)\\k<\\u0062>", ""),
        ] {
            assert!(check_pattern(pattern, flags).is_err(), "/{pattern}/{flags}");
        }
    }

    #[test]
    fn flags() {
        for flags in ["", "dgimsuy", "v"] {
            assert_eq!(check_pattern("a", flags), Ok(()), "{flags}");
        }
        for flags in ["gg", "x", "uv", "G"] {
            assert!(check_pattern("a", flags).is_err(), "{flags}");
        }
    }
}
