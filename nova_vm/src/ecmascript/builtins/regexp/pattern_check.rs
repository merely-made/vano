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
    if flags.contains(['u', 'v']) && has_buffer_boundary(pattern) {
        return Err("Invalid regular expression: Invalid escape".into());
    }
    let flags = Some(flags).filter(|flags| !flags.is_empty());
    LiteralParser::new(&Allocator::new(), pattern, flags, Options::default())
        .parse()
        .map(|_| ())
        .map_err(|error| error.message.clone())
}

/// The parser accepts `\A`, `\z`, and `\Z` in patterns with the flag `u` or `v`,
/// for a [proposal](https://github.com/tc39/proposal-regexp-buffer-boundaries)
/// that is not part of the standard and that the matcher doesn't know.
fn has_buffer_boundary(pattern: &str) -> bool {
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        if character == '\\' && matches!(characters.next(), Some('A' | 'Z' | 'z')) {
            return true;
        }
    }
    false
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
    fn letters_without_meaning() {
        for (pattern, flags) in [
            ("\\A\\z\\Z", ""),
            ("\\\\A[A\\\\Z]\\\\\\\\z", "u"),
            ("[\\A]", ""),
        ] {
            assert_eq!(check_pattern(pattern, flags), Ok(()), "/{pattern}/{flags}");
        }
        for (pattern, flags) in [
            ("\\A", "u"),
            ("a\\z", "v"),
            ("(?:\\\\\\Z)", "u"),
            ("[\\A]", "u"),
            ("a\\", "u"),
            ("a\\\\\\", ""),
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
