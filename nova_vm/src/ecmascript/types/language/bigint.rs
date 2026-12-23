// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

mod data;
mod operators;
mod small_bigint;

pub(crate) use data::*;
use operators::{bigint_bitwise_op, shift_down, shift_up};
pub use small_bigint::*;

use crate::{
    ecmascript::{
        Agent, BIGINT_DISCRIMINANT, ExceptionType, JsResult, Numeric, Primitive,
        SMALL_BIGINT_DISCRIMINANT, SmallInteger, String, Value, primitive_handle, with_radix,
    },
    engine::{Bindable, HeapRootData, HeapRootRef, NoGcScope, Rootable, bindable_handle},
    heap::{
        ArenaAccess, BaseIndex, CompactionLists, CreateHeapData, Heap, HeapMarkAndSweep,
        WorkQueues, arena_vec_access,
    },
};
use core::{cmp::Ordering, ops::Neg};
use num_bigint::{Sign, TryFromBigIntError};
use num_traits::ToPrimitive;
use std::ops::{BitAnd, BitOr, BitXor};

/// ### [6.1.6.2 The BigInt Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-bigint-type)
///
/// Primitive BigInt value allocated on the heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct HeapBigInt<'a>(BaseIndex<'a, BigIntHeapData>);
primitive_handle!(HeapBigInt, BigInt);
arena_vec_access!(HeapBigInt, BigIntHeapData, bigints, BigIntHeapData);

impl<'a> From<HeapBigInt<'a>> for BigInt<'a> {
    fn from(value: HeapBigInt<'a>) -> Self {
        Self::BigInt(value)
    }
}

impl<'a> TryFrom<BigInt<'a>> for HeapBigInt<'a> {
    type Error = ();

    fn try_from(value: BigInt<'a>) -> Result<Self, Self::Error> {
        match value {
            BigInt::BigInt(b) => Ok(b),
            _ => Err(()),
        }
    }
}

impl From<SmallBigInt> for BigInt<'static> {
    fn from(value: SmallBigInt) -> Self {
        Self::SmallBigInt(value)
    }
}

impl<'a> TryFrom<BigInt<'a>> for SmallBigInt {
    type Error = ();

    fn try_from(value: BigInt<'a>) -> Result<Self, Self::Error> {
        match value {
            BigInt::SmallBigInt(b) => Ok(b),
            _ => Err(()),
        }
    }
}

impl TryFrom<&num_bigint::BigInt> for SmallBigInt {
    type Error = ();

    fn try_from(value: &num_bigint::BigInt) -> Result<Self, Self::Error> {
        let value = i64::try_from(value).map_err(|_| ())?;
        SmallBigInt::try_from(value)
    }
}

/// ### [6.1.6.2 The BigInt Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-bigint-type)
///
/// The BigInt type represents an integer value. The value may be any size and
/// is not limited to a particular bit-width. Generally, where not otherwise
/// noted, operations are designed to return exact mathematically-based
/// answers. For binary operations, BigInts act as two's complement binary
/// strings, with negative numbers treated as having bits set infinitely to the
/// left.
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum BigInt<'a> {
    /// Unlimited size integer data on the heap. Accessing the data can only be
    /// done through the Agent.
    BigInt(HeapBigInt<'a>) = BIGINT_DISCRIMINANT,
    /// 56-bit signed integer on the stack.
    SmallBigInt(SmallBigInt) = SMALL_BIGINT_DISCRIMINANT,
}

#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub(crate) enum BigIntRootRepr {
    SmallBigInt(SmallBigInt) = SMALL_BIGINT_DISCRIMINANT,
    HeapRef(HeapRootRef) = 0x80,
}

impl<'a> BigInt<'a> {
    /// Returns `true` if the BigInt's value is 0n.
    pub fn is_zero(self, agent: &Agent) -> bool {
        match self {
            BigInt::BigInt(b) => {
                // Zero BigInts should never be heap allocated.
                debug_assert!(b.get(agent).bits() != 0);
                false
            }
            BigInt::SmallBigInt(b) => b.is_zero(),
        }
    }

    /// Returns the `0n` value.
    pub const fn zero() -> Self {
        Self::SmallBigInt(SmallBigInt::zero())
    }

    /// The largest number of bits that a BigInt can have. The specification
    /// sets no limit; this is the one that V8 uses.
    pub(crate) const MAX_BITS: u64 = 1 << 30;

    /// Convert to the Number that is closest to this BigInt.
    pub(crate) fn to_f64(self, agent: &Agent) -> f64 {
        match self {
            // Values over the f64 range are converted to an infinity.
            BigInt::BigInt(b) => b.get(agent).data.to_f64().unwrap(),
            BigInt::SmallBigInt(b) => b.into_i64() as f64,
        }
    }

    /// Compare the mathematical values of this BigInt and a Number. Returns
    /// None if the Number is NaN.
    pub(crate) fn partial_cmp_f64(self, agent: &Agent, other: f64) -> Option<Ordering> {
        match self {
            BigInt::BigInt(b) => b.get(agent).partial_cmp(&other),
            BigInt::SmallBigInt(b) => {
                if other.is_nan() {
                    return None;
                }
                // The conversion saturates, and all SmallBigInts are well
                // within the bounds of i64.
                let int = other.trunc();
                b.into_i64()
                    .cmp(&(int as i64))
                    .then_with(|| int.total_cmp(&other))
                    .into()
            }
        }
    }

    /// Create a new BigInt from an i64.
    #[inline]
    pub fn from_i64(agent: &mut Agent, value: i64) -> Self {
        if let Ok(result) = SmallBigInt::try_from(value) {
            Self::SmallBigInt(result)
        } else {
            agent.heap.create(BigIntHeapData { data: value.into() })
        }
    }

    /// Create a new BigInt from a u64.
    #[inline]
    pub fn from_u64(agent: &mut Agent, value: u64) -> Self {
        if let Ok(result) = SmallBigInt::try_from(value) {
            Self::SmallBigInt(result)
        } else {
            agent.heap.create(BigIntHeapData { data: value.into() })
        }
    }

    /// Create a new BigInt from an i128.
    #[inline]
    pub fn from_i128(agent: &mut Agent, value: i128, gc: NoGcScope<'a, '_>) -> Self {
        if let Ok(result) = SmallBigInt::try_from(value) {
            Self::SmallBigInt(result)
        } else {
            agent
                .heap
                .create(BigIntHeapData { data: value.into() })
                .bind(gc)
        }
    }

    /// Create a new BigInt from a u128.
    #[inline]
    pub fn from_u128(agent: &mut Agent, value: u128, gc: NoGcScope<'a, '_>) -> Self {
        if let Ok(result) = SmallBigInt::try_from(value) {
            Self::SmallBigInt(result)
        } else {
            agent
                .heap
                .create(BigIntHeapData { data: value.into() })
                .bind(gc)
        }
    }

    /// Create a new BigInt from the integral part of a finite f64.
    pub(crate) fn from_f64(agent: &mut Agent, value: f64) -> Self {
        if let Ok(result) = SmallBigInt::try_from(value) {
            Self::SmallBigInt(result)
        } else {
            Self::from_num_bigint(agent, f64_to_exact_bigint(value))
        }
    }

    /// Try to convert a BigInt into an i64.
    pub fn try_into_i64(self, agent: &Agent) -> Result<i64, TryFromBigIntError<()>> {
        match self {
            BigInt::BigInt(b) => i64::try_from(&b.get(agent).data),
            BigInt::SmallBigInt(b) => Ok(b.into_i64()),
        }
    }

    #[inline]
    pub(crate) fn from_num_bigint(agent: &mut Agent, value: num_bigint::BigInt) -> Self {
        if let Ok(result) = SmallBigInt::try_from(&value) {
            Self::SmallBigInt(result)
        } else {
            agent.heap.create(BigIntHeapData { data: value })
        }
    }

    /// Try to convert a BigInt into an i128.
    pub fn try_into_i128(self, agent: &Agent) -> Option<i128> {
        match self {
            BigInt::BigInt(b) => {
                let data = &b.get(agent).data;
                let sign = data.sign();
                let mut digits = data.iter_u64_digits();
                if digits.len() > 2 {
                    return None;
                }
                let lower = digits.next().unwrap();
                let upper = digits.next();
                if upper.is_some_and(|u| u.leading_ones() > 0) {
                    // Top bit is set, this will overflow i128
                    None
                } else {
                    let abs = ((upper.unwrap_or(0) as i128) << 64) + lower as i128;
                    if sign == Sign::Minus {
                        Some(abs.neg())
                    } else {
                        Some(abs)
                    }
                }
            }
            BigInt::SmallBigInt(b) => Some(b.into_i64() as i128),
        }
    }

    /// ### [6.1.6.2.1 BigInt::unaryMinus ( x )](https://tc39.es/ecma262/#sec-numeric-types-bigint-unaryMinus)
    ///
    /// The abstract operation BigInt::unaryMinus takes argument x (a BigInt)
    /// and returns a BigInt.
    pub(crate) fn unary_minus(agent: &mut Agent, x: Self) -> Self {
        // 1. If x is 0ℤ, return 0ℤ.
        // NOTE: This is handled with the negation below.

        // 2. Return -x.
        match x {
            // It's possible to overflow SmallBigInt limits with negation.
            BigInt::SmallBigInt(x) => Self::from_i64(agent, -x.into_i64()),
            // But it's likewise possible to "de-overflow"!
            BigInt::BigInt(x) => Self::from_num_bigint(agent, -&x.get(agent).data),
        }
    }

    /// ### [6.1.6.2.2 BigInt::bitwiseNOT ( x )](https://tc39.es/ecma262/#sec-numeric-types-bigint-bitwiseNOT)
    ///
    /// The abstract operation BigInt::bitwiseNOT takes argument x (a BigInt)
    /// and returns a BigInt. It returns the one's complement of x.
    pub(crate) fn bitwise_not(agent: &mut Agent, x: Self) -> Self {
        // 1. Return -x - 1ℤ.
        // NOTE: We can use the builtin bitwise not operations instead.
        match x {
            BigInt::SmallBigInt(x) => BigInt::SmallBigInt(!x),
            BigInt::BigInt(x) => agent.heap.create(BigIntHeapData {
                data: !&x.get(agent).data,
            }),
        }
    }

    /// ### [6.1.6.2.3 BigInt::exponentiate ( base, exponent )](https://tc39.es/ecma262/#sec-numeric-types-bigint-exponentiate)
    ///
    /// The abstract operation BigInt::exponentiate takes arguments base (a
    /// BigInt) and exponent (a BigInt) and returns either a normal completion
    /// containing a BigInt or a throw completion.
    pub(crate) fn exponentiate(
        agent: &mut Agent,
        base: Self,
        exponent: Self,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        // 1. If exponent < 0ℤ, throw a RangeError exception.
        if match exponent {
            BigInt::SmallBigInt(x) if x.into_i64() < 0 => true,
            BigInt::BigInt(x) => x.get(agent).data.sign() == Sign::Minus,
            _ => false,
        } {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "exponent must be positive",
                gc,
            ));
        }

        // 2. If base is 0ℤ and exponent is 0ℤ, return 1ℤ.
        if exponent.is_zero(agent) {
            return Ok(BigInt::SmallBigInt(1.into()));
        }
        if let BigInt::SmallBigInt(base) = base {
            // These bases can have any exponent.
            match base.into_i64() {
                0 | 1 => return Ok(BigInt::SmallBigInt(base)),
                -1 => {
                    let is_odd = exponent.lowest_u64_bits(agent) & 1 == 1;
                    return Ok(BigInt::SmallBigInt(if is_odd { base } else { 1.into() }));
                }
                _ => {}
            }
        }

        // The result has at least this many bits.
        let min_bits = |exponent: i64| {
            let base_bits = match base {
                BigInt::SmallBigInt(base) => {
                    u64::from(u64::BITS - base.into_i64().unsigned_abs().leading_zeros())
                }
                BigInt::BigInt(base) => base.get(agent).bits(),
            };
            (base_bits - 1).saturating_mul(exponent as u64)
        };
        let exponent = match exponent {
            BigInt::SmallBigInt(exponent) if min_bits(exponent.into_i64()) < Self::MAX_BITS => {
                // SAFETY: Every base has at least two bits, so the exponent
                // is less than MAX_BITS.
                unsafe { u32::try_from(exponent.into_i64()).unwrap_unchecked() }
            }
            _ => {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::RangeError,
                    "Maximum BigInt size exceeded",
                    gc,
                ));
            }
        };

        // 3. Return base raised to the power exponent.
        let result = match base {
            BigInt::SmallBigInt(base) => {
                if let Some(result) = base.into_i64().checked_pow(exponent) {
                    return Ok(Self::from_i64(agent, result));
                }
                num_bigint::BigInt::from(base.into_i64()).pow(exponent)
            }
            BigInt::BigInt(base) => base.get(agent).pow(exponent),
        };
        Ok(Self::from_num_bigint(agent, result))
    }

    /// ### [6.1.6.2.4 BigInt::multiply ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-multiply)
    ///
    /// The abstract operation BigInt::multiply takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a BigInt.
    pub(crate) fn multiply(agent: &mut Agent, x: Self, y: Self) -> Self {
        match (x, y) {
            (BigInt::SmallBigInt(x), BigInt::SmallBigInt(y)) => {
                let (x, y) = (x.into_i64(), y.into_i64());
                // Note: Perform optimistic multiplication; only a subset of
                // i54 values overflow upon multiplication.
                let (result, overflowed) = x.overflowing_mul(y);

                if overflowed {
                    // If we indeed did overflow, then we must redo the
                    // multiplication with double the bit width.
                    let result = x as i128 * y as i128;
                    agent.heap.create(BigIntHeapData {
                        data: result.into(),
                    })
                } else {
                    Self::from_i64(agent, result)
                }
            }
            (BigInt::SmallBigInt(x), BigInt::BigInt(y))
            | (BigInt::BigInt(y), BigInt::SmallBigInt(x)) => match x.into_i64() {
                // Optimise out the few special cases.
                0 => BigInt::SmallBigInt(x),
                1 => BigInt::BigInt(y),
                // Note: Multiplying by -1 can produce a stack bigint.
                x => Self::from_num_bigint(agent, x * &y.get(agent).data),
            },
            (BigInt::BigInt(x), BigInt::BigInt(y)) => agent.heap.create(BigIntHeapData {
                data: &x.get(agent).data * &y.get(agent).data,
            }),
        }
    }

    /// ### [6.1.6.2.5 BigInt::divide ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-divide)
    pub(crate) fn divide(
        agent: &mut Agent,
        x: Self,
        y: Self,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        match (x, y) {
            (BigInt::SmallBigInt(x), BigInt::SmallBigInt(y)) => {
                let y = y.into_i64();
                match y {
                    0 => Err(agent.throw_exception_with_static_message(
                        ExceptionType::RangeError,
                        "Division by zero",
                        gc,
                    )),
                    1 => Ok(BigInt::SmallBigInt(x)),
                    // Note: Dividing the smallest stack bigint by -1 produces
                    // a heap bigint.
                    y => Ok(Self::from_i64(agent, x.into_i64() / y)),
                }
            }
            (BigInt::SmallBigInt(x), BigInt::BigInt(y)) => {
                if x == SmallBigInt::zero() {
                    return Ok(Self::SmallBigInt(SmallBigInt::zero()));
                }
                Ok(Self::from_num_bigint(
                    agent,
                    x.into_i64() / &y.get(agent).data,
                ))
            }
            (BigInt::BigInt(x), BigInt::SmallBigInt(y)) => {
                let y = y.into_i64();
                match y {
                    0 => Err(agent.throw_exception_with_static_message(
                        ExceptionType::RangeError,
                        "Division by zero",
                        gc,
                    )),
                    1 => Ok(BigInt::BigInt(x)),
                    y => Ok(Self::from_num_bigint(agent, &x.get(agent).data / y)),
                }
            }
            (BigInt::BigInt(x), BigInt::BigInt(y)) => Ok(Self::from_num_bigint(
                agent,
                &x.get(agent).data / &y.get(agent).data,
            )),
        }
    }

    /// ### [6.1.6.2.6 BigInt::remainder ( n, d )](https://tc39.es/ecma262/#sec-numeric-types-bigint-remainder)
    ///
    /// The abstract operation BigInt::remainder takes arguments n (a BigInt)
    /// and d (a BigInt) and returns either a normal completion containing a
    /// BigInt or a throw completion.
    ///
    /// > NOTE: The sign of the result is the sign of the dividend.
    pub(crate) fn remainder(
        agent: &mut Agent,
        n: Self,
        d: Self,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        match (n, d) {
            (BigInt::SmallBigInt(n), BigInt::SmallBigInt(d)) => {
                if d == SmallBigInt::zero() {
                    return Err(agent.throw_exception_with_static_message(
                        ExceptionType::RangeError,
                        "Division by zero",
                        gc,
                    ));
                }
                let (n, d) = (n.into_i64(), d.into_i64());
                let result = n % d;

                Ok(BigInt::SmallBigInt(SmallBigInt::try_from(result).unwrap()))
            }
            (BigInt::SmallBigInt(n), BigInt::BigInt(d)) => Ok(Self::from_num_bigint(
                agent,
                n.into_i64() % &d.get(agent).data,
            )),
            (BigInt::BigInt(n), BigInt::SmallBigInt(d)) => {
                if d == SmallBigInt::zero() {
                    return Err(agent.throw_exception_with_static_message(
                        ExceptionType::RangeError,
                        "Division by zero",
                        gc,
                    ));
                }
                Ok(Self::SmallBigInt(
                    SmallBigInt::try_from(
                        // Remainder can never be bigger than the divisor.
                        i64::try_from(&n.get(agent).data % d.into_i64()).unwrap(),
                    )
                    .unwrap(),
                ))
            }
            (BigInt::BigInt(n), BigInt::BigInt(d)) => Ok(Self::from_num_bigint(
                agent,
                &n.get(agent).data % &d.get(agent).data,
            )),
        }
    }

    /// ### [6.1.6.2.7 BigInt::add ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-add)
    pub(crate) fn add(agent: &mut Agent, x: Self, y: Self) -> Self {
        match (x, y) {
            (BigInt::SmallBigInt(x), BigInt::SmallBigInt(y)) => {
                // Note: The result can still overflow stack bigint limits.
                // SAFETY: SmallBigInt is i54; add cannot overflow an i64.
                Self::from_i64(agent, unsafe { x.into_i64().unchecked_add(y.into_i64()) })
            }
            (BigInt::SmallBigInt(x), BigInt::BigInt(y))
            | (BigInt::BigInt(y), BigInt::SmallBigInt(x)) => match x.into_i64() {
                0 => y.into(),
                x => {
                    // Note: Adding a heap bigint and a stack bigint can
                    // produce a stack bigint if the two have opposing signs.
                    Self::from_num_bigint(agent, &y.get(agent).data + x)
                }
            },
            (BigInt::BigInt(x), BigInt::BigInt(y)) => {
                // Note: Adding two a heap bigints can produce a stack
                // bigint if the two have opposing signs.
                Self::from_num_bigint(agent, &x.get(agent).data + &y.get(agent).data)
            }
        }
    }

    /// ### [6.1.6.2.8 BigInt::subtract ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-subtract)
    pub(crate) fn subtract(agent: &mut Agent, x: Self, y: Self) -> Self {
        match (x, y) {
            (BigInt::SmallBigInt(x), BigInt::SmallBigInt(y)) => {
                // Note: The result can still overflow stack bigint limits.
                // SAFETY: SmallBigInt is i54; subtract cannot overflow an i64.
                Self::from_i64(agent, unsafe { x.into_i64().unchecked_sub(y.into_i64()) })
            }
            (BigInt::SmallBigInt(x), BigInt::BigInt(y)) => {
                // Note: Subtract can produce a stack bigint.
                Self::from_num_bigint(agent, x.into_i64() - y.get(agent).data.clone())
            }
            (BigInt::BigInt(x), BigInt::SmallBigInt(y)) => match y.into_i64() {
                0 => BigInt::BigInt(x),
                y => {
                    // Note: Subtract can produce a stack bigint.
                    Self::from_num_bigint(agent, &x.get(agent).data - y)
                }
            },
            (BigInt::BigInt(x), BigInt::BigInt(y)) => {
                // Note: Subtract can produce a stack bigint.
                Self::from_num_bigint(agent, &x.get(agent).data - &y.get(agent).data)
            }
        }
    }

    /// ### [6.1.6.2.9 BigInt::leftShift ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-leftShift)
    ///
    /// The abstract operation BigInt::leftShift takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a BigInt.
    ///
    /// > NOTE: Semantics here should be equivalent to a bitwise shift, treating
    /// > the BigInt as an infinite length string of binary two's complement digits.
    pub(crate) fn left_shift(
        agent: &mut Agent,
        x: Self,
        y: Self,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        // 1. If y < 0ℤ, then
        //    a. Return ℤ(floor(ℝ(x) / 2**(-ℝ(y)))).
        // 2. Return ℤ(ℝ(x) × 2**ℝ(y)).
        let (is_down, amount) = y.shift_amount(agent);
        if is_down {
            Ok(shift_down(agent, x, amount))
        } else {
            shift_up(agent, x, amount, gc)
        }
    }

    /// ### [6.1.6.2.10 BigInt::signedRightShift ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-signedRightShift)
    ///
    /// The abstract operation BigInt::signedRightShift takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a BigInt.
    pub(crate) fn signed_right_shift(
        agent: &mut Agent,
        x: Self,
        y: Self,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        // 1. Return BigInt::leftShift(x, -y).
        let (is_up, amount) = y.shift_amount(agent);
        if is_up {
            shift_up(agent, x, amount, gc)
        } else {
            Ok(shift_down(agent, x, amount))
        }
    }

    /// Returns `true` if the BigInt is negative, and its magnitude. Magnitudes
    /// that don't fit are cut down to `u64::MAX`: no BigInt has that many bits.
    fn shift_amount(self, agent: &Agent) -> (bool, u64) {
        match self {
            BigInt::BigInt(b) => {
                let data = &b.get(agent).data;
                (
                    data.sign() == Sign::Minus,
                    data.magnitude().to_u64().unwrap_or(u64::MAX),
                )
            }
            BigInt::SmallBigInt(b) => {
                let int = b.into_i64();
                (int.is_negative(), int.unsigned_abs())
            }
        }
    }

    /// Take the BigInt modulo 2<sup>64</sup>.
    pub(crate) fn lowest_u64_bits(self, agent: &Agent) -> u64 {
        match self {
            BigInt::BigInt(b) => {
                let data = &b.get(agent).data;
                let bits = data.iter_u64_digits().next().unwrap_or(0);
                if data.sign() == Sign::Minus {
                    bits.wrapping_neg()
                } else {
                    bits
                }
            }
            BigInt::SmallBigInt(b) => b.into_i64() as u64,
        }
    }

    /// ### [6.1.6.2.11 BigInt::unsignedRightShift ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-unsignedRightShift)
    ///
    /// The abstract operation BigInt::unsignedRightShift takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a throw completion.
    pub(crate) fn unsigned_right_shift(
        agent: &mut Agent,
        _x: Self,
        _y: Self,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "BigInts have no unsigned right shift, use >> instead",
            gc,
        ))
    }

    /// ### [6.1.6.2.12 BigInt::lessThan ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-lessThan)
    ///
    /// The abstract operation BigInt::lessThan takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a Boolean.
    pub(crate) fn less_than<T>(agent: &'a T, x: Self, y: Self) -> bool
    where
        HeapBigInt<'a>: ArenaAccess<T, Output = BigIntHeapData>,
    {
        // 1. If ℝ(x) < ℝ(y), return true; otherwise return false.
        match (x, y) {
            // A heap bigint is further from zero than any stack bigint.
            (BigInt::BigInt(x), BigInt::SmallBigInt(_)) => x.get(agent).data.sign() == Sign::Minus,
            (BigInt::SmallBigInt(_), BigInt::BigInt(y)) => y.get(agent).data.sign() == Sign::Plus,
            (BigInt::BigInt(b1), BigInt::BigInt(b2)) => b1.get(agent).data < b2.get(agent).data,
            (BigInt::SmallBigInt(b1), BigInt::SmallBigInt(b2)) => b1.into_i64() < b2.into_i64(),
        }
    }

    /// ### [6.1.6.2.13 BigInt::equal ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-equal)
    ///
    /// The abstract operation BigInt::equal takes arguments x (a BigInt) and y
    /// (a BigInt) and returns a Boolean.
    pub(crate) fn equal<T>(agent: &'a T, x: Self, y: Self) -> bool
    where
        HeapBigInt<'a>: ArenaAccess<T, Output = BigIntHeapData>,
    {
        // 1. If ℝ(x) = ℝ(y), return true; otherwise return false.
        match (x, y) {
            (BigInt::BigInt(x), BigInt::BigInt(y)) => {
                x == y || x.get(agent).data == y.get(agent).data
            }
            (BigInt::SmallBigInt(x), BigInt::SmallBigInt(y)) => x == y,
            _ => false,
        }
    }

    /// ### [6.1.6.2.18 BigInt::bitwiseAND ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-bitwiseAND)
    ///
    /// The abstract operation BigInt::bitwiseAND takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a BigInt.
    pub(crate) fn bitwise_and(agent: &mut Agent, x: Self, y: Self) -> Self {
        bigint_bitwise_op!(agent, x, y, BitAnd::bitand)
    }

    /// ### [6.1.6.2.19 BigInt::bitwiseXOR ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-bitwiseXOR)
    ///
    /// The abstract operation BigInt::bitwiseXOR takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a BigInt.
    pub(crate) fn bitwise_xor(agent: &mut Agent, x: Self, y: Self) -> Self {
        bigint_bitwise_op!(agent, x, y, BitXor::bitxor)
    }

    /// ### [6.1.6.2.20 BigInt::bitwiseOR ( x, y )](https://tc39.es/ecma262/#sec-numeric-types-bigint-bitwiseOR)
    ///
    /// The abstract operation BigInt::bitwiseOR takes arguments x (a BigInt)
    /// and y (a BigInt) and returns a BigInt.
    pub(crate) fn bitwise_or(agent: &mut Agent, x: Self, y: Self) -> Self {
        bigint_bitwise_op!(agent, x, y, BitOr::bitor)
    }

    // ### [6.1.6.2.21 BigInt::toString ( x, radix )](https://tc39.es/ecma262/#sec-numeric-types-bigint-tostring)
    pub(crate) fn to_string_radix_n<'gc>(
        agent: &mut Agent,
        x: Self,
        radix: u32,
        gc: NoGcScope<'gc, '_>,
    ) -> String<'gc> {
        String::from_string(
            agent,
            match x {
                BigInt::SmallBigInt(x) => with_radix!(
                    radix,
                    lexical::to_string_with_options::<_, RADIX>(
                        x.into_i64(),
                        &lexical::write_integer_options::STANDARD,
                    )
                )
                .to_ascii_lowercase(),
                BigInt::BigInt(x) => x.get(agent).to_str_radix(radix),
            },
            gc,
        )
    }

    // ### [6.1.6.2.21 BigInt::toString ( x, radix )](https://tc39.es/ecma262/#sec-numeric-types-bigint-tostring)
    pub(crate) fn to_string_radix_10<'gc>(
        agent: &mut Agent,
        x: Self,
        gc: NoGcScope<'gc, '_>,
    ) -> String<'gc> {
        String::from_string(
            agent,
            match x {
                BigInt::SmallBigInt(x) => x.into_i64().to_string(),
                BigInt::BigInt(x) => x.get(agent).to_string(),
            },
            gc,
        )
    }
}

bindable_handle!(BigInt);

// Note: SmallInteger can be a number or BigInt.
// Hence there are no further impls here.
impl From<SmallInteger> for BigInt<'static> {
    fn from(value: SmallInteger) -> Self {
        BigInt::SmallBigInt(value.into())
    }
}

impl<'a> TryFrom<Value<'a>> for BigInt<'a> {
    type Error = ();
    fn try_from(value: Value<'a>) -> Result<Self, Self::Error> {
        match value {
            Value::BigInt(x) => Ok(Self::BigInt(x)),
            Value::SmallBigInt(x) => Ok(Self::SmallBigInt(x)),
            _ => Err(()),
        }
    }
}

impl<'a> TryFrom<Primitive<'a>> for BigInt<'a> {
    type Error = ();
    fn try_from(value: Primitive<'a>) -> Result<Self, Self::Error> {
        match value {
            Primitive::BigInt(x) => Ok(Self::BigInt(x)),
            Primitive::SmallBigInt(x) => Ok(Self::SmallBigInt(x)),
            _ => Err(()),
        }
    }
}

impl<'a> TryFrom<Numeric<'a>> for BigInt<'a> {
    type Error = ();
    fn try_from(value: Numeric<'a>) -> Result<Self, Self::Error> {
        match value {
            Numeric::BigInt(x) => Ok(Self::BigInt(x)),
            Numeric::SmallBigInt(x) => Ok(Self::SmallBigInt(x)),
            _ => Err(()),
        }
    }
}

impl<'a> From<BigInt<'a>> for Primitive<'a> {
    fn from(value: BigInt<'a>) -> Self {
        match value {
            BigInt::BigInt(x) => Self::BigInt(x.unbind()),
            BigInt::SmallBigInt(x) => Self::SmallBigInt(x),
        }
    }
}

impl<'a> From<BigInt<'a>> for Numeric<'a> {
    fn from(value: BigInt<'a>) -> Self {
        match value {
            BigInt::BigInt(x) => Self::BigInt(x),
            BigInt::SmallBigInt(x) => Self::SmallBigInt(x),
        }
    }
}

impl<'a> From<BigInt<'a>> for Value<'a> {
    fn from(value: BigInt<'a>) -> Self {
        match value {
            BigInt::BigInt(x) => Value::BigInt(x),
            BigInt::SmallBigInt(x) => Value::SmallBigInt(x),
        }
    }
}

macro_rules! impl_value_from_n {
    ($size: ty) => {
        impl From<$size> for BigInt<'static> {
            fn from(value: $size) -> Self {
                BigInt::SmallBigInt(SmallBigInt::from(value))
            }
        }
    };
}

impl_value_from_n!(u8);
impl_value_from_n!(i8);
impl_value_from_n!(u16);
impl_value_from_n!(i16);
impl_value_from_n!(u32);
impl_value_from_n!(i32);

impl<'a> CreateHeapData<BigIntHeapData, BigInt<'a>> for Heap {
    fn create(&mut self, data: BigIntHeapData) -> BigInt<'a> {
        self.bigints.push(data);
        self.alloc_counter += core::mem::size_of::<BigIntHeapData>();
        BigInt::BigInt(HeapBigInt(BaseIndex::last(&self.bigints)))
    }
}

impl HeapMarkAndSweep for HeapBigInt<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.bigints.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.bigints.shift_index(&mut self.0);
    }
}

impl Rootable for BigInt<'_> {
    type RootRepr = BigIntRootRepr;

    #[inline]
    fn to_root_repr(value: Self) -> Result<Self::RootRepr, HeapRootData> {
        match value {
            Self::BigInt(heap_big_int) => Err(HeapRootData::from(heap_big_int)),
            Self::SmallBigInt(small_big_int) => Ok(Self::RootRepr::SmallBigInt(small_big_int)),
        }
    }

    #[inline]
    fn from_root_repr(value: &Self::RootRepr) -> Result<Self, HeapRootRef> {
        match *value {
            Self::RootRepr::SmallBigInt(small_big_int) => Ok(Self::SmallBigInt(small_big_int)),
            Self::RootRepr::HeapRef(heap_root_ref) => Err(heap_root_ref),
        }
    }

    #[inline]
    fn from_heap_ref(heap_ref: HeapRootRef) -> Self::RootRepr {
        Self::RootRepr::HeapRef(heap_ref)
    }

    #[inline]
    fn from_heap_data(heap_data: HeapRootData) -> Option<Self> {
        match heap_data {
            HeapRootData::BigInt(heap_big_int) => Some(Self::BigInt(heap_big_int)),
            _ => None,
        }
    }
}
