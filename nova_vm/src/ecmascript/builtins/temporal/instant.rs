// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    Instant,
    options::{RoundingMode, ToStringRoundingOptions},
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, EpochMilliseconds, EpochNanosecondsOf,
        JsError, JsResult, Object, PreferredType, Realm, TemporalOptions, Value,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        construct_temporal, create_temporal, parse_date_text, require_new_target, require_string,
        require_temporal, seconds_text_options, temporal_constructor, temporal_function,
        temporal_object, temporal_result, temporal_text, temporal_value, throw_range_error,
        throw_value_of, to_big_int, to_number, to_primitive, to_temporal_duration,
        to_temporal_time_zone,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [8 Temporal.Instant Objects](https://tc39.es/proposal-temporal/#sec-temporal-instant-objects)
    ///
    /// A Temporal.Instant object is an Object referencing a fixed point in time
    /// with nanoseconds precision.
    TemporalInstant, Instant, InstantRecord, instants, Instant
);

/// ### [8.5.3 ToTemporalInstant ( item )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalinstant)
fn to_temporal_instant<'gc>(
    agent: &mut Agent,
    item: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Instant> {
    // 1. If item is an Object, then
    // a. If item has an [[InitializedTemporalInstant]] or [[InitializedTemporalZonedDateTime]]
    //    internal slot, then
    // i. Return ! CreateTemporalInstant(item.[[EpochNanoseconds]]).
    match item {
        Value::Instant(object) => return Ok(object.get(agent).value),
        Value::ZonedDateTime(object) => return Ok(object.get(agent).value.to_instant()),
        _ => {}
    }
    // b. NOTE: This use of ToPrimitive allows Instant-like objects to be converted.
    // c. Set item to ? ToPrimitive(item, string).
    let item = to_primitive(agent, item, Some(PreferredType::String), gc.reborrow()).unbind()?;
    let gc = gc.into_nogc();
    // 2. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item.into(), "a point in time", gc)?;
    // 3. Let parsed be ? ParseISODateTime(item, « TemporalInstantString »).
    // 12. Return ! CreateTemporalInstant(epochNanoseconds).
    let instant = parse_date_text(text.as_bytes(agent), Instant::from_utf8);
    temporal_value(agent, instant, gc)
}

/// The argument of the functions that take the nanoseconds since the epoch.
///
/// The checks that follow refuse any number that doesn't fit into the result.
pub(crate) fn epoch_nanoseconds<'gc>(
    agent: &mut Agent,
    argument: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, i128> {
    let number = to_big_int(agent, argument, gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    Ok(number.try_into_i128(agent).unwrap_or(i128::MAX))
}

/// ### [8.5.10 AddDurationToInstant ( operation, instant, temporalDurationLike )](https://tc39.es/proposal-temporal/#sec-temporal-adddurationtoinstant)
fn add_duration_to_instant<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let instant: Instant =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Let duration be ? ToTemporalDuration(temporalDurationLike).
    let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. If operation is subtract, set duration to CreateNegatedTemporalDuration(duration).
    // 4. If TemporalUnitCategory(largestUnit) is date, throw a RangeError exception.
    // 6. Let ns be ? AddInstant(instant.[[EpochNanoseconds]], internalDuration.[[Time]]).
    // 7. Return ! CreateTemporalInstant(ns).
    let result = if IS_ADD {
        instant.add(&duration)
    } else {
        instant.subtract(&duration)
    };
    temporal_result(agent, result, gc)
}

/// ### [8.5.9 DifferenceTemporalInstant ( operation, instant, other, options )](https://tc39.es/proposal-temporal/#sec-temporal-differencetemporalinstant)
fn difference_temporal_instant<'gc, const IS_UNTIL: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let instant: Instant =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalInstant(other).
    let other =
        to_temporal_instant(agent, args.get(0).unbind(), gc.reborrow()).map_err(JsError::unbind)?;
    // 2. Let resolvedOptions be ? GetOptionsObject(options).
    let options = options.get(agent);
    let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
    // 3. Let settings be ? GetDifferenceSettings(operation, resolvedOptions, time, « »,
    //    nanosecond, second).
    let settings = options
        .difference_settings(agent, gc.reborrow())
        .map_err(JsError::unbind)?;
    let result = if IS_UNTIL {
        instant.until(&other, settings)
    } else {
        instant.since(&other, settings)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(TemporalInstantConstructor, TemporalInstant, Instant, 1);
temporal_function!(
    TemporalInstantFrom,
    from,
    1,
    TemporalInstantConstructor::from
);
temporal_function!(
    TemporalInstantFromEpochMilliseconds,
    fromEpochMilliseconds,
    1,
    TemporalInstantConstructor::from_epoch_milliseconds
);
temporal_function!(
    TemporalInstantFromEpochNanoseconds,
    fromEpochNanoseconds,
    1,
    TemporalInstantConstructor::from_epoch_nanoseconds
);
temporal_function!(
    TemporalInstantCompare,
    compare,
    2,
    TemporalInstantConstructor::compare
);

impl TemporalInstantConstructor {
    /// ### [8.1.1 Temporal.Instant ( epochNanoseconds )](https://tc39.es/proposal-temporal/#sec-temporal.instant)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<Instant>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        // 2. Let epochNanoseconds be ? ToBigInt(epochNanoseconds).
        let nanoseconds = epoch_nanoseconds(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 3. If IsValidEpochNanoseconds(epochNanoseconds) is false, throw a RangeError exception.
        // 4. Return ? CreateTemporalInstant(epochNanoseconds, NewTarget).
        construct_temporal(
            agent,
            Instant::try_new(nanoseconds),
            new_target.get(agent),
            gc,
        )
    }

    /// ### [8.2.2 Temporal.Instant.from ( item )](https://tc39.es/proposal-temporal/#sec-temporal.instant.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalInstant(item).
        let instant = to_temporal_instant(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, instant, gc.into_nogc()))
    }

    /// ### [8.2.3 Temporal.Instant.fromEpochMilliseconds ( epochMilliseconds )](https://tc39.es/proposal-temporal/#sec-temporal.instant.fromepochmilliseconds)
    fn from_epoch_milliseconds<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Set epochMilliseconds to ? ToNumber(epochMilliseconds).
        let milliseconds = to_number(agent, args.get(0).unbind(), gc.reborrow())
            .unbind()?
            .into_f64(agent);
        // 2. Set epochMilliseconds to ? NumberToBigInt(epochMilliseconds).
        if milliseconds.fract() != 0.0 || !milliseconds.is_finite() {
            return throw_range_error(
                agent,
                format!("{milliseconds} is not an integer"),
                gc.into_nogc(),
            );
        }
        // 3. Let epochNanoseconds be epochMilliseconds × ℤ(10**6).
        // 4. If IsValidEpochNanoseconds(epochNanoseconds) is false, throw a RangeError exception.
        // 5. Return ! CreateTemporalInstant(epochNanoseconds).
        temporal_result(
            agent,
            Instant::from_epoch_milliseconds(milliseconds as i64),
            gc,
        )
    }

    /// ### [8.2.4 Temporal.Instant.fromEpochNanoseconds ( epochNanoseconds )](https://tc39.es/proposal-temporal/#sec-temporal.instant.fromepochnanoseconds)
    fn from_epoch_nanoseconds<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Set epochNanoseconds to ? ToBigInt(epochNanoseconds).
        let nanoseconds = epoch_nanoseconds(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. If IsValidEpochNanoseconds(epochNanoseconds) is false, throw a RangeError exception.
        // 3. Return ! CreateTemporalInstant(epochNanoseconds).
        temporal_result(agent, Instant::try_new(nanoseconds), gc)
    }

    /// ### [8.2.5 Temporal.Instant.compare ( one, two )](https://tc39.es/proposal-temporal/#sec-temporal.instant.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalInstant(one).
        let one = to_temporal_instant(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalInstant(two).
        let two = to_temporal_instant(agent, two.get(agent), gc).map_err(JsError::unbind)?;
        // 3. Return 𝔽(CompareEpochNanoseconds(one.[[EpochNanoseconds]],
        //    two.[[EpochNanoseconds]])).
        Ok(Value::from(one.as_i128().cmp(&two.as_i128()) as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_instant_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(5)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalInstantFrom>()
            .with_builtin_function_property::<TemporalInstantFromEpochMilliseconds>()
            .with_builtin_function_property::<TemporalInstantFromEpochNanoseconds>()
            .with_builtin_function_property::<TemporalInstantCompare>()
            .build();
    }
}

type Prototype = TemporalInstantPrototype;
temporal_function!(Add, add, 1, add_duration_to_instant::<true>);
temporal_function!(Subtract, subtract, 1, add_duration_to_instant::<false>);
temporal_function!(Until, until, 1, difference_temporal_instant::<true>);
temporal_function!(Since, since, 1, difference_temporal_instant::<false>);
temporal_function!(Round, round, 1, Prototype::round);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);
temporal_function!(
    ToZonedDateTimeISO,
    toZonedDateTimeISO,
    1,
    Prototype::to_zoned_date_time_iso
);

pub(crate) struct TemporalInstantPrototype;

impl TemporalInstantPrototype {
    /// ### [8.3.9 Temporal.Instant.prototype.round ( roundTo )](https://tc39.es/proposal-temporal/#sec-temporal.instant.prototype.round)
    fn round<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let instant: Instant =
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
        // 18. Let roundedNs be RoundTemporalInstant(instant.[[EpochNanoseconds]],
        //     roundingIncrement, smallestUnit, roundingMode).
        // 19. Return ! CreateTemporalInstant(roundedNs).
        temporal_result(agent, instant.round(options), gc)
    }

    /// ### [8.3.10 Temporal.Instant.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.instant.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let instant: Instant =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalInstant(other).
        let other = to_temporal_instant(agent, args.get(0).unbind(), gc)?;
        // 4. If instant.[[EpochNanoseconds]] ≠ other.[[EpochNanoseconds]], return false.
        // 5. Return true.
        Ok(Value::from(instant == other))
    }

    /// ### [8.3.11 Temporal.Instant.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.instant.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let instant: Instant =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 5. Let digits be ? GetTemporalFractionalSecondDigitsOption(resolvedOptions).
        let precision = options
            .fractional_second_digits(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let roundingMode be ? GetRoundingModeOption(resolvedOptions, trunc).
        let rounding_mode = options
            .rounding_mode(agent, RoundingMode::Trunc, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 7. Let smallestUnit be ? GetTemporalUnitValuedOption(resolvedOptions, "smallestUnit",
        //    unset).
        let smallest_unit = options
            .unit(agent, BUILTIN_STRING_MEMORY.smallestUnit, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 8. Let timeZone be ? Get(resolvedOptions, "timeZone").
        let time_zone = options
            .get(agent, BUILTIN_STRING_MEMORY.timeZone, gc.reborrow())
            .unbind()?;
        // 9. Perform ? ValidateTemporalUnitValue(smallestUnit, time).
        // 10. If smallestUnit is hour, throw a RangeError exception.
        // 12. Let precision be ToSecondsStringPrecisionRecord(smallestUnit, digits).
        let options =
            seconds_text_options(agent, precision, rounding_mode, smallest_unit, gc.nogc())
                .map_err(JsError::unbind)?;
        // 11. If timeZone is not undefined, then
        let time_zone = if time_zone.is_undefined() {
            None
        } else {
            // a. Set timeZone to ? ToTemporalTimeZoneIdentifier(timeZone).
            let time_zone = to_temporal_time_zone(agent, time_zone, gc.reborrow());
            Some(time_zone.map_err(JsError::unbind)?)
        };
        // 15. Return TemporalInstantToString(roundedInstant, timeZone, precision.[[Precision]]).
        temporal_text(agent, instant.to_ixdtf_string(time_zone, options), gc)
    }

    /// ### [8.3.13 Temporal.Instant.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.instant.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let instant: Instant =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Return TemporalInstantToString(instant, undefined, auto).
        let text = instant.to_ixdtf_string(None, ToStringRoundingOptions::default());
        temporal_text(agent, text, gc)
    }

    /// ### [8.3.14 Temporal.Instant.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.instant.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<Instant>(agent, "Temporal.Instant.compare", gc)
    }

    /// ### [8.3.15 Temporal.Instant.prototype.toZonedDateTimeISO ( timeZone )](https://tc39.es/proposal-temporal/#sec-temporal.instant.prototype.tozoneddatetimeiso)
    fn to_zoned_date_time_iso<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let instant: Instant =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set timeZone to ? ToTemporalTimeZoneIdentifier(timeZone).
        let time_zone = to_temporal_time_zone(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Return ! CreateTemporalZonedDateTime(instant.[[EpochNanoseconds]], timeZone,
        //    "iso8601").
        temporal_result(agent, instant.to_zoned_date_time_iso(time_zone), gc)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_instant_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_instant();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(15)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_Instant.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<EpochMilliseconds<Instant>>()
            .with_builtin_function_getter_property::<EpochNanosecondsOf<Instant>>()
            .with_builtin_function_property::<Add>()
            .with_builtin_function_property::<Subtract>()
            .with_builtin_function_property::<Until>()
            .with_builtin_function_property::<Since>()
            .with_builtin_function_property::<Round>()
            .with_builtin_function_property::<Equals>()
            .with_builtin_function_property::<ToString>()
            .with_builtin_function_property::<ToLocaleString>()
            .with_builtin_function_property::<ToJSON>()
            .with_builtin_function_property::<ValueOf>()
            .with_builtin_function_property::<ToZonedDateTimeISO>()
            .build();
    }
}
