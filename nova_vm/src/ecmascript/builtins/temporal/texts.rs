// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reading the texts of dates, times and durations.
//!
//! The date library reads them with the crate `ixdtf`, which in version 0.6.7
//! differs from the [grammar of the
//! standard](https://tc39.es/ecma262/#sec-temporal-iso8601grammar) in three
//! places. The functions of this module make up for that.

use temporal_rs::{Duration, TemporalError, TemporalResult};

/// Read a text with a function of the date library.
///
/// The library takes any character after a "/" in the name of a time zone, such
/// as "[Bad/00]".
pub(crate) fn parse_date_text<T>(
    text: &[u8],
    parse: impl FnOnce(&[u8]) -> TemporalResult<T>,
) -> TemporalResult<T> {
    if has_valid_zone_name(text) {
        parse(text)
    } else {
        Err(TemporalError::range().with_message("the name of the time zone is not valid"))
    }
}

/// Read a text that can also be a time alone, such as "1245".
///
/// The library refuses such a time if any date starts like it, although only one
/// that is a date as a whole is ambiguous. With a "T" in front it takes it.
pub(crate) fn parse_time_text<T>(
    text: &[u8],
    parse: impl Fn(&[u8]) -> TemporalResult<T>,
) -> TemporalResult<T> {
    parse_date_text(text, &parse).or_else(|error| {
        if !text.first().is_some_and(u8::is_ascii_digit) || is_ambiguous_time(text) {
            return Err(error);
        }
        let mut text = [b"T", text].concat();
        if !text.contains(&b'[') {
            // This annotation says nothing. It keeps "T1230-0100" from being the name
            // of a time zone.
            text.extend_from_slice(b"[_=0]");
        }
        parse_date_text(&text, &parse).map_err(|_| error)
    })
}

/// Read the text of a duration.
///
/// The library lets a text name a unit twice, such as "P1D2D".
pub(crate) fn parse_duration_text(text: &[u8]) -> TemporalResult<Duration> {
    let mut previous = None;
    for byte in text.iter().filter(|byte| byte.is_ascii_alphabetic()) {
        let designator = byte.to_ascii_lowercase();
        if previous == Some(designator) {
            return Err(TemporalError::range()
                .with_message("the text of a duration can't name a unit twice"));
        }
        previous = Some(designator);
    }
    Duration::from_utf8(text)
}

/// Whether every part of the time zone's name in the first annotation starts with
/// a letter, "." or "_". The library checks that for the first part only.
fn has_valid_zone_name(text: &[u8]) -> bool {
    text.split(|&byte| byte == b'[')
        .nth(1)
        .and_then(|annotation| annotation.split(|&byte| byte == b']').next())
        .is_none_or(|name| {
            name.split(|&byte| byte == b'/').skip(1).all(|part| {
                part.first()
                    .is_some_and(|&byte| byte.is_ascii_alphabetic() || matches!(byte, b'.' | b'_'))
            })
        })
}

/// Whether a text that starts with a digit is a month and day or a year and month
/// as well as a time without a designator: "1214", "12-14", "202112" or "2021-12".
fn is_ambiguous_time(text: &[u8]) -> bool {
    let text = text
        .split(|&byte| byte == b'[')
        .next()
        .expect("a split text has a first part");
    let number = |digits: &[u8]| match digits {
        [tens @ b'0'..=b'9', ones @ b'0'..=b'9'] => Some((tens - b'0') * 10 + (ones - b'0')),
        _ => None,
    };
    let is_month = |month: Option<u8>| month.is_some_and(|month| (1..=12).contains(&month));
    let is_month_day = |month: &[u8], day: &[u8]| {
        let (month, Some(day)) = (number(month), number(day)) else {
            return false;
        };
        let last_day = match month {
            Some(2) => 29,
            Some(4 | 6 | 9 | 11) => 30,
            _ => 31,
        };
        is_month(month) && (1..=last_day).contains(&day)
    };
    let is_year_month =
        |year: &[u8], month: &[u8]| year.iter().all(u8::is_ascii_digit) && is_month(number(month));
    match text.len() {
        4 => is_month_day(&text[..2], &text[2..]),
        5 => text[2] == b'-' && is_month_day(&text[..2], &text[3..]),
        6 => is_year_month(&text[..4], &text[4..]),
        7 => text[4] == b'-' && is_year_month(&text[..4], &text[5..]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_ambiguous_if_it_is_a_date_as_a_whole() {
        for text in [
            "1214",
            "12-14",
            "0229",
            "202112",
            "2021-12",
            "1214-08",
            "1214[UTC]",
            "2021-12[u-ca=iso8601]",
        ] {
            assert!(is_ambiguous_time(text.as_bytes()), "{text}");
        }
        for text in [
            "12",
            "1200",
            "1232",
            "1314",
            "12-15:00",
            "0230",
            "02-30",
            "0631",
            "202113",
            "2021-13",
            "0000-00",
            "2020-0101",
            "12:14",
            "1214-13",
        ] {
            assert!(!is_ambiguous_time(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn every_part_of_a_zone_name_starts_with_a_letter() {
        for text in [
            "2000-01-01",
            "2000-01-01[Etc/GMT+1]",
            "2000-01-01[!America/Argentina/La_Rioja][u-ca=iso8601]",
            "2000-01-01[.a/_1]",
            "2000-01-01[+01:00]",
        ] {
            assert!(has_valid_zone_name(text.as_bytes()), "{text}");
        }
        for text in [
            "2000-01-01[Etc/00]",
            "12:00[A/B/-1]",
            "12:00[A/]",
            "12:00[A//B]",
        ] {
            assert!(!has_valid_zone_name(text.as_bytes()), "{text}");
        }
    }
}
