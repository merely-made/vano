// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [23.3 Uint8Array Objects](https://tc39.es/ecma262/#sec-uint8array-objects)
//!
//! The functions of Uint8Array that turn bytes into base64 or hexadecimal text
//! and back.

use std::borrow::Cow;

use ecmascript_atomics::Ordering;

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, CodeUnits, ExceptionType,
        JsResult, MAX_STRING_BYTES, Number, Object, PropertyKey, ProtoIntrinsics, String, Value,
        allocate_typed_array, get, ordinary_object_create_with_intrinsics,
        throw_invalid_string_length, to_boolean, try_create_data_property_or_throw, unwrap_try,
        validate_typed_array,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped, trivially_bindable},
};

pub(super) struct Uint8ArrayFromBase64;
impl Builtin for Uint8ArrayFromBase64 {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.fromBase64;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(from_base64);
}
pub(super) struct Uint8ArrayFromHex;
impl Builtin for Uint8ArrayFromHex {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.fromHex;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(from_hex);
}
pub(super) struct Uint8ArrayPrototypeSetFromBase64;
impl Builtin for Uint8ArrayPrototypeSetFromBase64 {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.setFromBase64;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(set_from_base64);
}
pub(super) struct Uint8ArrayPrototypeSetFromHex;
impl Builtin for Uint8ArrayPrototypeSetFromHex {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.setFromHex;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(set_from_hex);
}
pub(super) struct Uint8ArrayPrototypeToBase64;
impl Builtin for Uint8ArrayPrototypeToBase64 {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toBase64;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(to_base64);
}
pub(super) struct Uint8ArrayPrototypeToHex;
impl Builtin for Uint8ArrayPrototypeToHex {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toHex;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(to_hex);
}

/// ### [23.3.1.1 Uint8Array.fromBase64 ( string \[ , options \] )](https://tc39.es/ecma262/#sec-uint8array.frombase64)
fn from_base64<'gc>(
    agent: &mut Agent,
    _this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = arguments.get(1).bind(gc.nogc());
    // 1. If string is not a String, throw a TypeError exception.
    let string = require_string(agent, arguments.get(0), gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    // 2. Let optionsObj be ? GetOptionsObject(options).
    // 3. Let alphabet be ? GetStringOption(optionsObj, "alphabet", reject, « "base64", "base64url" », "base64").
    // 4. Let lastChunkHandling be ? GetStringOption(optionsObj, "lastChunkHandling", reject, « "loose", "strict", "stop-before-partial" », "loose").
    let (alphabet, last_chunk_handling) =
        decoding_options(agent, options.unbind(), gc.reborrow()).unbind()?;
    // 5. Let result be FromBase64(string, alphabet, lastChunkHandling).
    // SAFETY: not shared.
    let string = unsafe { string.take(agent) };
    let result = decode(agent, string, |string| match string {
        CodeUnits::Ascii(string) => {
            decode_base64(string.as_bytes(), alphabet, last_chunk_handling, usize::MAX)
        }
        CodeUnits::Utf16(string) => {
            decode_base64(string, alphabet, last_chunk_handling, usize::MAX)
        }
    });
    create_from_decoded(agent, result, gc)
}

/// ### [23.3.1.2 Uint8Array.fromHex ( string )](https://tc39.es/ecma262/#sec-uint8array.fromhex)
fn from_hex<'gc>(
    agent: &mut Agent,
    _this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    // 1. If string is not a String, throw a TypeError exception.
    let string = require_string(agent, arguments.get(0), gc.nogc()).unbind()?;
    // 2. Let result be FromHex(string).
    let result = decode(agent, string, |string| match string {
        CodeUnits::Ascii(string) => decode_hex(string.as_bytes(), usize::MAX),
        CodeUnits::Utf16(string) => decode_hex(string, usize::MAX),
    });
    create_from_decoded(agent, result, gc)
}

/// ### [23.3.2.1 Uint8Array.prototype.setFromBase64 ( string \[ , options \] )](https://tc39.es/ecma262/#sec-uint8array.prototype.setfrombase64)
fn set_from_base64<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = arguments.get(1).bind(gc.nogc());
    // 1. Let into be the this value.
    let into = this_value.bind(gc.nogc());
    // 2. Perform ? ValidateUint8Array(into).
    validate_uint8_array(agent, into, gc.nogc()).unbind()?;
    // 3. If string is not a String, throw a TypeError exception.
    let string = require_string(agent, arguments.get(0), gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    let into = into.scope(agent, gc.nogc());
    // 4. Let optionsObj be ? GetOptionsObject(options).
    // 5. Let alphabet be ? GetStringOption(optionsObj, "alphabet", reject, « "base64", "base64url" », "base64").
    // 6. Let lastChunkHandling be ? GetStringOption(optionsObj, "lastChunkHandling", reject, « "loose", "strict", "stop-before-partial" », "loose").
    let (alphabet, last_chunk_handling) =
        decoding_options(agent, options.unbind(), gc.reborrow()).unbind()?;
    let gc = gc.into_nogc();
    // SAFETY: not shared.
    let (into, string) = unsafe { (into.take(agent).bind(gc), string.take(agent).bind(gc)) };
    // 7. Let taRecord be ? ValidateTypedArrayBounds(into, seq-cst).
    // 8. Let byteLength be TypedArrayLength(taRecord).
    let byte_length = byte_length(agent, into, gc)?;
    // 9. Let result be FromBase64(string, alphabet, lastChunkHandling, byteLength).
    let result = decode(agent, string, |string| match string {
        CodeUnits::Ascii(string) => decode_base64(
            string.as_bytes(),
            alphabet,
            last_chunk_handling,
            byte_length,
        ),
        CodeUnits::Utf16(string) => {
            decode_base64(string, alphabet, last_chunk_handling, byte_length)
        }
    });
    set_from_decoded(agent, into, result, gc)
}

/// ### [23.3.2.2 Uint8Array.prototype.setFromHex ( string )](https://tc39.es/ecma262/#sec-uint8array.prototype.setfromhex)
fn set_from_hex<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    // 1. Let into be the this value.
    let into = this_value.bind(gc);
    // 2. Perform ? ValidateUint8Array(into).
    validate_uint8_array(agent, into, gc)?;
    // 3. If string is not a String, throw a TypeError exception.
    let string = require_string(agent, arguments.get(0), gc)?;
    // 4. Let taRecord be ? ValidateTypedArrayBounds(into, seq-cst).
    // 5. Let byteLength be TypedArrayLength(taRecord).
    let byte_length = byte_length(agent, into, gc)?;
    // 6. Let result be FromHex(string, byteLength).
    let result = decode(agent, string, |string| match string {
        CodeUnits::Ascii(string) => decode_hex(string.as_bytes(), byte_length),
        CodeUnits::Utf16(string) => decode_hex(string, byte_length),
    });
    set_from_decoded(agent, into, result, gc)
}

/// ### [23.3.2.3 Uint8Array.prototype.toBase64 ( \[ options \] )](https://tc39.es/ecma262/#sec-uint8array.prototype.tobase64)
fn to_base64<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = arguments.get(0).bind(gc.nogc());
    // 1. Let obj be the this value.
    let obj = this_value.bind(gc.nogc());
    // 2. Perform ? ValidateUint8Array(obj).
    validate_uint8_array(agent, obj, gc.nogc()).unbind()?;
    let obj = obj.scope(agent, gc.nogc());
    // 3. Let optionsObj be ? GetOptionsObject(options).
    let mut alphabet = Alphabet::Base64;
    let mut omit_padding = false;
    if let Some(options) = options_object(agent, options, gc.nogc()).unbind()? {
        let options = options.scope(agent, gc.nogc());
        // 4. Let alphabet be ? GetStringOption(optionsObj, "alphabet", reject, « "base64", "base64url" », "base64").
        alphabet = alphabet_option(agent, &options, gc.reborrow()).unbind()?;
        // 5. Let omitPadding be ? GetBooleanOption(optionsObj, "omitPadding", coerce, false).
        // SAFETY: not shared.
        let options = unsafe { options.take(agent) };
        let value = get(
            agent,
            options,
            BUILTIN_STRING_MEMORY.omitPadding.to_property_key(),
            gc.reborrow(),
        )
        .unbind()?;
        omit_padding = to_boolean(agent, value);
    }
    let gc = gc.into_nogc();
    // 6. Let toEncode be ? GetUint8ArrayBytes(obj).
    // SAFETY: not shared.
    let obj = unsafe { obj.take(agent) }.bind(gc);
    let length = byte_length(agent, obj, gc)?;
    if length > MAX_STRING_BYTES / 4 * 3 {
        return Err(throw_invalid_string_length(agent, gc));
    }
    // 7. If alphabet is "base64", then
    //    a. Let outAscii be the sequence of code points which results from encoding toEncode according to the base64 encoding specified in section 4 of RFC 4648. Padding is included if and only if omitPadding is false.
    // 8. Else,
    //    a. Assert: alphabet is "base64url".
    //    b. Let outAscii be the sequence of code points which results from encoding toEncode according to the base64url encoding specified in section 5 of RFC 4648. Padding is included if and only if omitPadding is false.
    let out_ascii = encode_base64(&bytes(agent, obj), alphabet, omit_padding);
    // 9. Return CodePointsToString(outAscii).
    Ok(String::from_string(agent, out_ascii, gc).into())
}

/// ### [23.3.2.4 Uint8Array.prototype.toHex ( )](https://tc39.es/ecma262/#sec-uint8array.prototype.tohex)
fn to_hex<'gc>(
    agent: &mut Agent,
    this_value: Value,
    _: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    // 1. Let obj be the this value.
    let obj = this_value.bind(gc);
    // 2. Perform ? ValidateUint8Array(obj).
    validate_uint8_array(agent, obj, gc)?;
    // 3. Let toEncode be ? GetUint8ArrayBytes(obj).
    let length = byte_length(agent, obj, gc)?;
    if length > MAX_STRING_BYTES / 2 {
        return Err(throw_invalid_string_length(agent, gc));
    }
    // 4. Let out be the empty String.
    let mut out = std::string::String::with_capacity(2 * length);
    // 5. For each byte byte of toEncode, do
    for byte in bytes(agent, obj).iter() {
        // a. Let hex be Number::toString(𝔽(byte), 16).
        // b. Set hex to StringPad(hex, 2, "0", start).
        // c. Set out to the string-concatenation of out and hex.
        for digit in [byte >> 4, byte & 0xF] {
            out.push(char::from(b"0123456789abcdef"[usize::from(digit)]));
        }
    }
    // 6. Return out.
    Ok(String::from_string(agent, out, gc).into())
}

/// ### [23.3.3.1 ValidateUint8Array ( ta )](https://tc39.es/ecma262/#sec-validateuint8array)
fn validate_uint8_array<'a>(
    agent: &mut Agent,
    ta: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, ()> {
    // 1. Perform ? RequireInternalSlot(ta, [[TypedArrayName]]).
    // 2. If ta.[[TypedArrayName]] is not "Uint8Array", throw a TypeError exception.
    // 3. Return unused.
    match ta {
        Value::Uint8Array(_) => Ok(()),
        #[cfg(feature = "shared-array-buffer")]
        Value::SharedUint8Array(_) => Ok(()),
        _ => Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Expected this to be a Uint8Array",
            gc,
        )),
    }
}

fn byte_length<'a>(agent: &mut Agent, ta: Value, gc: NoGcScope<'a, '_>) -> JsResult<'a, usize> {
    let ta_record = validate_typed_array(agent, ta, Ordering::SeqCst, gc)?;
    Ok(ta_record.typed_array_length(agent))
}

/// ### [23.3.3.2 GetUint8ArrayBytes ( ta )](https://tc39.es/ecma262/#sec-getuint8arraybytes)
fn bytes<'a>(agent: &'a Agent, ta: Value<'a>) -> Cow<'a, [u8]> {
    match ta {
        Value::Uint8Array(ta) => Cow::Borrowed(ta.as_slice(agent)),
        #[cfg(feature = "shared-array-buffer")]
        Value::SharedUint8Array(ta) => {
            let slice = ta.as_slice(agent);
            let mut bytes = vec![0; slice.len()];
            slice.copy_into_slice(&mut bytes);
            Cow::Owned(bytes)
        }
        _ => unreachable!(),
    }
}

fn require_string<'a>(
    agent: &mut Agent,
    string: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, String<'a>> {
    String::try_from(string.bind(gc)).map_err(|_| {
        agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Expected a string to decode",
            gc,
        )
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Alphabet {
    Base64,
    Base64Url,
}
trivially_bindable!(Alphabet);

impl Alphabet {
    const LAST_DIGITS: [[u8; 2]; 2] = [*b"+/", *b"-_"];

    fn digit(self, value: u32) -> char {
        let value = (value & 0x3F) as u8;
        char::from(match value {
            0..26 => b'A' + value,
            26..52 => b'a' + value - 26,
            52..62 => b'0' + value - 52,
            _ => Self::LAST_DIGITS[self as usize][usize::from(value) - 62],
        })
    }

    fn value(self, digit: u8) -> Option<u32> {
        let value = match digit {
            b'A'..=b'Z' => digit - b'A',
            b'a'..=b'z' => digit - b'a' + 26,
            b'0'..=b'9' => digit - b'0' + 52,
            _ => {
                let last = &Self::LAST_DIGITS[self as usize];
                62 + last.iter().position(|last| *last == digit)? as u8
            }
        };
        Some(value.into())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LastChunkHandling {
    Loose,
    Strict,
    StopBeforePartial,
}
trivially_bindable!(LastChunkHandling);

/// ### [7.3.35 GetOptionsObject ( options )](https://tc39.es/ecma262/#sec-getoptionsobject)
///
/// `None` stands for an object without any options.
fn options_object<'a>(
    agent: &mut Agent,
    options: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, Option<Object<'a>>> {
    // 1. If options is undefined, then
    if options.is_undefined() {
        // a. Return OrdinaryObjectCreate(null).
        return Ok(None);
    }
    // 2. If options is an Object, then
    //    a. Return options.
    // 3. Throw a TypeError exception.
    Object::try_from(options.bind(gc)).map(Some).map_err(|_| {
        agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Options must be an object",
            gc,
        )
    })
}

/// ### [7.3.37 GetStringOption ( options, propertyKey, typeMismatchHandling, allowedValues, defaultValue )](https://tc39.es/ecma262/#sec-getstringoption)
///
/// The value of `typeMismatchHandling` is `reject`, and that of `defaultValue`
/// the first one of the allowed values.
fn string_option<'gc, T: Copy>(
    agent: &mut Agent,
    options: &Scoped<Object>,
    property_key: PropertyKey<'static>,
    allowed_values: &[(&str, T)],
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, T> {
    // 1. Let value be ? Get(options, propertyKey).
    let options = options.get(agent);
    let value = get(agent, options, property_key, gc.reborrow()).unbind()?;
    let gc = gc.into_nogc();
    let value = value.bind(gc);
    // 2. Return ? ValidateStringOption(value, typeMismatchHandling, allowedValues, defaultValue).
    if value.is_undefined() {
        return Ok(allowed_values[0].1);
    }
    String::try_from(value)
        .ok()
        .and_then(|value| {
            let value = value.as_str(agent)?;
            allowed_values
                .iter()
                .find(|(allowed, _)| *allowed == value)
                .map(|(_, option)| *option)
        })
        .ok_or_else(|| {
            let names: Vec<_> = allowed_values
                .iter()
                .map(|(allowed, _)| format!("\"{allowed}\""))
                .collect();
            let property_key = property_key.as_display(agent);
            let message = format!("Option {property_key} must be one of {}", names.join(", "));
            agent.throw_exception(ExceptionType::TypeError, message, gc)
        })
}

fn alphabet_option<'gc>(
    agent: &mut Agent,
    options: &Scoped<Object>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Alphabet> {
    string_option(
        agent,
        options,
        BUILTIN_STRING_MEMORY.alphabet.to_property_key(),
        &[
            ("base64", Alphabet::Base64),
            ("base64url", Alphabet::Base64Url),
        ],
        gc,
    )
}

fn decoding_options<'gc>(
    agent: &mut Agent,
    options: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, (Alphabet, LastChunkHandling)> {
    let Some(options) = options_object(agent, options, gc.nogc()).unbind()? else {
        return Ok((Alphabet::Base64, LastChunkHandling::Loose));
    };
    let options = options.scope(agent, gc.nogc());
    let alphabet = alphabet_option(agent, &options, gc.reborrow()).unbind()?;
    let last_chunk_handling = string_option(
        agent,
        &options,
        BUILTIN_STRING_MEMORY.lastChunkHandling.to_property_key(),
        &[
            ("loose", LastChunkHandling::Loose),
            ("strict", LastChunkHandling::Strict),
            ("stop-before-partial", LastChunkHandling::StopBeforePartial),
        ],
        gc,
    )?;
    Ok((alphabet, last_chunk_handling))
}

/// The result of FromBase64 and FromHex.
#[derive(Debug, PartialEq, Eq)]
struct Decoded {
    read: usize,
    bytes: Vec<u8>,
    /// The message of the SyntaxError that ended the decoding.
    error: Option<&'static str>,
}

fn decode(agent: &Agent, string: String, decode: impl FnOnce(CodeUnits<'_>) -> Decoded) -> Decoded {
    decode(string.code_units_(agent, &mut [0; 7]))
}

fn create_from_decoded<'gc>(
    agent: &mut Agent,
    result: Decoded,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    // 1. If result.[[Error]] is not none, then
    if let Some(error) = result.error {
        // a. Throw result.[[Error]].
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::SyntaxError,
            error,
            gc.into_nogc(),
        ));
    }
    // 2. Let resultLength be the number of elements in result.[[Bytes]].
    let result_length = result.bytes.len();
    // 3. Let ta be ? AllocateTypedArray("Uint8Array", %Uint8Array%, "%Uint8Array.prototype%", resultLength).
    let uint8_array = agent.current_realm_record().intrinsics().uint8_array();
    let ta = allocate_typed_array::<u8>(agent, uint8_array.into(), Some(result_length), gc)?;
    // 4. Assert: ta.[[ViewedArrayBuffer]].[[ArrayBufferByteLength]] is the number of elements in result.[[Bytes]].
    // 5. Set the value at each index of ta.[[ViewedArrayBuffer]].[[ArrayBufferData]] to the value at the corresponding index of result.[[Bytes]].
    ta.as_mut_slice(agent).copy_from_slice(&result.bytes);
    // 6. Return ta.
    Ok(ta.into())
}

fn set_from_decoded<'gc>(
    agent: &mut Agent,
    into: Value,
    result: Decoded,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    // 1. Let bytes be result.[[Bytes]].
    let Decoded { read, bytes, error } = result;
    // 2. Let written be the number of elements in bytes.
    let written = bytes.len();
    // 3. NOTE: Decoding does not invoke any user code, so the ArrayBuffer backing into cannot have been detached or shrunk.
    // 4. Assert: written ≤ byteLength.
    // 5. Perform SetUint8ArrayBytes(into, bytes).
    match into {
        Value::Uint8Array(ta) => ta.as_mut_slice(agent)[..written].copy_from_slice(&bytes),
        #[cfg(feature = "shared-array-buffer")]
        Value::SharedUint8Array(ta) => {
            // Note: another thread can only have made the buffer longer.
            ta.as_slice(agent).slice_to(written).copy_from_slice(&bytes);
        }
        _ => unreachable!(),
    }
    // 6. If result.[[Error]] is not none, then
    if let Some(error) = error {
        // a. Throw result.[[Error]].
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::SyntaxError,
            error,
            gc,
        ));
    }
    // 7. Let resultObj be OrdinaryObjectCreate(%Object.prototype%).
    let result_obj =
        ordinary_object_create_with_intrinsics(agent, ProtoIntrinsics::Object, None, gc);
    // 8. Perform ! CreateDataPropertyOrThrow(resultObj, "read", 𝔽(result.[[Read]])).
    // 9. Perform ! CreateDataPropertyOrThrow(resultObj, "written", 𝔽(written)).
    for (key, value) in [("read", read), ("written", written)] {
        unwrap_try(try_create_data_property_or_throw(
            agent,
            result_obj,
            String::from_small_string(key).to_property_key(),
            Number::try_from(value).unwrap().into(),
            None,
            gc,
        ));
    }
    // 10. Return resultObj.
    Ok(result_obj.into())
}

/// ### [23.3.3.4 SkipAsciiWhitespace ( string, index )](https://tc39.es/ecma262/#sec-skipasciiwhitespace)
fn skip_ascii_whitespace<T: Copy + TryInto<u8>>(string: &[T], index: usize) -> usize {
    index
        + string[index..]
            .iter()
            .take_while(|unit| {
                (**unit)
                    .try_into()
                    .is_ok_and(|unit: u8| unit.is_ascii_whitespace())
            })
            .count()
}

/// ### [23.3.3.7 FromBase64 ( string, alphabet, lastChunkHandling \[ , maxLength \] )](https://tc39.es/ecma262/#sec-frombase64)
fn decode_base64<T: Copy + TryInto<u8>>(
    string: &[T],
    alphabet: Alphabet,
    last_chunk_handling: LastChunkHandling,
    max_length: usize,
) -> Decoded {
    let length = string.len();
    // 4. Let read be 0.
    let mut read = 0;
    // 5. Let bytes be a new empty List.
    let mut bytes = Vec::with_capacity((length / 4 * 3 + 2).min(max_length));
    // 3. If maxLength = 0, then
    if max_length == 0 {
        // a. Return the Record { [[Read]]: 0, [[Bytes]]: « », [[Error]]: none }.
        return Decoded {
            read,
            bytes,
            error: None,
        };
    }
    // 6. Let chunk be the empty String.
    // Note: these are the values of its characters.
    let mut chunk = 0;
    // 7. Let chunkLength be 0.
    let mut chunk_length = 0;
    // 8. Let index be 0.
    let mut index = 0;
    // 10. Repeat,
    let error = loop {
        // a. Assert: The number of elements in bytes is evenly divisible by 3.
        // b. Set index to SkipAsciiWhitespace(string, index).
        index = skip_ascii_whitespace(string, index);
        // c. If index = length, then
        if index == length {
            // i. If chunkLength > 0, then
            if chunk_length > 0 {
                match last_chunk_handling {
                    // 1. If lastChunkHandling is "stop-before-partial", then
                    //    a. Return the Record { [[Read]]: read, [[Bytes]]: bytes, [[Error]]: none }.
                    LastChunkHandling::StopBeforePartial => break None,
                    // 2. If lastChunkHandling is "strict", then return a SyntaxError.
                    LastChunkHandling::Strict => {
                        break Some("The last chunk of the base64 text needs padding");
                    }
                    // 4. If chunkLength = 1, then return a SyntaxError.
                    LastChunkHandling::Loose if chunk_length == 1 => {
                        break Some("The base64 text ends with a single character");
                    }
                    // 5. Set bytes to the list-concatenation of bytes and ! DecodeFinalBase64Chunk(chunk, false).
                    LastChunkHandling::Loose => {
                        push_final_base64_chunk(&mut bytes, chunk, chunk_length);
                    }
                }
            }
            // ii. Return the Record { [[Read]]: length, [[Bytes]]: bytes, [[Error]]: none }.
            read = length;
            break None;
        }
        // d. Let char be the substring of string from index to index + 1.
        let char = string[index].try_into().ok();
        // e. Set index to index + 1.
        index += 1;
        // f. If char is "=", then
        if char == Some(b'=') {
            // i. If chunkLength < 2, then return a SyntaxError.
            if chunk_length < 2 {
                break Some("The base64 text has padding at the wrong place");
            }
            // ii. Set index to SkipAsciiWhitespace(string, index).
            index = skip_ascii_whitespace(string, index);
            // iii. If chunkLength = 2, then
            if chunk_length == 2 {
                // 1. If index = length, then
                if index == length {
                    // a. If lastChunkHandling is "stop-before-partial", then
                    //    i. Return the Record { [[Read]]: read, [[Bytes]]: bytes, [[Error]]: none }.
                    // b. Return a SyntaxError.
                    break (last_chunk_handling != LastChunkHandling::StopBeforePartial)
                        .then_some("The base64 text has incomplete padding");
                }
                // 2. Set char to the substring of string from index to index + 1.
                // 3. If char is "=", then
                if string[index].try_into().ok() == Some(b'=') {
                    // a. Set index to SkipAsciiWhitespace(string, index + 1).
                    index = skip_ascii_whitespace(string, index + 1);
                }
            }
            // iv. If index < length, then return a SyntaxError.
            if index < length {
                break Some("The base64 text has characters after its padding");
            }
            // v. If lastChunkHandling is "strict", let throwOnExtraBits be true; else let throwOnExtraBits be false.
            // vi. Let decodeResult be Completion(DecodeFinalBase64Chunk(chunk, throwOnExtraBits)).
            // vii. If decodeResult is an abrupt completion, then return its error.
            let extra_bits = if chunk_length == 2 { 0xF } else { 0x3 };
            if last_chunk_handling == LastChunkHandling::Strict && chunk & extra_bits != 0 {
                break Some("The last chunk of the base64 text has extra bits");
            }
            // viii. Set bytes to the list-concatenation of bytes and ! decodeResult.
            push_final_base64_chunk(&mut bytes, chunk, chunk_length);
            // ix. Return the Record { [[Read]]: length, [[Bytes]]: bytes, [[Error]]: none }.
            read = length;
            break None;
        }
        // g. If alphabet is "base64url", then "+" and "/" are a SyntaxError, and "-" and "_" stand for them.
        // h. If the sole code unit of char is not an element of the standard base64 alphabet, then return a SyntaxError.
        let Some(value) = char.and_then(|char| alphabet.value(char)) else {
            break Some("The base64 text has an invalid character");
        };
        // i. Let remaining be maxLength - the number of elements in bytes.
        let remaining = max_length - bytes.len();
        // j. If remaining = 1 and chunkLength = 2, or if remaining = 2 and chunkLength = 3, then
        if remaining == 1 && chunk_length == 2 || remaining == 2 && chunk_length == 3 {
            // i. Return the Record { [[Read]]: read, [[Bytes]]: bytes, [[Error]]: none }.
            break None;
        }
        // k. Set chunk to the string-concatenation of chunk and char.
        chunk = chunk << 6 | value;
        // l. Set chunkLength to the length of chunk.
        chunk_length += 1;
        // m. If chunkLength = 4, then
        if chunk_length == 4 {
            // i. Set bytes to the list-concatenation of bytes and DecodeFullLengthBase64Chunk(chunk).
            let [_, chunk_bytes @ ..] = chunk.to_be_bytes();
            bytes.extend_from_slice(&chunk_bytes);
            // ii. Set chunk to the empty String.
            chunk = 0;
            // iii. Set chunkLength to 0.
            chunk_length = 0;
            // iv. Set read to index.
            read = index;
            // v. If the number of elements in bytes = maxLength, then
            if bytes.len() == max_length {
                // 1. Return the Record { [[Read]]: read, [[Bytes]]: bytes, [[Error]]: none }.
                break None;
            }
        }
    };
    Decoded { read, bytes, error }
}

/// ### [23.3.3.5 DecodeFinalBase64Chunk ( chunk, throwOnExtraBits )](https://tc39.es/ecma262/#sec-decodefinalbase64chunk)
fn push_final_base64_chunk(bytes: &mut Vec<u8>, chunk: u32, chunk_length: usize) {
    let [_, chunk_bytes @ ..] = (chunk << (6 * (4 - chunk_length))).to_be_bytes();
    bytes.extend_from_slice(&chunk_bytes[..chunk_length - 1]);
}

fn encode_base64(bytes: &[u8], alphabet: Alphabet, omit_padding: bool) -> std::string::String {
    let mut out = std::string::String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut chunk_bytes = [0; 4];
        chunk_bytes[1..=chunk.len()].copy_from_slice(chunk);
        let value = u32::from_be_bytes(chunk_bytes);
        for digit in 0..4 {
            if digit <= chunk.len() {
                out.push(alphabet.digit(value >> (18 - 6 * digit)));
            } else if !omit_padding {
                out.push('=');
            }
        }
    }
    out
}

/// ### [23.3.3.8 FromHex ( string \[ , maxLength \] )](https://tc39.es/ecma262/#sec-fromhex)
fn decode_hex<T: Copy + TryInto<u8>>(string: &[T], max_length: usize) -> Decoded {
    // 2. Let length be the length of string.
    let length = string.len();
    // 3. Let bytes be a new empty List.
    let mut bytes = Vec::with_capacity((length / 2).min(max_length));
    // 4. Let read be 0.
    // 5. If length modulo 2 ≠ 0, then return a SyntaxError.
    if !length.is_multiple_of(2) {
        return Decoded {
            read: 0,
            bytes,
            error: Some("The hexadecimal text has an odd length"),
        };
    }
    // 6. Repeat, while read < length and the number of elements in bytes < maxLength,
    let digit = |unit: T| char::from(unit.try_into().ok()?).to_digit(16);
    let mut error = None;
    for &[high, low] in string.as_chunks().0.iter().take(max_length) {
        // a. Let hexits be the substring of string from read to read + 2.
        // b. If hexits contains any code units which are not in "0123456789abcdefABCDEF", then return a SyntaxError.
        let (Some(high), Some(low)) = (digit(high), digit(low)) else {
            error = Some("The hexadecimal text has an invalid character");
            break;
        };
        // c. Set read to read + 2.
        // d. Let byte be the integer value represented by hexits in base-16 notation, using the letters A through F and a through f for digits with values 10 through 15.
        // e. Append byte to bytes.
        bytes.push((high << 4 | low) as u8);
    }
    // 7. Return the Record { [[Read]]: read, [[Bytes]]: bytes, [[Error]]: none }.
    Decoded {
        read: 2 * bytes.len(),
        bytes,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HANDLINGS: [LastChunkHandling; 3] = [
        LastChunkHandling::Loose,
        LastChunkHandling::Strict,
        LastChunkHandling::StopBeforePartial,
    ];

    #[test]
    fn every_length_is_decoded_as_it_was_encoded() {
        let bytes: Vec<u8> = (0..=255).map(|byte: u8| byte.wrapping_mul(167)).collect();
        for length in 0..bytes.len() {
            let bytes = &bytes[..length];
            for alphabet in [Alphabet::Base64, Alphabet::Base64Url] {
                let text = encode_base64(bytes, alphabet, false);
                assert_eq!(text.len(), length.div_ceil(3) * 4);
                for handling in HANDLINGS {
                    let decoded = decode_base64(text.as_bytes(), alphabet, handling, usize::MAX);
                    assert_eq!((decoded.read, decoded.error), (text.len(), None));
                    assert_eq!(decoded.bytes, bytes);
                }
                let text = encode_base64(bytes, alphabet, true);
                let units: Vec<u16> = text.encode_utf16().collect();
                let decoded = decode_base64(&units, alphabet, LastChunkHandling::Loose, usize::MAX);
                assert_eq!((decoded.read, decoded.error), (text.len(), None));
                assert_eq!(decoded.bytes, bytes);
            }
            let text: std::string::String =
                bytes.iter().map(|byte| format!("{byte:02X}")).collect();
            assert_eq!(decode_hex(text.as_bytes(), usize::MAX).bytes, bytes);
        }
    }

    #[test]
    fn a_short_array_takes_whole_chunks() {
        for (max_length, read, bytes) in [
            (0, 0, &[][..]),
            (1, 0, &[]),
            (2, 0, &[]),
            (3, 4, &[0, 1, 2]),
            (4, 4, &[0, 1, 2]),
            (5, 8, &[0, 1, 2, 3, 4]),
            (6, 8, &[0, 1, 2, 3, 4]),
        ] {
            let decoded = decode_base64(
                b"AAECAwQ=",
                Alphabet::Base64,
                LastChunkHandling::Loose,
                max_length,
            );
            assert_eq!(
                decoded,
                Decoded {
                    read,
                    bytes: bytes.to_vec(),
                    error: None
                }
            );
        }
    }
}
