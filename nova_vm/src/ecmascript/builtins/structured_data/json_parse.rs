// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The JSON text grammar of ECMA-404, read over the code points of a
//! JavaScript string (`StringToCodePoints`), so lone surrogates in the text
//! and `\uD800`-style escapes survive into the resulting strings. Containers
//! are tracked on an explicit stack, so nesting depth costs heap, not Rust
//! stack.

use wtf8::{CodePoint, Wtf8Buf};

use super::json_parse_record::ParsedValues;
use crate::{
    ecmascript::{
        Agent, Number, Object, PropertyKey, ProtoIntrinsics, SmallInteger, String, Value,
        array_create, ordinary_object_create_with_intrinsics, try_create_data_property, unwrap_try,
    },
    engine::NoGcScope,
};

/// A container that isn't closed yet, with the number of values that were
/// complete when it was opened.
enum Frame<'gc> {
    Array(Vec<Value<'gc>>, usize),
    Object(Object<'gc>, PropertyKey<'gc>, usize),
}

impl<'gc> Frame<'gc> {
    /// The key of the container's next value.
    fn key(&self) -> PropertyKey<'gc> {
        match self {
            Self::Array(items, _) => SmallInteger::try_from(items.len() as i64).unwrap().into(),
            Self::Object(_, key, _) => *key,
        }
    }
}

struct Text<'a> {
    points: &'a [u32],
    at: usize,
}

impl Text<'_> {
    fn peek(&self) -> Option<u32> {
        self.points.get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(0x20 | 0x09 | 0x0A | 0x0D)) {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.space();
        if self.peek() == Some(c as u32) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn error(&self, what: &str) -> std::string::String {
        format!("JSON.parse: {what} at position {}", self.at)
    }

    fn expect(&mut self, c: char) -> Result<(), std::string::String> {
        if self.eat(c) {
            Ok(())
        } else {
            Err(self.error(&format!("expected '{c}'")))
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), std::string::String> {
        for c in word.chars() {
            if self.peek() != Some(c as u32) {
                return Err(self.error("unexpected token"));
            }
            self.at += 1;
        }
        Ok(())
    }

    /// A string body after its opening quote.
    fn string(&mut self) -> Result<Wtf8Buf, std::string::String> {
        let mut out = Wtf8Buf::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.error("unterminated string"));
            };
            self.at += 1;
            let point = match c {
                0x22 => return Ok(out),
                0x00..=0x1F => return Err(self.error("control character in string")),
                0x5C => {
                    let Some(e) = self.peek() else {
                        return Err(self.error("unterminated escape"));
                    };
                    self.at += 1;
                    match char::from_u32(e) {
                        Some('"') => 0x22,
                        Some('\\') => 0x5C,
                        Some('/') => 0x2F,
                        Some('b') => 0x08,
                        Some('f') => 0x0C,
                        Some('n') => 0x0A,
                        Some('r') => 0x0D,
                        Some('t') => 0x09,
                        Some('u') => self.hex4()?,
                        _ => return Err(self.error("invalid escape")),
                    }
                }
                c => c,
            };
            // Code points of a JS string are at most U+10FFFF.
            out.push(CodePoint::from_u32(point).unwrap());
        }
    }

    fn hex4(&mut self) -> Result<u32, std::string::String> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self
                .peek()
                .and_then(char::from_u32)
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| self.error("invalid \\u escape"))?;
            value = value * 16 + digit;
            self.at += 1;
        }
        Ok(value)
    }

    /// `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`
    fn number(&mut self) -> Result<f64, std::string::String> {
        let start = self.at;
        let digit = |c: Option<u32>| matches!(c, Some(0x30..=0x39));
        if self.peek() == Some('-' as u32) {
            self.at += 1;
        }
        match self.peek() {
            Some(0x30) => self.at += 1,
            Some(0x31..=0x39) => {
                while digit(self.peek()) {
                    self.at += 1;
                }
            }
            _ => return Err(self.error("invalid number")),
        }
        if self.peek() == Some('.' as u32) {
            self.at += 1;
            if !digit(self.peek()) {
                return Err(self.error("invalid number"));
            }
            while digit(self.peek()) {
                self.at += 1;
            }
        }
        if matches!(self.peek(), Some(0x45 | 0x65)) {
            self.at += 1;
            if matches!(self.peek(), Some(0x2B | 0x2D)) {
                self.at += 1;
            }
            if !digit(self.peek()) {
                return Err(self.error("invalid number"));
            }
            while digit(self.peek()) {
                self.at += 1;
            }
        }
        let text: std::string::String = self.points[start..self.at]
            .iter()
            .map(|&c| c as u8 as char)
            .collect();
        text.parse::<f64>()
            .map_err(|_| self.error("invalid number"))
    }

    fn key<'gc>(
        &mut self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> Result<PropertyKey<'gc>, std::string::String> {
        self.expect('"')?;
        let key = self.string()?;
        self.expect(':')?;
        Ok(match key.into_string() {
            Ok(text) => PropertyKey::from_string(agent, text, gc),
            // A key with a lone surrogate is never an integer index.
            Err(key) => String::from_wtf8_buf(agent, key, gc).to_property_key(),
        })
    }
}

/// ### [25.5.2.1 ParseJSON ( text )](https://tc39.es/ecma262/#sec-ParseJSON)
///
/// Parse `points` as a JSON text and build its value. The error is the
/// `SyntaxError` message. `parsed` receives a record of every value.
pub(super) fn parse_json_text<'gc>(
    agent: &mut Agent,
    points: &[u32],
    mut parsed: Option<&mut ParsedValues<'gc>>,
    gc: NoGcScope<'gc, '_>,
) -> Result<Value<'gc>, std::string::String> {
    let mut text = Text { points, at: 0 };
    let mut stack: Vec<Frame<'gc>> = Vec::new();
    loop {
        text.space();
        let Some(c) = text.peek() else {
            return Err(text.error("unexpected end of input"));
        };
        let start = text.at;
        let mut first = parsed.as_ref().map_or(0, |parsed| parsed.len());
        let mut value: Value<'gc> = match char::from_u32(c) {
            Some('{') => {
                text.at += 1;
                let Object::Object(object) = ordinary_object_create_with_intrinsics(
                    agent,
                    ProtoIntrinsics::Object,
                    None,
                    gc,
                ) else {
                    unreachable!()
                };
                if text.eat('}') {
                    object.into()
                } else {
                    let key = text.key(agent, gc)?;
                    stack.push(Frame::Object(object.into(), key, first));
                    continue;
                }
            }
            Some('[') => {
                text.at += 1;
                if text.eat(']') {
                    array_create(agent, 0, 0, None, gc).unwrap().into()
                } else {
                    stack.push(Frame::Array(Vec::new(), first));
                    continue;
                }
            }
            Some('"') => {
                text.at += 1;
                let string = text.string()?;
                String::from_wtf8_buf(agent, string, gc).into()
            }
            Some('t') => {
                text.literal("true")?;
                Value::Boolean(true)
            }
            Some('f') => {
                text.literal("false")?;
                Value::Boolean(false)
            }
            Some('n') => {
                text.literal("null")?;
                Value::Null
            }
            Some('-' | '0'..='9') => Number::from_f64(agent, text.number()?, gc).into(),
            _ => return Err(text.error("unexpected token")),
        };
        let mut source = start..text.at;
        // Hand the value to its container, closing every container it ends.
        loop {
            if let Some(parsed) = &mut parsed {
                let key = stack
                    .last()
                    .map_or(String::EMPTY_STRING.to_property_key(), Frame::key);
                parsed.push(key, value, source, first);
            }
            match stack.last_mut() {
                None => {
                    text.space();
                    if text.at != points.len() {
                        return Err(text.error("unexpected text after JSON"));
                    }
                    return Ok(value);
                }
                Some(Frame::Array(items, _)) => {
                    items.push(value);
                    if text.eat(',') {
                        break;
                    }
                    text.expect(']')?;
                    let Some(Frame::Array(items, opened)) = stack.pop() else {
                        unreachable!()
                    };
                    first = opened;
                    let array = array_create(agent, items.len(), items.len(), None, gc).unwrap();
                    for (index, item) in items.into_iter().enumerate() {
                        let key = PropertyKey::from(SmallInteger::try_from(index as i64).unwrap());
                        unwrap_try(try_create_data_property(agent, array, key, item, None, gc));
                    }
                    value = array.into();
                }
                Some(Frame::Object(object, key, opened)) => {
                    let (object, current, opened) = (*object, *key, *opened);
                    unwrap_try(try_create_data_property(
                        agent, object, current, value, None, gc,
                    ));
                    if text.eat(',') {
                        let next = text.key(agent, gc)?;
                        if let Some(Frame::Object(_, key, _)) = stack.last_mut() {
                            *key = next;
                        }
                        break;
                    }
                    text.expect('}')?;
                    stack.pop();
                    first = opened;
                    value = object.into();
                }
            }
            // Only the text of primitive values is ever asked for.
            source = 0..0;
        }
    }
}
