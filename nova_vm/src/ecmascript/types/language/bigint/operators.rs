// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use num_bigint::Sign;

use super::BigInt;
use crate::{
    ecmascript::{Agent, ExceptionType, JsResult},
    engine::NoGcScope,
    heap::ArenaAccess,
};

/// Multiply a BigInt with 2<sup>amount</sup>.
pub(crate) fn shift_up<'gc>(
    agent: &mut Agent,
    x: BigInt<'gc>,
    amount: u64,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, BigInt<'gc>> {
    let bits = match x {
        BigInt::BigInt(x) => x.get(agent).bits(),
        BigInt::SmallBigInt(x) => {
            let int = x.into_i64();
            // Note: The sign bits of the result must stay sign bits.
            if int == 0 || amount < u64::from(int.unsigned_abs().leading_zeros()) {
                return Ok(BigInt::from_i64(agent, int << (amount & 0x3F)));
            }
            u64::from(u64::BITS - int.unsigned_abs().leading_zeros())
        }
    };
    if bits.saturating_add(amount) > BigInt::MAX_BITS {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::RangeError,
            "Maximum BigInt size exceeded",
            gc,
        ));
    }
    let result = match x {
        BigInt::BigInt(x) => &x.get(agent).data << amount,
        BigInt::SmallBigInt(x) => num_bigint::BigInt::from(x.into_i64()) << amount,
    };
    Ok(BigInt::from_num_bigint(agent, result))
}

/// Divide a BigInt by 2<sup>amount</sup>, rounding down.
pub(crate) fn shift_down<'gc>(agent: &mut Agent, x: BigInt<'gc>, amount: u64) -> BigInt<'gc> {
    match x {
        BigInt::BigInt(x) => {
            let data = &x.get(agent).data;
            if amount >= data.bits() {
                let is_negative = data.sign() == Sign::Minus;
                BigInt::from_i64(agent, if is_negative { -1 } else { 0 })
            } else {
                let result = data >> amount;
                BigInt::from_num_bigint(agent, result)
            }
        }
        BigInt::SmallBigInt(x) => BigInt::from_i64(agent, x.into_i64() >> amount.min(63)),
    }
}

macro_rules! bigint_bitwise_op {
    ($agent:ident, $x:ident, $y:ident, $op:expr) => {
        match ($x, $y) {
            (BigInt::BigInt(x), BigInt::BigInt(y)) => {
                BigInt::from_num_bigint($agent, $op(&x.get($agent).data, &y.get($agent).data))
            }
            // Widen the small operand. num_bigint's bitwise operators use the
            // infinite two's complement semantics the spec requires.
            (BigInt::BigInt(x), BigInt::SmallBigInt(y)) => {
                let y = num_bigint::BigInt::from(y.into_i64());
                BigInt::from_num_bigint($agent, $op(&x.get($agent).data, &y))
            }
            (BigInt::SmallBigInt(x), BigInt::BigInt(y)) => {
                let x = num_bigint::BigInt::from(x.into_i64());
                BigInt::from_num_bigint($agent, $op(&x, &y.get($agent).data))
            }
            (BigInt::SmallBigInt(x), BigInt::SmallBigInt(y)) => {
                BigInt::from_i64($agent, $op(x.into_i64(), y.into_i64()))
            }
        }
    };
}
pub(crate) use bigint_bitwise_op;
