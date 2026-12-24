// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    Duration, PlainDate, ZonedDateTime,
    fields::ZonedDateTimeFields,
    options::{
        Disambiguation, OffsetDisambiguation, Overflow, RelativeTo, RoundingMode, RoundingOptions,
        ToStringRoundingOptions,
    },
    partial::{PartialDate, PartialDuration, PartialZonedDateTime},
    provider::COMPILED_TZ_PROVIDER,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Blank, Days, ExceptionType, Field, Hours,
        JsError, JsResult, Microseconds, Milliseconds, Minutes, Months, Nanoseconds, Needed,
        Number, Object, Realm, Seconds, Sign, TemporalOptions, Value, Weeks, Years,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        construct_temporal, create_temporal, get, get_temporal_calendar_with_iso_default,
        parse_date_text, parse_duration_text, prepare_calendar_fields, require_date_fields,
        require_new_target, require_string, require_temporal, temporal_constructor,
        temporal_function, temporal_object, temporal_result, temporal_text, temporal_value,
        throw_range_error, throw_value_of, to_integer_if_integral,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [7 Temporal.Duration Objects](https://tc39.es/proposal-temporal/#sec-temporal-duration-objects)
    ///
    /// A Temporal.Duration object describes the difference in elapsed time
    /// between two other Temporal objects of the same type: Instant, PlainDate,
    /// PlainDateTime, PlainTime, PlainYearMonth, or ZonedDateTime.
    TemporalDuration, Duration, DurationRecord, durations, Duration
);

/// ### [7.5.12 ToTemporalDuration ( item )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalduration)
pub(crate) fn to_temporal_duration<'gc>(
    agent: &mut Agent,
    item: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Duration> {
    // 1. If item is an Object and item has an [[InitializedTemporalDuration]] internal slot, then
    if let Value::Duration(object) = item {
        return Ok(object.get(agent).value);
    }
    // 2. If item is not an Object, then
    if !item.is_object() {
        let gc = gc.into_nogc();
        // a. If item is not a String, throw a TypeError exception.
        let text = require_string(agent, item, "a duration", gc)?;
        // b. Return ? ParseTemporalDurationString(item).
        let duration = parse_duration_text(text.as_bytes(agent));
        return temporal_value(agent, duration, gc);
    }
    // 4. Let partial be ? ToTemporalPartialDurationRecord(item).
    let partial =
        to_temporal_partial_duration_record(agent, item, gc.reborrow()).map_err(JsError::unbind)?;
    // 15. Return ? CreateTemporalDuration(result.[[Years]], result.[[Months]], result.[[Weeks]],
    //     result.[[Days]], result.[[Hours]], result.[[Minutes]], result.[[Seconds]],
    //     result.[[Milliseconds]], result.[[Microseconds]], result.[[Nanoseconds]]).
    temporal_value(
        agent,
        Duration::from_partial_duration(partial),
        gc.into_nogc(),
    )
}

/// ### [7.5.18 ToTemporalPartialDurationRecord ( temporalDurationLike )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalpartialdurationrecord)
fn to_temporal_partial_duration_record<'gc>(
    agent: &mut Agent,
    duration: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, PartialDuration> {
    // 1. If temporalDurationLike is not an Object, throw a TypeError exception.
    let Ok(object) = Object::try_from(duration) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "the parts of a duration must be in an object",
            gc.into_nogc(),
        ));
    };
    let object = object.scope(agent, gc.nogc());
    // 2. Let result be a new partial Duration Record with each field set to undefined.
    let mut parts = [None; 10];
    // 3. NOTE: The following steps read properties and perform independent validation in
    //    alphabetical order.
    let names = [
        BUILTIN_STRING_MEMORY.days,
        BUILTIN_STRING_MEMORY.hours,
        BUILTIN_STRING_MEMORY.microseconds,
        BUILTIN_STRING_MEMORY.milliseconds,
        BUILTIN_STRING_MEMORY.minutes,
        BUILTIN_STRING_MEMORY.months,
        BUILTIN_STRING_MEMORY.nanoseconds,
        BUILTIN_STRING_MEMORY.seconds,
        BUILTIN_STRING_MEMORY.weeks,
        BUILTIN_STRING_MEMORY.years,
    ];
    for (name, part) in names.into_iter().zip(&mut parts) {
        // 4. Let days be ? Get(temporalDurationLike, "days").
        let key = name.to_property_key();
        let value = get(agent, object.get(agent), key, gc.reborrow()).unbind()?;
        // 5. If days is not undefined, set result.[[Days]] to ? ToIntegerIfIntegral(days).
        if !value.is_undefined() {
            *part = Some(duration_part(agent, value, gc.reborrow()).map_err(JsError::unbind)?);
        }
    }
    // 24. If years is undefined, and months is undefined, and weeks is undefined, and days is
    //     undefined, and hours is undefined, and minutes is undefined, and seconds is undefined,
    //     and milliseconds is undefined, and microseconds is undefined, and nanoseconds is
    //     undefined, throw a TypeError exception.
    if parts.iter().all(Option::is_none) {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "the object has none of the parts of a duration",
            gc.into_nogc(),
        ));
    }
    // 25. Return result.
    let [
        days,
        hours,
        microseconds,
        milliseconds,
        minutes,
        months,
        nanoseconds,
        seconds,
        weeks,
        years,
    ] = parts;
    Ok(PartialDuration {
        years: years.map(as_i64),
        months: months.map(as_i64),
        weeks: weeks.map(as_i64),
        days: days.map(as_i64),
        hours: hours.map(as_i64),
        minutes: minutes.map(as_i64),
        seconds: seconds.map(as_i64),
        milliseconds: milliseconds.map(as_i64),
        microseconds,
        nanoseconds,
    })
}

/// ToIntegerIfIntegral for a part of a duration.
fn duration_part<'gc>(
    agent: &mut Agent,
    value: Value,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, i128> {
    // No duration has a part that is this long, and the check for that can still
    // calculate with it.
    const TOO_LONG: i128 = 10i128.pow(30);
    to_integer_if_integral(agent, value, gc).map(|value| value.clamp(-TOO_LONG, TOO_LONG))
}

/// The larger parts of a duration, of which this type can hold more than a
/// valid duration has.
fn as_i64(value: i128) -> i64 {
    value.clamp(i64::MIN.into(), i64::MAX.into()) as i64
}

/// ### [13.19 GetTemporalRelativeToOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalrelativetooption)
fn get_temporal_relative_to_option<'gc>(
    agent: &mut Agent,
    options: &TemporalOptions,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<RelativeTo>> {
    // 1. Let value be ? Get(options, "relativeTo").
    let value = options
        .get(agent, BUILTIN_STRING_MEMORY.relativeTo, gc.reborrow())
        .unbind()?;
    // 2. If value is undefined, return the Record { [[PlainRelativeTo]]: undefined,
    //    [[ZonedRelativeTo]]: undefined }.
    if value.is_undefined() {
        return Ok(None);
    }
    // 6. Else,
    let Ok(object) = Object::try_from(value) else {
        // a. If value is not a String, throw a TypeError exception.
        let gc = gc.into_nogc();
        let text = require_string(agent, value, "relativeTo", gc)?;
        // b. Let result be ? ParseISODateTime(value, « TemporalDateTimeString[+Zoned],
        //    TemporalDateTimeString[~Zoned] »).
        let text = text.to_string_lossy(agent);
        let relative_to = parse_date_text(text.as_bytes(), |_| {
            RelativeTo::try_from_str_with_provider(&text, &*COMPILED_TZ_PROVIDER)
        });
        return temporal_value(agent, relative_to, gc).map(Some);
    };
    // 5. If value is an Object, then
    match object {
        // a. If value has an [[InitializedTemporalZonedDateTime]] internal slot, then
        Object::ZonedDateTime(object) => {
            return Ok(Some(object.get(agent).value.clone().into()));
        }
        // b. If value has an [[InitializedTemporalDate]] internal slot, then
        Object::PlainDate(object) => {
            return Ok(Some(object.get(agent).value.clone().into()));
        }
        // c. If value has an [[InitializedTemporalDateTime]] internal slot, then
        Object::PlainDateTime(object) => {
            return Ok(Some(object.get(agent).value.to_plain_date().into()));
        }
        _ => {}
    }
    let object = object.scope(agent, gc.nogc());
    // d. Let calendar be ? GetTemporalCalendarIdentifierWithISODefault(value).
    let calendar = get_temporal_calendar_with_iso_default(agent, object.get(agent), gc.reborrow())
        .map_err(JsError::unbind)?;
    // e. Let fields be ? PrepareCalendarFields(calendar, value, « year, month, month-code, day »,
    //    « hour, minute, second, millisecond, microsecond, nanosecond, offset, time-zone », «»).
    let fields = prepare_calendar_fields(
        agent,
        &calendar,
        &object,
        Field::ZONED_DATE_TIME,
        Needed::None,
        gc.reborrow(),
    )
    .map_err(JsError::unbind)?;
    // f. Let result be ? InterpretTemporalDateTimeFields(calendar, fields, constrain).
    // g. Let timeZone be fields.[[TimeZone]].
    require_date_fields(agent, &fields.date, true, gc.nogc()).map_err(JsError::unbind)?;
    let overflow = Overflow::Constrain;
    let relative_to = if fields.time_zone.is_some() {
        // 12. Return the Record { [[PlainRelativeTo]]: undefined, [[ZonedRelativeTo]]:
        //     zonedRelativeTo }.
        ZonedDateTime::from_partial(
            PartialZonedDateTime {
                fields: ZonedDateTimeFields {
                    calendar_fields: fields.date,
                    time: fields.time.regulate(overflow),
                    offset: fields.offset,
                },
                timezone: fields.time_zone,
                calendar,
            },
            Some(overflow),
            Some(Disambiguation::Compatible),
            Some(OffsetDisambiguation::Reject),
        )
        .map(RelativeTo::from)
    } else {
        // 7. If timeZone is unset, then
        // a. Let plainDate be ? CreateTemporalDate(isoDate, calendar).
        // b. Return the Record { [[PlainRelativeTo]]: plainDate, [[ZonedRelativeTo]]:
        //    undefined }.
        PlainDate::from_partial(
            PartialDate {
                calendar_fields: fields.date,
                calendar,
            },
            Some(overflow),
        )
        .map(RelativeTo::from)
    };
    temporal_value(agent, relative_to, gc.into_nogc()).map(Some)
}

/// ### [7.5.41 AddDurations ( operation, duration, other )](https://tc39.es/proposal-temporal/#sec-temporal-adddurations)
fn add_durations<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let duration: Duration =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalDuration(other).
    let other = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. If operation is subtract, set other to CreateNegatedTemporalDuration(other).
    // 6. If IsCalendarUnit(largestUnit) is true, throw a RangeError exception.
    // 9. Let timeResult be ? AddTimeDuration(d1.[[Time]], d2.[[Time]]).
    // 11. Return ? TemporalDurationFromInternal(result, largestUnit).
    let result = if IS_ADD {
        duration.add(&other)
    } else {
        duration.subtract(&other)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(TemporalDurationConstructor, TemporalDuration, Duration, 0);
temporal_function!(
    TemporalDurationFrom,
    from,
    1,
    TemporalDurationConstructor::from
);
temporal_function!(
    TemporalDurationCompare,
    compare,
    2,
    TemporalDurationConstructor::compare
);

impl TemporalDurationConstructor {
    /// ### [7.1.1 Temporal.Duration ( [ years [ , months [ , weeks [ , days [ , hours [ , minutes [ , seconds [ , milliseconds [ , microseconds [ , nanoseconds ] ] ] ] ] ] ] ] ] ] )](https://tc39.es/proposal-temporal/#sec-temporal.duration)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<Duration>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let args =
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|index| args.get(index).scope(agent, gc.nogc()));
        // 2. - 11. If years is undefined, let y be 0; else let y be ? ToIntegerIfIntegral(years).
        //    The same for the other arguments.
        let mut parts = [0; 10];
        for (part, argument) in parts.iter_mut().zip(&args) {
            let argument = argument.get(agent);
            if !argument.is_undefined() {
                *part = duration_part(agent, argument, gc.reborrow()).map_err(JsError::unbind)?;
            }
        }
        let [
            years,
            months,
            weeks,
            days,
            hours,
            minutes,
            seconds,
            milliseconds,
            microseconds,
            nanoseconds,
        ] = parts;
        // 12. Return ? CreateTemporalDuration(y, mo, w, d, h, m, s, ms, mis, ns, NewTarget).
        let duration = Duration::new(
            as_i64(years),
            as_i64(months),
            as_i64(weeks),
            as_i64(days),
            as_i64(hours),
            as_i64(minutes),
            as_i64(seconds),
            as_i64(milliseconds),
            microseconds,
            nanoseconds,
        );
        construct_temporal(agent, duration, new_target.get(agent), gc)
    }

    /// ### [7.2.2 Temporal.Duration.from ( item )](https://tc39.es/proposal-temporal/#sec-temporal.duration.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalDuration(item).
        let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, duration, gc.into_nogc()))
    }

    /// ### [7.2.3 Temporal.Duration.compare ( one, two [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.duration.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        let options = args.get(2).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalDuration(one).
        let one = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalDuration(two).
        let two =
            to_temporal_duration(agent, two.get(agent), gc.reborrow()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options = options.get(agent);
        let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
        // 4. Let relativeToRecord be ? GetTemporalRelativeToOption(resolvedOptions).
        let relative_to = get_temporal_relative_to_option(agent, &options, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 17. Return 𝔽(CompareTimeDuration(timeDuration1, timeDuration2)).
        let order = temporal_value(agent, one.compare(&two, relative_to), gc.into_nogc())?;
        Ok(Value::from(order as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_duration_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(3)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalDurationFrom>()
            .with_builtin_function_property::<TemporalDurationCompare>()
            .build();
    }
}

type Prototype = TemporalDurationPrototype;
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(Negated, negated, 0, Prototype::negated);
temporal_function!(Abs, abs, 0, Prototype::abs);
temporal_function!(Add, add, 1, add_durations::<true>);
temporal_function!(Subtract, subtract, 1, add_durations::<false>);
temporal_function!(Round, round, 1, Prototype::round);
temporal_function!(Total, total, 1, Prototype::total);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);

pub(crate) struct TemporalDurationPrototype;

impl TemporalDurationPrototype {
    /// ### [7.3.15 Temporal.Duration.prototype.with ( temporalDurationLike )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let duration: Duration =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let temporalDurationLike be ? ToTemporalPartialDurationRecord(temporalDurationLike).
        let parts = to_temporal_partial_duration_record(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. If temporalDurationLike.[[Years]] is not undefined, then
        // a. Let years be temporalDurationLike.[[Years]].
        // 5. Else,
        // a. Let years be duration.[[Years]].
        // 24. Return ? CreateTemporalDuration(years, months, weeks, days, hours, minutes,
        //     seconds, milliseconds, microseconds, nanoseconds).
        let result = Duration::new(
            parts.years.unwrap_or(duration.years()),
            parts.months.unwrap_or(duration.months()),
            parts.weeks.unwrap_or(duration.weeks()),
            parts.days.unwrap_or(duration.days()),
            parts.hours.unwrap_or(duration.hours()),
            parts.minutes.unwrap_or(duration.minutes()),
            parts.seconds.unwrap_or(duration.seconds()),
            parts.milliseconds.unwrap_or(duration.milliseconds()),
            parts.microseconds.unwrap_or(duration.microseconds()),
            parts.nanoseconds.unwrap_or(duration.nanoseconds()),
        );
        temporal_result(agent, result, gc)
    }

    /// ### [7.3.16 Temporal.Duration.prototype.negated ( )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.negated)
    fn negated<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let duration: Duration = require_temporal(agent, this_value, gc)?;
        // 3. Return CreateNegatedTemporalDuration(duration).
        Ok(create_temporal(agent, duration.negated(), gc))
    }

    /// ### [7.3.17 Temporal.Duration.prototype.abs ( )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.abs)
    fn abs<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let duration: Duration = require_temporal(agent, this_value, gc)?;
        // 3. Return ! CreateTemporalDuration(abs(duration.[[Years]]), abs(duration.[[Months]]),
        //    abs(duration.[[Weeks]]), abs(duration.[[Days]]), abs(duration.[[Hours]]),
        //    abs(duration.[[Minutes]]), abs(duration.[[Seconds]]),
        //    abs(duration.[[Milliseconds]]), abs(duration.[[Microseconds]]),
        //    abs(duration.[[Nanoseconds]])).
        Ok(create_temporal(agent, duration.abs(), gc))
    }

    /// ### [7.3.20 Temporal.Duration.prototype.round ( roundTo )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.round)
    fn round<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let duration: Duration =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If roundTo is undefined, throw a TypeError exception.
        // 4. If roundTo is a String, then set roundTo to an object with the property
        //    smallestUnit.
        // 5. Else, set roundTo to ? GetOptionsObject(roundTo).
        let name = BUILTIN_STRING_MEMORY.smallestUnit;
        let options = TemporalOptions::with_text(agent, args.get(0), name, gc.nogc())
            .map_err(JsError::unbind)?;
        let mut rounding = RoundingOptions::default();
        // 9. Let largestUnit be ? GetTemporalUnitValuedOption(roundTo, "largestUnit", unset).
        rounding.largest_unit = options
            .unit(agent, BUILTIN_STRING_MEMORY.largestUnit, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 10. Let relativeToRecord be ? GetTemporalRelativeToOption(roundTo).
        let relative_to = get_temporal_relative_to_option(agent, &options, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 13. Let roundingIncrement be ? GetRoundingIncrementOption(roundTo).
        rounding.increment = Some(
            options
                .rounding_increment(agent, gc.reborrow())
                .map_err(JsError::unbind)?,
        );
        // 14. Let roundingMode be ? GetRoundingModeOption(roundTo, half-expand).
        rounding.rounding_mode = Some(
            options
                .rounding_mode(agent, RoundingMode::HalfExpand, gc.reborrow())
                .map_err(JsError::unbind)?,
        );
        // 15. Let smallestUnit be ? GetTemporalUnitValuedOption(roundTo, "smallestUnit", unset).
        rounding.smallest_unit = options
            .unit(agent, name, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 16. Perform ? ValidateTemporalUnitValue(smallestUnit, datetime).
        // 34. Return ? TemporalDurationFromInternal(internalDuration, largestUnit).
        temporal_result(agent, duration.round(rounding, relative_to), gc)
    }

    /// ### [7.3.21 Temporal.Duration.prototype.total ( totalOf )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.total)
    fn total<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let duration: Duration =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If totalOf is undefined, throw a TypeError exception.
        // 4. If totalOf is a String, then set totalOf to an object with the property unit.
        // 5. Else, set totalOf to ? GetOptionsObject(totalOf).
        let name = BUILTIN_STRING_MEMORY.unit;
        let options = TemporalOptions::with_text(agent, args.get(0), name, gc.nogc())
            .map_err(JsError::unbind)?;
        // 7. Let relativeToRecord be ? GetTemporalRelativeToOption(totalOf).
        let relative_to = get_temporal_relative_to_option(agent, &options, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 10. Let unit be ? GetTemporalUnitValuedOption(totalOf, "unit", required).
        let unit = options
            .unit(agent, name, gc.reborrow())
            .map_err(JsError::unbind)?;
        let gc = gc.into_nogc();
        let Some(unit) = unit else {
            return throw_range_error(agent, "the option unit is needed".into(), gc);
        };
        // 11. Perform ? ValidateTemporalUnitValue(unit, datetime).
        // 15. Return 𝔽(total).
        let total = temporal_value(agent, duration.total(unit, relative_to), gc)?;
        Ok(Number::from_f64(agent, total.as_inner(), gc).into())
    }

    /// ### [7.3.22 Temporal.Duration.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let duration: Duration =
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
        // 9. If smallestUnit is either hour or minute, throw a RangeError exception.
        // 18. Return TemporalDurationToString(roundedDuration, precision.[[Precision]]).
        temporal_text(agent, duration.as_temporal_string(options), gc)
    }

    /// ### [7.3.23 Temporal.Duration.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let duration: Duration =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Return TemporalDurationToString(duration, auto).
        let text = duration.as_temporal_string(ToStringRoundingOptions::default());
        temporal_text(agent, text, gc)
    }

    /// ### [7.3.25 Temporal.Duration.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.duration.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<Duration>(agent, "Temporal.Duration.compare", gc)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_duration_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_duration();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(25)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_Duration.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<Years<Duration>>()
            .with_builtin_function_getter_property::<Months<Duration>>()
            .with_builtin_function_getter_property::<Weeks<Duration>>()
            .with_builtin_function_getter_property::<Days<Duration>>()
            .with_builtin_function_getter_property::<Hours<Duration>>()
            .with_builtin_function_getter_property::<Minutes<Duration>>()
            .with_builtin_function_getter_property::<Seconds<Duration>>()
            .with_builtin_function_getter_property::<Milliseconds<Duration>>()
            .with_builtin_function_getter_property::<Microseconds<Duration>>()
            .with_builtin_function_getter_property::<Nanoseconds<Duration>>()
            .with_builtin_function_getter_property::<Sign<Duration>>()
            .with_builtin_function_getter_property::<Blank<Duration>>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<Negated>()
            .with_builtin_function_property::<Abs>()
            .with_builtin_function_property::<Add>()
            .with_builtin_function_property::<Subtract>()
            .with_builtin_function_property::<Round>()
            .with_builtin_function_property::<Total>()
            .with_builtin_function_property::<ToString>()
            .with_builtin_function_property::<ToJSON>()
            .with_builtin_function_property::<ToLocaleString>()
            .with_builtin_function_property::<ValueOf>()
            .build();
    }
}
