// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, ExceptionType, JsResult,
        Number, PrimitiveObject, PrimitiveObjectData, PrimitiveObjectRecord, Realm, SmallInteger,
        String, Value, builders::OrdinaryObjectBuilder, to_integer_or_infinity,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable},
    heap::{ArenaAccess, HeapIndexHandle},
};

pub(crate) struct NumberPrototype;

struct NumberPrototypeToExponential;
impl Builtin for NumberPrototypeToExponential {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toExponential;

    const LENGTH: u8 = 1;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(NumberPrototype::to_exponential);
}

struct NumberPrototypeToFixed;
impl Builtin for NumberPrototypeToFixed {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toFixed;

    const LENGTH: u8 = 1;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(NumberPrototype::to_fixed);
}

struct NumberPrototypeToLocaleString;
impl Builtin for NumberPrototypeToLocaleString {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toLocaleString;

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(NumberPrototype::to_locale_string);
}

struct NumberPrototypeToPrecision;
impl Builtin for NumberPrototypeToPrecision {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toPrecision;

    const LENGTH: u8 = 1;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(NumberPrototype::to_precision);
}

struct NumberPrototypeToString;
impl Builtin for NumberPrototypeToString {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toString;

    const LENGTH: u8 = 1;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(NumberPrototype::to_string);
}

struct NumberPrototypeValueOf;
impl Builtin for NumberPrototypeValueOf {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.valueOf;

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(NumberPrototype::value_of);
}

impl NumberPrototype {
    fn to_exponential<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let fraction_digits = arguments.get(0).bind(nogc);
        // Let x be ? ThisNumberValue(this value).
        let fraction_digits_is_undefined = fraction_digits.is_undefined();
        let x = this_number_value(agent, this_value, nogc)
            .unbind()?
            .scope(agent, nogc);
        // 2. Let f be ? ToIntegerOrInfinity(fractionDigits).
        let f = to_integer_or_infinity(agent, fraction_digits.unbind(), gc.reborrow()).unbind()?;
        // No GC can happen after this point.
        let gc = gc.into_nogc();
        let x = x.get(agent).bind(gc);

        // 3. Assert: If fractionDigits is undefined, then f is 0.
        debug_assert!(!fraction_digits_is_undefined || f.into_i64() == 0);
        // 4. If x is not finite, return Number::toString(x, 10).
        if !x.is_finite_(agent) {
            return Ok(Number::to_string_radix_10(agent, x, gc).into());
        }
        let f = f.into_i64();
        // 5. If f < 0 or f > 100, throw a RangeError exception.
        if !(0..=100).contains(&f) {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Fraction digits count out of range",
                gc,
            ));
        }
        let f = f as usize;

        // 6. Set x to ℝ(x).
        let x = x.into_f64_(agent);
        // 7. Let s be the empty String.
        // 8. If x < 0, then
        //    a. Set s to "-".
        //    b. Set x to -x.
        let s = if x < 0.0 { "-" } else { "" };
        let x = x.abs();
        // 9. If x = 0, then
        let (m, e) = if x == 0.0 {
            // a. Let m be the String value consisting of f + 1 occurrences of
            //    the code unit 0x0030 (DIGIT ZERO).
            // b. Let e be 0.
            ("0".repeat(f + 1), 0)
        } else if fraction_digits_is_undefined {
            // 10. Else,
            // b. Else,
            //    i. Let e, n, and ff be integers such that ff ≥ 0, 10**ff ≤ n
            //       < 10**(ff + 1), 𝔽(n × 10**(e - ff)) is 𝔽(x), and ff is as
            //       small as possible.
            let text = format!("{x:e}");
            let (digits, e) = text.split_once('e').unwrap();
            (digits.replace('.', ""), e.parse().unwrap())
        } else {
            // a. If fractionDigits is not undefined, then
            //    i. Let e and n be integers such that 10**f ≤ n < 10**(f + 1)
            //       and for which n × 10**(e - f) - x is as close to zero as
            //       possible. If there are two such sets of e and n, pick the
            //       e and n for which n × 10**(e - f) is larger.
            // c. Let m be the String value consisting of the digits of the
            //    decimal representation of n (in order, with no leading
            //    zeroes).
            decimal_digits(x, f + 1)
        };
        Ok(Value::from_string(
            agent,
            format!("{s}{}", exponential_notation(&m, e)),
            gc,
        ))
    }

    /// ### [21.1.3.3 Number.prototype.toFixed ( fractionDigits )](https://tc39.es/ecma262/#sec-number.prototype.tofixed)
    ///
    /// > NOTE 1: This method returns a String containing this Number value
    /// > represented in decimal fixed-point notation with fractionDigits
    /// > digits after the decimal point. If fractionDigits is undefined, 0 is
    /// > assumed.
    ///
    /// > NOTE 2: The output of toFixed may be more precise than toString for
    /// > some values because toString only prints enough significant digits to
    /// > distinguish the number from adjacent Number values. For example,
    /// > `(1000000000000000128).toString()` returns `"1000000000000000100"`,
    /// > while `(1000000000000000128).toFixed(0)` returns
    /// > `"1000000000000000128"`.
    fn to_fixed<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let fraction_digits = arguments.get(0).bind(nogc);
        // Let x be ? ThisNumberValue(this value).
        let x = this_number_value(agent, this_value, nogc)
            .unbind()?
            .scope(agent, nogc);
        // 2. Let f be ? ToIntegerOrInfinity(fractionDigits).
        let fraction_digits_is_undefined = fraction_digits.is_undefined();
        let f = to_integer_or_infinity(agent, fraction_digits.unbind(), gc.reborrow()).unbind()?;
        // No GC is possible after this point.
        let gc = gc.into_nogc();
        let x = x.get(agent).bind(gc);
        // 3. Assert: If fractionDigits is undefined, then f is 0.
        debug_assert!(!fraction_digits_is_undefined || f.into_i64() == 0);
        // 4. If f is not finite, throw a RangeError exception.
        if !f.is_finite() {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Fraction digits count out of range",
                gc,
            ));
        }
        let f = f.into_i64();
        // 5. If f < 0 or f > 100, throw a RangeError exception.
        if !(0..=100).contains(&f) {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Fraction digits count out of range",
                gc,
            ));
        }
        // 6. If x is not finite, return Number::toString(x, 10).
        if !x.is_finite_(agent) {
            return Ok(Number::to_string_radix_10(agent, x, gc).into());
        }
        // 7. Set x to ℝ(x).
        let x = x.into_f64_(agent);
        let mut buffer = ryu_js::Buffer::new();
        let string = buffer.format_to_fixed(x, f as u8);
        Ok(Value::from_str(agent, string, gc))
    }

    /// ### [21.1.3.4 Number.prototype.toLocaleString ( \[ reserved1 \[ , reserved2 \] \] )](https://tc39.es/ecma262/#sec-number.prototype.tolocalestring)
    ///
    /// > NOTE: the text is the one of web browsers for American English.
    /// > Locales and options need ECMA-402, which is not implemented.
    fn to_locale_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let x = this_number_value(agent, this_value, gc)?.to_real(agent);
        Ok(String::from_string(agent, locale_number_string(x), gc).into())
    }

    /// ### [21.1.3.5 Number.prototype.toPrecision ( precision )](https://tc39.es/ecma262/#sec-number.prototype.toprecision)
    ///
    /// Copied from Boa JS engine. Source https://github.com/boa-dev/boa/blob/6f1d7d11ce49040eafe54e5ff2da379be4d998c2/core/engine/src/builtins/number/mod.rs#L412
    ///
    /// Copyright (c) 2019 Jason Williams
    fn to_precision<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let precision = arguments.get(0).bind(nogc);

        // 1. Let x be ? ThisNumberValue(this value).
        let x = this_number_value(agent, this_value, nogc)
            .unbind()?
            .bind(nogc);

        // 2. If precision is undefined, return ! ToString(x).
        if precision.is_undefined() {
            // Skip: We know ToString calls Number::toString(argument, 10).
            // Note: That is not `Number.prototype.toString`, but the abstract
            // operation Number::toString.
            return Ok(Number::to_string_radix_10(agent, x.unbind(), gc.into_nogc()).into());
        }

        let x = x.scope(agent, nogc);

        // 3. Let p be ? ToIntegerOrInfinity(precision).
        let p = to_integer_or_infinity(agent, precision.unbind(), gc.reborrow()).unbind()?;
        // No GC can occur after this point.
        let gc = gc.into_nogc();

        let x = x.get(agent).bind(gc);

        // 4. If x is not finite, return Number::toString(x, 10).
        if !x.is_finite_(agent) {
            return Ok(Number::to_string_radix_10(agent, x, gc).into());
        }

        // 5. If p < 1 or p > 100, throw a RangeError exception.
        let precision = p.into_i64();
        if !(1..=100).contains(&precision) {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Precision out of range",
                gc,
            ));
        }
        let p = precision as i32;

        // 6. Set x to ℝ(x).
        let x = x.into_f64_(agent);
        // 7. Let s be the empty String.
        // 8. If x < 0, then
        //    a. Set s to the code unit 0x002D (HYPHEN-MINUS).
        //    b. Set x to -x.
        let s = if x < 0.0 { "-" } else { "" };
        let x = x.abs();
        // 9. If x = 0, then
        let (m, e) = if x == 0.0 {
            // a. Let m be the String value consisting of p occurrences of the
            //    code unit 0x0030 (DIGIT ZERO).
            // b. Let e be 0.
            ("0".repeat(p as usize), 0)
        } else {
            // 10. Else,
            // a. Let e and n be integers such that 10**(p - 1) ≤ n < 10**p and
            //    for which n × 10**(e - p + 1) - x is as close to zero as
            //    possible. If there are two such sets of e and n, pick the e
            //    and n for which n × 10**(e - p + 1) is larger.
            // b. Let m be the String value consisting of the digits of the
            //    decimal representation of n (in order, with no leading
            //    zeroes).
            decimal_digits(x, p as usize)
        };
        let m = if e < -6 || e >= p {
            // c. If e < -6 or e ≥ p, then
            exponential_notation(&m, e)
        } else if e == p - 1 {
            // 11. If e = p - 1, return the string-concatenation of s and m.
            m
        } else if e >= 0 {
            // 12. If e ≥ 0, then
            // a. Set m to the string-concatenation of the first e + 1 code
            //    units of m, the code unit 0x002E (FULL STOP), and the
            //    remaining p - (e + 1) code units of m.
            let (integer, fraction) = m.split_at(e as usize + 1);
            format!("{integer}.{fraction}")
        } else {
            // 13. Else,
            // a. Set m to the string-concatenation of the code unit 0x0030
            //    (DIGIT ZERO), the code unit 0x002E (FULL STOP), -(e + 1)
            //    occurrences of the code unit 0x0030 (DIGIT ZERO), and the
            //    String m.
            format!("0.{}{m}", "0".repeat(-(e + 1) as usize))
        };
        // 14. Return the string-concatenation of s and m.
        Ok(Value::from_string(agent, format!("{s}{m}"), gc))
    }

    /// ### [21.1.3.6 Number.prototype.toString ( \[ radix \] )](https://tc39.es/ecma262/#sec-number.prototype.tostring)
    ///
    /// > NOTE: The optional radix should be an integral Number value in the
    /// > inclusive interval from 2𝔽 to 36𝔽. If radix is undefined then 10𝔽 is
    /// > used as the value of radix.
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let x be ? ThisNumberValue(this value).
        let x = this_number_value(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        let radix = arguments.get(0).bind(gc.nogc());
        // 2. If radix is undefined, let radixMV be 10.
        if radix.is_undefined() || radix == Value::from(10u8) {
            // 5. Return Number::toString(x, 10).
            Ok(Number::to_string_radix_10(agent, x.unbind(), gc.nogc())
                .unbind()
                .into())
        } else {
            let x = x.scope(agent, gc.nogc());
            // 3. Else, let radixMV be ? ToIntegerOrInfinity(radix).
            let radix = to_integer_or_infinity(agent, radix.unbind(), gc.reborrow()).unbind()?;
            let gc = gc.into_nogc();
            // 4. If radixMV is not in the inclusive interval from 2 to 36, throw a RangeError exception.
            if !(2..=36).contains(&radix) {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::RangeError,
                    "radix must be an integer at least 2 and no greater than 36",
                    gc,
                ));
            }
            let radix = radix.into_i64() as u32;
            // 5. Return Number::toString(x, radixMV).
            Ok(Number::to_string_radix_n(agent, x.get(agent), radix, gc).into())
        }
    }

    /// ### [21.1.3.7 Number.prototype.valueOf ( )](https://tc39.es/ecma262/#sec-number.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ThisNumberValue(this value).
        this_number_value(agent, this_value, gc.into_nogc()).map(|result| result.into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.number_prototype();
        let this_base_object = intrinsics.number_prototype_backing_object();
        let number_constructor = intrinsics.number();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this_base_object)
            .with_property_capacity(7)
            .with_prototype(object_prototype)
            .with_constructor_property(number_constructor)
            .with_builtin_function_property::<NumberPrototypeToExponential>()
            .with_builtin_function_property::<NumberPrototypeToFixed>()
            .with_builtin_function_property::<NumberPrototypeToLocaleString>()
            .with_builtin_function_property::<NumberPrototypeToPrecision>()
            .with_builtin_function_property::<NumberPrototypeToString>()
            .with_builtin_function_property::<NumberPrototypeValueOf>()
            .build();

        let slot = agent
            .heap
            .primitive_objects
            .get_mut(this.get_index())
            .unwrap();
        *slot = PrimitiveObjectRecord {
            object_index: Some(this_base_object),
            data: PrimitiveObjectData::Integer(SmallInteger::zero()),
        };
    }
}

/// Round a finite and positive number to `count` decimal digits. Ties are
/// rounded up. Returns the digits and the decimal exponent of the first one.
fn decimal_digits(x: f64, count: usize) -> (std::string::String, i32) {
    // The standard library formats the exact value but rounds ties to even, so
    // that the last digits must be cut off here.
    let text = format!("{x:.*e}", count + 40);
    let (digits, exponent) = text.split_once('e').unwrap();
    let mut digits = digits.replace('.', "").into_bytes();
    let mut exponent = exponent.parse().unwrap();
    let rounds_up = digits[count] >= b'5';
    digits.truncate(count);
    if rounds_up {
        if let Some(index) = digits.iter().rposition(|digit| *digit != b'9') {
            digits[index] += 1;
            digits[index + 1..].fill(b'0');
        } else {
            digits.fill(b'0');
            digits[0] = b'1';
            exponent += 1;
        }
    }
    // SAFETY: only ASCII digits.
    let digits = unsafe { std::string::String::from_utf8_unchecked(digits) };
    (digits, exponent)
}

/// Write a number with its digits in groups of three and at most three digits
/// after the decimal point.
fn locale_number_string(x: f64) -> std::string::String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    let x = x.abs();
    if x.is_infinite() {
        return format!("{sign}∞");
    }
    if x < 0.0001 {
        return format!("{sign}0");
    }
    // The shortest digits that identify the number.
    let mut buffer = ryu_js::Buffer::new();
    let text = buffer.format_finite(x);
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    // The number of digits before the decimal point. Numbers with a negative
    // exponent are smaller than the limit above.
    let mut integer_digits =
        mantissa.find('.').unwrap_or(mantissa.len()) + exponent.parse::<usize>().unwrap_or(0);
    let mut digits = mantissa.replace('.', "").into_bytes();
    let limit = integer_digits + 3;
    if digits.len() > limit {
        let rounds_up = digits[limit] >= b'5';
        digits.truncate(limit);
        if rounds_up {
            let index = digits.iter().rposition(|digit| *digit != b'9');
            digits[index.map_or(0, |index| index + 1)..].fill(b'0');
            if let Some(index) = index {
                digits[index] += 1;
            } else {
                digits.insert(0, b'1');
                integer_digits += 1;
            }
        }
    }
    if digits.len() < integer_digits {
        digits.resize(integer_digits, b'0');
    }
    // SAFETY: only ASCII digits.
    let digits = unsafe { std::string::String::from_utf8_unchecked(digits) };
    let (integer, fraction) = digits.split_at(integer_digits);
    let fraction = fraction.trim_end_matches('0');
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{}{point}{fraction}", group_digits(integer))
}

/// Write ASCII digits in groups of three.
pub(crate) fn group_digits(digits: &str) -> std::string::String {
    let mut result = std::string::String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

/// Write digits with a decimal point after the first one, and an exponent.
fn exponential_notation(digits: &str, exponent: i32) -> std::string::String {
    let (first, rest) = digits.split_at(1);
    let point = if rest.is_empty() { "" } else { "." };
    format!("{first}{point}{rest}e{exponent:+}")
}

/// ### [21.1.3.7.1 ThisNumberValue ( value )](https://tc39.es/ecma262/#sec-thisnumbervalue)
///
/// The abstract operation ThisNumberValue takes argument value (an ECMAScript
/// language value) and returns either a normal completion containing a Number
/// or a throw completion.
#[inline(always)]
fn this_number_value<'gc>(
    agent: &mut Agent,
    value: Value,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, Number<'gc>> {
    // 1. If value is a Number, return value.
    if let Ok(value) = Number::try_from(value) {
        return Ok(value.bind(gc));
    }
    // 2. If value is an Object and value has a [[NumberData]] internal slot, then
    if let Ok(value) = PrimitiveObject::try_from(value)
        && value.is_number_object(agent)
    {
        // a. Let n be value.[[NumberData]].
        // b. Assert: n is a Number.
        let n: Number = value.get(agent).data.try_into().unwrap();
        // c. Return n.
        return Ok(n.bind(gc));
    }
    // 3. Throw a TypeError exception.
    Err(agent.throw_exception_with_static_message(ExceptionType::TypeError, "Not a Number", gc))
}
