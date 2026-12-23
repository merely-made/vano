// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Dates that aren't written in the standard's own format.
//!
//! `Date.parse` must read the texts of `toString` and `toUTCString`. Which
//! others it takes is left to the engine, but pages depend on those that
//! browsers agree on, such as `12/25/1995`, `Dec 25, 1995 10:30 PM` and
//! `2020-01-02 03:04:05`. Their rules are:
//!
//! - A number followed by a colon is part of the time, and so are the ones
//!   that complete it.
//! - Up to three other numbers are the date. If the first can't be a day they
//!   are year, month and day, else month, day and year. A month can also be
//!   given by its name, in which case day and year come in either order.
//! - A year of one or two digits lies between 1950 and 2049.
//! - A sign after a time, or after a name for UTC, starts an offset from UTC.
//!   Without a time zone the date is in local time.
//! - Text in parentheses doesn't count, and neither do unknown words before
//!   the first number. After it, they make the date invalid.

use crate::ecmascript::{Agent, DateValue, is_trimmable_whitespace};

use super::date_prototype::{MONTH_NAMES, MS_PER_MINUTE, make_date, make_day, make_time, utc};

/// Returns the time value of a date, or `None` if the text isn't one.
pub(super) fn parse_informal_date(agent: &Agent, text: &str) -> Option<f64> {
    let tokens = tokenize(text);
    let mut tokens = tokens.as_slice();
    let mut date = InformalDate::default();
    while !tokens.is_empty() {
        tokens = date.read(tokens)?;
    }
    date.time_value(agent)
}

#[derive(Clone, Copy)]
enum Token<'a> {
    Number(Number),
    Word(&'a str),
    /// One of the characters `:`, `.`, `+`, `-` and `)`.
    Symbol(char),
    Space,
    /// Text in parentheses, or another character. They separate numbers and
    /// words, and have no meaning of their own.
    Other,
}

#[derive(Clone, Copy)]
struct Number {
    value: u32,
    /// How many digits the number is written with.
    digits: usize,
    /// The number's first three digits, filled up with zeros. As the digits
    /// after a decimal point they are a number of milliseconds.
    milliseconds: u32,
}

impl Number {
    /// A month or a day that the text leaves out.
    const ONE: Self = Self {
        value: 1,
        digits: 1,
        milliseconds: 100,
    };

    fn new(text: &str) -> Self {
        Self {
            value: text.parse().unwrap_or(u32::MAX),
            digits: text.len(),
            milliseconds: text
                .bytes()
                .chain([b'0'; 2])
                .take(3)
                .fold(0, |value, digit| value * 10 + u32::from(digit - b'0')),
        }
    }

    fn is_day(self) -> bool {
        (1..=31).contains(&self.value)
    }

    fn year(self) -> f64 {
        let year = f64::from(self.value);
        match self.value {
            _ if self.digits > 2 => year,
            0..50 => 2000.0 + year,
            _ => 1900.0 + year,
        }
    }
}

fn tokenize(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let (token, length) = match first {
            '0'..='9' => {
                let length = length_while(rest, |c| c.is_ascii_digit());
                (Token::Number(Number::new(&rest[..length])), length)
            }
            ':' | '.' | '+' | '-' | ')' => (Token::Symbol(first), 1),
            '(' => (Token::Other, parenthesis_length(rest)),
            _ if is_trimmable_whitespace(first) => {
                (Token::Space, length_while(rest, is_trimmable_whitespace))
            }
            'A'.. => {
                let length = length_while(rest, |c| c >= 'A' && !is_trimmable_whitespace(c));
                (Token::Word(&rest[..length]), length)
            }
            _ => (Token::Other, 1),
        };
        tokens.push(token);
        rest = &rest[length..];
    }
    tokens
}

/// The length in bytes of the characters at the start of the text that fulfil
/// a condition.
fn length_while(text: &str, condition: impl Fn(char) -> bool) -> usize {
    text.find(|c| !condition(c)).unwrap_or(text.len())
}

/// The length in bytes of the parenthesised text at the start of the text.
/// It can contain parentheses itself, and the last ones can be missing.
fn parenthesis_length(text: &str) -> usize {
    let mut depth = 0usize;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return index + 1;
        }
    }
    text.len()
}

enum Keyword {
    /// The number of the month, from 1.
    Month(u32),
    /// The hours that `AM` and `PM` add to a time.
    HalfDay(u32),
    /// The hours between a time zone and UTC.
    TimeZone(f64),
}

impl Keyword {
    fn new(word: &str) -> Option<Self> {
        // The first three letters of a month's name are enough.
        if let Some(start) = word.get(..3)
            && let Some(month) = MONTH_NAMES
                .iter()
                .position(|name| name.eq_ignore_ascii_case(start))
        {
            return Some(Self::Month(month as u32 + 1));
        }
        Some(match word.to_ascii_lowercase().as_str() {
            "am" => Self::HalfDay(0),
            "pm" => Self::HalfDay(12),
            "z" | "ut" | "utc" | "gmt" => Self::TimeZone(0.0),
            "edt" => Self::TimeZone(-4.0),
            "est" | "cdt" => Self::TimeZone(-5.0),
            "cst" | "mdt" => Self::TimeZone(-6.0),
            "mst" | "pdt" => Self::TimeZone(-7.0),
            "pst" => Self::TimeZone(-8.0),
            _ => return None,
        })
    }
}

/// The parts of a date that have been read so far.
#[derive(Default)]
struct InformalDate {
    /// The numbers of the date, in the order of the text.
    numbers: Vec<Number>,
    /// The month, if it's given by its name.
    month: Option<u32>,
    /// A year before the year 0.
    negative_year: Option<f64>,
    /// Hours, minutes, seconds and milliseconds.
    time: Vec<u32>,
    half_day: Option<u32>,
    /// The minutes between the time zone and UTC.
    offset: Option<f64>,
}

impl InformalDate {
    const MAX_NUMBERS: usize = 3;
    const MAX_TIME_PARTS: usize = 4;

    fn has_number(&self) -> bool {
        !self.numbers.is_empty() || !self.time.is_empty()
    }

    fn add_number(&mut self, number: Number) -> Option<()> {
        if self.numbers.len() == Self::MAX_NUMBERS {
            return None;
        }
        self.numbers.push(number);
        Some(())
    }

    fn add_time_part(&mut self, value: u32) -> Option<()> {
        if self.time.len() == Self::MAX_TIME_PARTS {
            return None;
        }
        self.time.push(value);
        Some(())
    }

    /// Adds the last part of a time. A number that follows is not part of it.
    fn end_time(&mut self, value: u32) {
        self.time.push(value);
        self.time.resize(Self::MAX_TIME_PARTS, 0);
    }

    /// Whether a number completes a time that has begun.
    fn completes_time(&self, number: Number) -> bool {
        match self.time.len() {
            1 | 2 => number.value < 60,
            3 => number.value < 1000,
            _ => false,
        }
    }

    /// Reads the next part of the date, and returns the tokens after it.
    fn read<'t, 'a>(&mut self, tokens: &'t [Token<'a>]) -> Option<&'t [Token<'a>]> {
        match tokens {
            // An hour alone, such as `10::`.
            [
                Token::Number(hour),
                Token::Symbol(':'),
                Token::Symbol(':'),
                rest @ ..,
            ] if self.time.is_empty() => {
                self.time.extend([hour.value, 0]);
                Some(rest)
            }
            [Token::Number(part), Token::Symbol(':'), rest @ ..] => {
                self.add_time_part(part.value)?;
                Some(rest)
            }
            [
                Token::Number(part),
                Token::Symbol('.'),
                Token::Number(fraction),
                rest @ ..,
            ] if self.completes_time(*part) => {
                self.add_time_part(part.value)?;
                self.end_time(fraction.milliseconds);
                Some(rest)
            }
            [Token::Number(part), rest @ ..] if self.completes_time(*part) => {
                self.end_time(part.value);
                match rest {
                    [] | [Token::Space | Token::Symbol('+' | '-'), ..] => Some(rest),
                    [Token::Word(word), ..] if word.eq_ignore_ascii_case("z") => Some(rest),
                    _ => None,
                }
            }
            [Token::Number(number), rest @ ..] => {
                self.add_number(*number)?;
                Some(skip_hyphen(rest))
            }
            [Token::Word(word), rest @ ..] => match Keyword::new(word) {
                Some(Keyword::Month(month)) => {
                    self.month = Some(month);
                    Some(skip_hyphen(rest))
                }
                Some(Keyword::HalfDay(hours)) if !self.time.is_empty() => {
                    self.half_day = Some(hours);
                    Some(rest)
                }
                Some(Keyword::TimeZone(hours)) if self.has_number() => {
                    self.offset = Some(hours * 60.0);
                    Some(rest)
                }
                _ => {
                    (!self.has_number() && !matches!(rest, [Token::Number(_), ..])).then_some(rest)
                }
            },
            [Token::Symbol(sign @ ('+' | '-')), rest @ ..]
                if self.offset == Some(0.0) || !self.time.is_empty() =>
            {
                let (offset, rest) = read_offset(rest)?;
                self.offset = Some(if *sign == '-' { -offset } else { offset });
                Some(rest)
            }
            // `toString` and `toUTCString` write a negative year with a space
            // in front of its sign, and at least four digits.
            [
                Token::Space,
                Token::Symbol('-'),
                Token::Number(year),
                rest @ ..,
            ] if year.digits >= 4
                && self.month.is_some()
                && self.numbers.len() == 1
                && self.time.is_empty()
                && self.offset.is_none()
                && self.negative_year.is_none() =>
            {
                self.negative_year = Some(-f64::from(year.value));
                Some(rest)
            }
            [Token::Symbol('+' | '-' | ')'), ..] if self.has_number() => None,
            [_, rest @ ..] => Some(rest),
            [] => Some(tokens),
        }
    }

    fn time_value(&self, agent: &Agent) -> Option<f64> {
        let (year, month, day) = self.year_month_day()?;
        let [hour, minute, second, millisecond] = self.time_of_day()?;
        let date = make_date(
            make_day(year, f64::from(month) - 1.0, day.into()),
            make_time(
                hour.into(),
                minute.into(),
                second.into(),
                millisecond.into(),
            ),
        );
        let date = match self.offset {
            Some(offset) => date - offset * MS_PER_MINUTE,
            None => utc(agent, date),
        };
        DateValue::time_clip(date).get_f64()
    }

    fn year_month_day(&self) -> Option<(f64, u32, u32)> {
        let number = |index: usize| self.numbers.get(index).copied().unwrap_or(Number::ONE);
        let first = *self.numbers.first()?;
        let (year, month, day) = match self.month {
            Some(month) if first.is_day() => (number(1), month, first),
            Some(month) => (first, month, number(1)),
            None if first.is_day() => (number(2), first.value, number(1)),
            None => (first, number(1).value, number(2)),
        };
        let year = self.negative_year.unwrap_or(year.year());
        ((1..=12).contains(&month) && day.is_day()).then_some((year, month, day.value))
    }

    fn time_of_day(&self) -> Option<[u32; 4]> {
        let part = |index: usize| self.time.get(index).copied().unwrap_or(0);
        let mut hour = part(0);
        let rest = [part(1), part(2), part(3)];
        if let Some(half_day) = self.half_day {
            if hour > 12 {
                return None;
            }
            hour = hour % 12 + half_day;
        }
        // A day can end at 24:00.
        let is_valid = hour < 24 && rest[0] < 60 && rest[1] < 60 && rest[2] < 1000;
        (is_valid || (hour, rest) == (24, [0; 3])).then_some([hour, rest[0], rest[1], rest[2]])
    }
}

/// Reads the number after the sign of an offset from UTC, in minutes. It's
/// written as `h`, `hh`, `hmm`, `hhmm` or `hh:mm`.
fn read_offset<'t, 'a>(tokens: &'t [Token<'a>]) -> Option<(f64, &'t [Token<'a>])> {
    let [Token::Number(number), rest @ ..] = tokens else {
        return None;
    };
    let (hours, minutes, rest) = match rest {
        [Token::Symbol(':'), Token::Number(minutes), rest @ ..] if minutes.value < 60 => {
            (number.value, minutes.value, rest)
        }
        _ => match number.digits {
            1 | 2 => (number.value, 0, rest),
            3 | 4 => (number.value / 100, number.value % 100, rest),
            _ => return None,
        },
    };
    Some((f64::from(hours) * 60.0 + f64::from(minutes), rest))
}

/// Skips the hyphen of a date such as `25-Dec-1995`.
fn skip_hyphen<'t, 'a>(tokens: &'t [Token<'a>]) -> &'t [Token<'a>] {
    match tokens {
        [Token::Symbol('-'), rest @ ..] => rest,
        _ => tokens,
    }
}
