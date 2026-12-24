// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{Calendar, PlainTime, options::ToStringRoundingOptions};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Field, Hour, JsError, JsResult, Microsecond,
        Millisecond, Minute, Nanosecond, Needed, Object, Realm, Second, TemporalOptions, Value,
        as_u8, as_u16,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        construct_temporal, create_temporal, get_overflow_option, integer_argument,
        parse_time_text, prepare_calendar_fields, require_new_target,
        require_partial_temporal_object, require_string, require_temporal, temporal_constructor,
        temporal_function, temporal_object, temporal_result, temporal_text, temporal_value,
        throw_value_of, to_temporal_duration,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [4 Temporal.PlainTime Objects](https://tc39.es/proposal-temporal/#sec-temporal-plaintime-objects)
    ///
    /// A Temporal.PlainTime object is an Object that contains integers
    /// corresponding to a particular hour, minute, second, millisecond,
    /// microsecond, and nanosecond.
    TemporalPlainTime, PlainTime, PlainTimeRecord, plain_times, PlainTime
);

/// ### [4.5.6 ToTemporalTime ( item, optional options )](https://tc39.es/proposal-temporal/#sec-temporal-totemporaltime)
pub(crate) fn to_temporal_time<'gc>(
    agent: &mut Agent,
    item: Value,
    options: Option<&Scoped<Value<'static>>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, PlainTime> {
    // 2. If item is an Object, then
    if let Ok(object) = Object::try_from(item) {
        // a. If item has an [[InitializedTemporalTime]] internal slot, then
        // b. If item has an [[InitializedTemporalDateTime]] internal slot, then
        // c. If item has an [[InitializedTemporalZonedDateTime]] internal slot, then
        let time = match object {
            Object::PlainTime(object) => Some(object.get(agent).value),
            Object::PlainDateTime(object) => Some(object.get(agent).value.to_plain_time()),
            Object::ZonedDateTime(object) => Some(object.get(agent).value.to_plain_time()),
            _ => None,
        };
        if let Some(time) = time {
            // i. Let resolvedOptions be ? GetOptionsObject(options).
            // ii. Perform ? GetTemporalOverflowOption(resolvedOptions).
            get_overflow_option(agent, options, gc)?;
            return Ok(time);
        }
        let object = object.scope(agent, gc.nogc());
        // d. Let result be ? ToTemporalTimeRecord(item).
        let fields = prepare_calendar_fields(
            agent,
            &Calendar::ISO,
            &object,
            Field::TIME,
            Needed::One,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // e. Let resolvedOptions be ? GetOptionsObject(options).
        // f. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
        // g. Set result to ? RegulateTime(result.[[Hour]], result.[[Minute]],
        //    result.[[Second]], result.[[Millisecond]], result.[[Microsecond]],
        //    result.[[Nanosecond]], overflow).
        let time = PlainTime::from_partial(fields.time.regulate(overflow), Some(overflow));
        return temporal_value(agent, time, gc.into_nogc());
    }
    // 3. Else,
    // a. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item, "a time", gc.nogc()).unbind()?;
    // b. Let parseResult be ? ParseISODateTime(item, « TemporalTimeString »).
    let time = parse_time_text(text.as_bytes(agent), PlainTime::from_utf8);
    let time = temporal_value(agent, time, gc.nogc()).map_err(JsError::unbind)?;
    // e. Let resolvedOptions be ? GetOptionsObject(options).
    // f. Perform ? GetTemporalOverflowOption(resolvedOptions).
    get_overflow_option(agent, options, gc)?;
    // 4. Return ! CreateTemporalTime(result).
    Ok(time)
}

/// ### [4.5.7 ToTimeRecordOrMidnight ( item )](https://tc39.es/proposal-temporal/#sec-temporal-totimerecordormidnight)
///
/// The result is None for midnight.
pub(crate) fn to_time_or_midnight<'gc>(
    agent: &mut Agent,
    item: Value,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<PlainTime>> {
    // 1. If item is undefined, return MidnightTimeRecord().
    if item.is_undefined() {
        return Ok(None);
    }
    // 2. Let plainTime be ? ToTemporalTime(item).
    // 3. Return plainTime.[[Time]].
    to_temporal_time(agent, item, None, gc).map(Some)
}

/// ### [4.5.18 AddDurationToTime ( operation, temporalTime, temporalDurationLike )](https://tc39.es/proposal-temporal/#sec-temporal-adddurationtotime)
fn add_duration_to_time<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let time: PlainTime =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Let duration be ? ToTemporalDuration(temporalDurationLike).
    let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. If operation is subtract, set duration to CreateNegatedTemporalDuration(duration).
    // 4. Let result be AddTime(temporalTime.[[Time]], internalDuration.[[Time]]).
    // 5. Return ! CreateTemporalTime(result).
    let result = if IS_ADD {
        time.add(&duration)
    } else {
        time.subtract(&duration)
    };
    temporal_result(agent, result, gc)
}

/// ### [4.5.17 DifferenceTemporalPlainTime ( operation, temporalTime, other, options )](https://tc39.es/proposal-temporal/#sec-temporal-differencetemporalplaintime)
fn difference_temporal_plain_time<'gc, const IS_UNTIL: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let time: PlainTime =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalTime(other).
    let other = to_temporal_time(agent, args.get(0).unbind(), None, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. Let resolvedOptions be ? GetOptionsObject(options).
    let options = options.get(agent);
    let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
    // 3. Let settings be ? GetDifferenceSettings(operation, resolvedOptions, time, « »,
    //    nanosecond, hour).
    let settings = options
        .difference_settings(agent, gc.reborrow())
        .map_err(JsError::unbind)?;
    let result = if IS_UNTIL {
        time.until(&other, settings)
    } else {
        time.since(&other, settings)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(
    TemporalPlainTimeConstructor,
    TemporalPlainTime,
    PlainTime,
    0
);
temporal_function!(
    TemporalPlainTimeFrom,
    from,
    1,
    TemporalPlainTimeConstructor::from
);
temporal_function!(
    TemporalPlainTimeCompare,
    compare,
    2,
    TemporalPlainTimeConstructor::compare
);

impl TemporalPlainTimeConstructor {
    /// ### [4.1.1 Temporal.PlainTime ( [ hour [ , minute [ , second [ , millisecond [ , microsecond [ , nanosecond ] ] ] ] ] ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<PlainTime>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let args = [0, 1, 2, 3, 4, 5].map(|index| args.get(index).scope(agent, gc.nogc()));
        // 2. - 7. If hour is undefined, set hour to 0; else set hour to ?
        //    ToIntegerWithTruncation(hour). The same for the other arguments.
        let mut fields = [0.0; 6];
        for (field, argument) in fields.iter_mut().zip(&args) {
            *field = integer_argument(agent, argument, gc.reborrow()).map_err(JsError::unbind)?;
        }
        let [hour, minute, second, millisecond, microsecond, nanosecond] = fields;
        // 8. If IsValidTime(hour, minute, second, millisecond, microsecond, nanosecond) is false,
        //    throw a RangeError exception.
        // 9. Let time be CreateTimeRecord(hour, minute, second, millisecond, microsecond,
        //    nanosecond).
        let time = PlainTime::try_new(
            as_u8(hour),
            as_u8(minute),
            as_u8(second),
            as_u16(millisecond),
            as_u16(microsecond),
            as_u16(nanosecond),
        );
        // 10. Return ? CreateTemporalTime(time, NewTarget).
        construct_temporal(agent, time, new_target.get(agent), gc)
    }

    /// ### [4.2.2 Temporal.PlainTime.from ( item [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalTime(item, options).
        let options = args.get(1).scope(agent, gc.nogc());
        let time = to_temporal_time(agent, args.get(0).unbind(), Some(&options), gc.reborrow())
            .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, time, gc.into_nogc()))
    }

    /// ### [4.2.3 Temporal.PlainTime.compare ( one, two )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalTime(one).
        let one = to_temporal_time(agent, args.get(0).unbind(), None, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalTime(two).
        let two = to_temporal_time(agent, two.get(agent), None, gc).map_err(JsError::unbind)?;
        // 3. Return 𝔽(CompareTimeRecord(one.[[Time]], two.[[Time]])).
        Ok(Value::from(one.cmp(&two) as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_plain_time_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(3)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalPlainTimeFrom>()
            .with_builtin_function_property::<TemporalPlainTimeCompare>()
            .build();
    }
}

type Prototype = TemporalPlainTimePrototype;
temporal_function!(Add, add, 1, add_duration_to_time::<true>);
temporal_function!(Subtract, subtract, 1, add_duration_to_time::<false>);
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(Until, until, 1, difference_temporal_plain_time::<true>);
temporal_function!(Since, since, 1, difference_temporal_plain_time::<false>);
temporal_function!(Round, round, 1, Prototype::round);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);

pub(crate) struct TemporalPlainTimePrototype;

impl TemporalPlainTimePrototype {
    /// ### [4.3.11 Temporal.PlainTime.prototype.with ( temporalTimeLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let time: PlainTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If ? IsPartialTemporalObject(temporalTimeLike) is false, throw a TypeError exception.
        let fields = require_partial_temporal_object(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let partialTime be ? ToTemporalTimeRecord(temporalTimeLike, partial).
        let fields = prepare_calendar_fields(
            agent,
            &Calendar::ISO,
            &fields,
            Field::TIME,
            Needed::One,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 17. Let resolvedOptions be ? GetOptionsObject(options).
        // 18. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
        // 19. Let result be ? RegulateTime(hour, minute, second, millisecond, microsecond,
        //     nanosecond, overflow).
        // 20. Return ! CreateTemporalTime(result).
        let result = time.with(fields.time.regulate(overflow), Some(overflow));
        temporal_result(agent, result, gc)
    }

    /// ### [4.3.14 Temporal.PlainTime.prototype.round ( roundTo )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.prototype.round)
    fn round<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let time: PlainTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If roundTo is undefined, throw a TypeError exception.
        // 4. If roundTo is a String, then set roundTo to an object with the property
        //    smallestUnit.
        // 5. Else, set roundTo to ? GetOptionsObject(roundTo).
        let name = BUILTIN_STRING_MEMORY.smallestUnit;
        let options = TemporalOptions::with_text(agent, args.get(0), name, gc.nogc())
            .map_err(JsError::unbind)?;
        // 7. Let roundingIncrement be ? GetRoundingIncrementOption(roundTo).
        // 8. Let roundingMode be ? GetRoundingModeOption(roundTo, half-expand).
        // 9. Let smallestUnit be ? GetTemporalUnitValuedOption(roundTo, "smallestUnit",
        //    required).
        let options = options
            .rounding(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 14. Let result be RoundTime(plainTime.[[Time]], roundingIncrement, smallestUnit,
        //     roundingMode).
        // 15. Return ! CreateTemporalTime(result).
        temporal_result(agent, time.round(options), gc)
    }

    /// ### [4.3.15 Temporal.PlainTime.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let time: PlainTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalTime(other).
        let other = to_temporal_time(agent, args.get(0).unbind(), None, gc)?;
        // 4. If CompareTimeRecord(plainTime.[[Time]], other.[[Time]]) = 0, return true.
        // 5. Return false.
        Ok(Value::from(time == other))
    }

    /// ### [4.3.16 Temporal.PlainTime.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let time: PlainTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 5. Let digits be ? GetTemporalFractionalSecondDigitsOption(resolvedOptions).
        // 6. Let roundingMode be ? GetRoundingModeOption(resolvedOptions, trunc).
        // 7. Let smallestUnit be ? GetTemporalUnitValuedOption(resolvedOptions, "smallestUnit",
        //    unset).
        let options = options
            .seconds_text(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 12. Return TimeRecordToString(roundResult, precision.[[Precision]]).
        temporal_text(agent, time.to_ixdtf_string(options), gc)
    }

    /// ### [4.3.18 Temporal.PlainTime.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let time: PlainTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Return TimeRecordToString(plainTime.[[Time]], auto).
        let text = time.to_ixdtf_string(ToStringRoundingOptions::default());
        temporal_text(agent, text, gc)
    }

    /// ### [4.3.19 Temporal.PlainTime.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaintime.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<PlainTime>(agent, "Temporal.PlainTime.compare", gc)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_plain_time_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_plain_time();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(19)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_PlainTime.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<Hour<PlainTime>>()
            .with_builtin_function_getter_property::<Minute<PlainTime>>()
            .with_builtin_function_getter_property::<Second<PlainTime>>()
            .with_builtin_function_getter_property::<Millisecond<PlainTime>>()
            .with_builtin_function_getter_property::<Microsecond<PlainTime>>()
            .with_builtin_function_getter_property::<Nanosecond<PlainTime>>()
            .with_builtin_function_property::<Add>()
            .with_builtin_function_property::<Subtract>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<Until>()
            .with_builtin_function_property::<Since>()
            .with_builtin_function_property::<Round>()
            .with_builtin_function_property::<Equals>()
            .with_builtin_function_property::<ToString>()
            .with_builtin_function_property::<ToLocaleString>()
            .with_builtin_function_property::<ToJSON>()
            .with_builtin_function_property::<ValueOf>()
            .build();
    }
}
