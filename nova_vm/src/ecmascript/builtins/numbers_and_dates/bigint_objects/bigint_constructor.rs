// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use num_bigint::Sign;

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, BigInt, Builtin,
        BuiltinIntrinsicConstructor, ExceptionType, JsResult, Number, Object, PreferredType, Realm,
        String, Value, builders::BuiltinFunctionBuilder, to_big_int, to_big_int_primitive,
        to_index, to_primitive,
    },
    engine::{Bindable, GcScope, Scopable},
    heap::{ArenaAccess, IntrinsicConstructorIndexes},
};

/// ### [21.1.2.1 BigInt ( value )](https://tc39.es/ecma262/#sec-bigint-constructor)
pub(crate) struct BigIntConstructor;

impl Builtin for BigIntConstructor {
    const BEHAVIOUR: Behaviour = Behaviour::Constructor(Self::constructor);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.BigInt;
}
impl BuiltinIntrinsicConstructor for BigIntConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::BigInt;
}

struct BigIntAsIntN;
impl Builtin for BigIntAsIntN {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(BigIntConstructor::as_int_n);
    const LENGTH: u8 = 2;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.asIntN;
}
struct BigIntAsUintN;
impl Builtin for BigIntAsUintN {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(BigIntConstructor::as_uint_n);
    const LENGTH: u8 = 2;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.asUintN;
}

impl BigIntConstructor {
    /// ### [21.2.1.1 BigInt ( value )](https://tc39.es/ecma262/#sec-bigint-constructor-number-value)
    fn constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        arguments: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let value = arguments.get(0).bind(gc.nogc());

        // 1. If NewTarget is not undefined,
        if new_target.is_some() {
            // throw a TypeError exception.
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "BigInt is not a constructor",
                gc.into_nogc(),
            ));
        }
        // 2. Let prim be ? ToPrimitive(value, number).
        let prim = to_primitive(
            agent,
            value.unbind(),
            Some(PreferredType::Number),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        // 3. If prim is a Number,
        if let Ok(prim) = Number::try_from(prim) {
            // return ? NumberToBigInt(prim).
            if !prim.is_integer_(agent) {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::RangeError,
                    "Can't convert number to BigInt because it isn't an integer",
                    gc.into_nogc(),
                ));
            }

            let prim = prim.into_f64_(agent);
            Ok(BigInt::from_f64(agent, prim).into())
        } else {
            // 4. Otherwise, return ? ToBigInt(prim).
            to_big_int_primitive(agent, prim.unbind(), gc.into_nogc()).map(|result| result.into())
        }
    }

    /// ### [21.2.2.1 BigInt.asIntN ( bits, bigint )](https://tc39.es/ecma262/#sec-bigint.asintn)
    fn as_int_n<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let bits = arguments.get(0).bind(gc.nogc());
        let bigint = arguments.get(1).scope(agent, gc.nogc());
        // 1. Set bits to ? ToIndex(bits).
        let bits = to_index(agent, bits.unbind(), gc.reborrow()).unbind()? as u64;
        // 2. Set bigint to ? ToBigInt(bigint).
        let bigint = to_big_int(agent, bigint.get(agent), gc.reborrow()).unbind()?;
        let bigint = bigint.bind(gc.into_nogc());
        // 3. Let mod be ℝ(bigint) modulo 2**bits.
        // 4. If mod ≥ 2**(bits - 1), return ℤ(mod - 2**bits); otherwise return
        //    ℤ(mod).
        match bits {
            0 => Ok(BigInt::zero().into()),
            1..=64 => {
                let unused = 64 - bits;
                let modulo = (bigint.lowest_u64_bits(agent) << unused) as i64 >> unused;
                Ok(BigInt::from_i64(agent, modulo).into())
            }
            _ => match bigint {
                BigInt::BigInt(int) if int.get(agent).bits() >= bits => {
                    let modulo = modulo_power_of_two(&int.get(agent).data, bits);
                    let modulo = if modulo.bit(bits - 1) {
                        modulo - (num_bigint::BigInt::from(1) << bits)
                    } else {
                        modulo
                    };
                    Ok(BigInt::from_num_bigint(agent, modulo).into())
                }
                // The value is in the range already.
                _ => Ok(bigint.into()),
            },
        }
    }

    /// ### [21.2.2.2 BigInt.asUintN ( bits, bigint )](https://tc39.es/ecma262/#sec-bigint.asuintn)
    fn as_uint_n<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let bits = arguments.get(0).bind(gc.nogc());
        let bigint = arguments.get(1).scope(agent, gc.nogc());
        // 1. Set bits to ? ToIndex(bits).
        let bits = to_index(agent, bits.unbind(), gc.reborrow()).unbind()? as u64;
        // 2. Set bigint to ? ToBigInt(bigint).
        let bigint = to_big_int(agent, bigint.get(agent), gc.reborrow()).unbind()?;
        let gc = gc.into_nogc();
        let bigint = bigint.bind(gc);
        // 3. Return ℤ(ℝ(bigint) modulo 2**bits).
        if bits == 0 {
            return Ok(BigInt::zero().into());
        }
        if bits <= 64 {
            let modulo = bigint.lowest_u64_bits(agent) & (u64::MAX >> (64 - bits));
            return Ok(BigInt::from_u64(agent, modulo).into());
        }
        let int = match bigint {
            BigInt::BigInt(int) => int.get(agent).data.clone(),
            BigInt::SmallBigInt(int) => int.into_i64().into(),
        };
        if int.sign() != Sign::Minus && int.bits() <= bits {
            // The value is in the range already.
            return Ok(bigint.into());
        }
        if bits > BigInt::MAX_BITS {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Maximum BigInt size exceeded",
                gc,
            ));
        }
        let modulo = modulo_power_of_two(&int, bits);
        Ok(BigInt::from_num_bigint(agent, modulo).into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let big_int_prototype = intrinsics.big_int_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<BigIntConstructor>(agent, realm)
            .with_property_capacity(3)
            .with_builtin_function_property::<BigIntAsIntN>()
            .with_builtin_function_property::<BigIntAsUintN>()
            .with_prototype_property(big_int_prototype.into())
            .build();
    }
}

/// Take a BigInt modulo 2<sup>bits</sup>.
fn modulo_power_of_two(int: &num_bigint::BigInt, bits: u64) -> num_bigint::BigInt {
    // Note: The bitwise operators of num_bigint treat negative values as two's
    // complement with infinitely many sign bits, as the specification does.
    let mask = (num_bigint::BigInt::from(1) << bits) - 1;
    int & mask
}
