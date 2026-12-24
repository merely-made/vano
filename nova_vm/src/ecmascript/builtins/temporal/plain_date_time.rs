// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    PlainDateTime,
    fields::DateTimeFields,
    options::{DisplayCalendar, ToStringRoundingOptions},
    parsers::intermediates::ParsedDateTime,
    partial::PartialDateTime,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, CalendarId, Day, DayOfWeek, DayOfYear,
        DaysInMonth, DaysInWeek, DaysInYear, Era, EraYear, Field, Hour, InLeapYear, JsError,
        JsResult, Microsecond, Millisecond, Minute, Month, MonthCodeOf, MonthsInYear, Nanosecond,
        Needed, Object, Realm, Second, TemporalOptions, Value, WeekOfYear, Year, YearOfWeek, as_u8,
        as_u16,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        calendar_argument, construct_temporal, create_temporal, get_overflow_option,
        get_temporal_calendar_with_iso_default, integer_argument, parse_date_text,
        prepare_calendar_fields, require_date_fields, require_new_target,
        require_partial_temporal_object, require_string, require_temporal, temporal_constructor,
        temporal_function, temporal_object, temporal_result, temporal_text, temporal_value,
        throw_range_error, throw_value_of, to_integer_with_truncation, to_temporal_calendar,
        to_temporal_duration, to_temporal_time_zone, to_time_or_midnight,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [5 Temporal.PlainDateTime Objects](https://tc39.es/proposal-temporal/#sec-temporal-plaindatetime-objects)
    ///
    /// A Temporal.PlainDateTime object is an Object that contains integers
    /// corresponding to a particular year, month, day, hour, minute, second,
    /// millisecond, microsecond, and nanosecond.
    TemporalPlainDateTime, PlainDateTime, PlainDateTimeRecord, plain_date_times, PlainDateTime
);

/// ### [5.5.6 ToTemporalDateTime ( item, optional options )](https://tc39.es/proposal-temporal/#sec-temporal-totemporaldatetime)
pub(crate) fn to_temporal_date_time<'gc>(
    agent: &mut Agent,
    item: Value,
    options: Option<&Scoped<Value<'static>>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, PlainDateTime> {
    // 2. If item is an Object, then
    if let Ok(object) = Object::try_from(item) {
        // a. If item has an [[InitializedTemporalDateTime]] internal slot, then
        // b. If item has an [[InitializedTemporalZonedDateTime]] internal slot, then
        // c. If item has an [[InitializedTemporalDate]] internal slot, then
        let date_time = match object {
            Object::PlainDateTime(object) => Some(Ok(object.get(agent).value.clone())),
            Object::ZonedDateTime(object) => Some(Ok(object.get(agent).value.to_plain_date_time())),
            Object::PlainDate(object) => Some(object.get(agent).value.to_plain_date_time(None)),
            _ => None,
        };
        if let Some(date_time) = date_time {
            // i. Let resolvedOptions be ? GetOptionsObject(options).
            // ii. Perform ? GetTemporalOverflowOption(resolvedOptions).
            get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
            return temporal_value(agent, date_time, gc.into_nogc());
        }
        let object = object.scope(agent, gc.nogc());
        // d. Let calendar be ? GetTemporalCalendarIdentifierWithISODefault(item).
        let calendar =
            get_temporal_calendar_with_iso_default(agent, object.get(agent), gc.reborrow())
                .map_err(JsError::unbind)?;
        // e. Let fields be ? PrepareCalendarFields(calendar, item, « year, month, month-code,
        //    day », « hour, minute, second, millisecond, microsecond, nanosecond », «»).
        let fields = prepare_calendar_fields(
            agent,
            &calendar,
            &object,
            Field::DATE_TIME,
            Needed::None,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // f. Let resolvedOptions be ? GetOptionsObject(options).
        // g. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
        // h. Let result be ? InterpretTemporalDateTimeFields(calendar, fields, overflow).
        // i. Return ? CreateTemporalDateTime(result, calendar).
        require_date_fields(agent, &fields.date, true, gc.nogc()).map_err(JsError::unbind)?;
        let date_time = PlainDateTime::from_partial(
            PartialDateTime {
                fields: DateTimeFields {
                    calendar_fields: fields.date,
                    time: fields.time.regulate(overflow),
                },
                calendar,
            },
            Some(overflow),
        );
        return temporal_value(agent, date_time, gc.into_nogc());
    }
    // 3. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item, "a date and time", gc.nogc()).unbind()?;
    // 4. Let result be ? ParseISODateTime(item, « TemporalDateTimeString[~Zoned] »).
    // 8. Set calendar to ? CanonicalizeCalendar(calendar).
    let parsed = parse_date_text(text.as_bytes(agent), ParsedDateTime::from_utf8);
    let parsed = temporal_value(agent, parsed, gc.nogc()).map_err(JsError::unbind)?;
    // 9. Let resolvedOptions be ? GetOptionsObject(options).
    // 10. Perform ? GetTemporalOverflowOption(resolvedOptions).
    get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
    // 13. Return ? CreateTemporalDateTime(isoDateTime, calendar).
    temporal_value(agent, PlainDateTime::from_parsed(parsed), gc.into_nogc())
}

/// ### [5.5.16 AddDurationToDateTime ( operation, dateTime, temporalDurationLike, options )](https://tc39.es/proposal-temporal/#sec-temporal-adddurationtodatetime)
fn add_duration_to_date_time<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let date_time: PlainDateTime =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Let duration be ? ToTemporalDuration(temporalDurationLike).
    let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 3. Let resolvedOptions be ? GetOptionsObject(options).
    // 4. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
    let overflow =
        get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
    // 2. If operation is subtract, set duration to CreateNegatedTemporalDuration(duration).
    // 8. Let addedDate be ? CalendarDateAdd(dateTime.[[Calendar]],
    //    dateTime.[[ISODateTime]].[[ISODate]], dateDuration, overflow).
    // 10. Return ? CreateTemporalDateTime(result, dateTime.[[Calendar]]).
    let result = if IS_ADD {
        date_time.add(&duration, Some(overflow))
    } else {
        date_time.subtract(&duration, Some(overflow))
    };
    temporal_result(agent, result, gc)
}

/// ### [5.5.15 DifferenceTemporalPlainDateTime ( operation, dateTime, other, options )](https://tc39.es/proposal-temporal/#sec-temporal-differencetemporalplaindatetime)
fn difference_temporal_plain_date_time<'gc, const IS_UNTIL: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let date_time: PlainDateTime =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalDateTime(other).
    let other = to_temporal_date_time(agent, args.get(0).unbind(), None, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. If CalendarEquals(dateTime.[[Calendar]], other.[[Calendar]]) is false, throw a
    //    RangeError exception.
    if date_time.calendar() != other.calendar() {
        return throw_range_error(
            agent,
            "the dates have different calendars".into(),
            gc.into_nogc(),
        );
    }
    // 3. Let resolvedOptions be ? GetOptionsObject(options).
    let options = options.get(agent);
    let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
    // 4. Let settings be ? GetDifferenceSettings(operation, resolvedOptions, datetime, « »,
    //    nanosecond, day).
    let settings = options
        .difference_settings(agent, gc.reborrow())
        .map_err(JsError::unbind)?;
    let result = if IS_UNTIL {
        date_time.until(&other, settings)
    } else {
        date_time.since(&other, settings)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(
    TemporalPlainDateTimeConstructor,
    TemporalPlainDateTime,
    PlainDateTime,
    3
);
temporal_function!(
    TemporalPlainDateTimeFrom,
    from,
    1,
    TemporalPlainDateTimeConstructor::from
);
temporal_function!(
    TemporalPlainDateTimeCompare,
    compare,
    2,
    TemporalPlainDateTimeConstructor::compare
);

impl TemporalPlainDateTimeConstructor {
    /// ### [5.1.1 Temporal.PlainDateTime ( isoYear, isoMonth, isoDay [ , hour [ , minute [ , second [ , millisecond [ , microsecond [ , nanosecond [ , calendar ] ] ] ] ] ] ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<PlainDateTime>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let calendar = args.get(9).scope(agent, gc.nogc());
        let args = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|index| args.get(index).scope(agent, gc.nogc()));
        let mut fields = [0.0; 9];
        for (index, (field, argument)) in fields.iter_mut().zip(&args).enumerate() {
            // 2. Set isoYear to ? ToIntegerWithTruncation(isoYear).
            // 3. Set isoMonth to ? ToIntegerWithTruncation(isoMonth).
            // 4. Set isoDay to ? ToIntegerWithTruncation(isoDay).
            *field = if index < 3 {
                to_integer_with_truncation(agent, argument.get(agent), gc.reborrow())
            } else {
                // 5. - 10. If hour is undefined, set hour to 0; else set hour to ?
                //    ToIntegerWithTruncation(hour). The same for the other parts of the time.
                integer_argument(agent, argument, gc.reborrow())
            }
            .map_err(JsError::unbind)?;
        }
        let [
            year,
            month,
            day,
            hour,
            minute,
            second,
            millisecond,
            microsecond,
            nanosecond,
        ] = fields;
        // 11. If calendar is undefined, set calendar to "iso8601".
        // 12. If calendar is not a String, throw a TypeError exception.
        // 13. Set calendar to ? CanonicalizeCalendar(calendar).
        let calendar =
            calendar_argument(agent, &calendar, gc.reborrow()).map_err(JsError::unbind)?;
        // 14. If IsValidISODate(isoYear, isoMonth, isoDay) is false, throw a RangeError exception.
        // 16. If IsValidTime(hour, minute, second, millisecond, microsecond, nanosecond) is
        //     false, throw a RangeError exception.
        // 19. Return ? CreateTemporalDateTime(isoDateTime, calendar, NewTarget).
        let date_time = PlainDateTime::try_new(
            year as i32,
            as_u8(month),
            as_u8(day),
            as_u8(hour),
            as_u8(minute),
            as_u8(second),
            as_u16(millisecond),
            as_u16(microsecond),
            as_u16(nanosecond),
            calendar,
        );
        construct_temporal(agent, date_time, new_target.get(agent), gc)
    }

    /// ### [5.2.2 Temporal.PlainDateTime.from ( item [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalDateTime(item, options).
        let options = args.get(1).scope(agent, gc.nogc());
        let date_time =
            to_temporal_date_time(agent, args.get(0).unbind(), Some(&options), gc.reborrow())
                .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, date_time, gc.into_nogc()))
    }

    /// ### [5.2.3 Temporal.PlainDateTime.compare ( one, two )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalDateTime(one).
        let one = to_temporal_date_time(agent, args.get(0).unbind(), None, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalDateTime(two).
        let two =
            to_temporal_date_time(agent, two.get(agent), None, gc).map_err(JsError::unbind)?;
        // 3. Return 𝔽(CompareISODateTime(one.[[ISODateTime]], two.[[ISODateTime]])).
        Ok(Value::from(one.compare_iso(&two) as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_plain_date_time_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(3)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalPlainDateTimeFrom>()
            .with_builtin_function_property::<TemporalPlainDateTimeCompare>()
            .build();
    }
}

type Prototype = TemporalPlainDateTimePrototype;
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(WithPlainTime, withPlainTime, 0, Prototype::with_plain_time);
temporal_function!(WithCalendar, withCalendar, 1, Prototype::with_calendar);
temporal_function!(Add, add, 1, add_duration_to_date_time::<true>);
temporal_function!(Subtract, subtract, 1, add_duration_to_date_time::<false>);
temporal_function!(Until, until, 1, difference_temporal_plain_date_time::<true>);
temporal_function!(
    Since,
    since,
    1,
    difference_temporal_plain_date_time::<false>
);
temporal_function!(Round, round, 1, Prototype::round);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);
temporal_function!(
    ToZonedDateTime,
    toZonedDateTime,
    1,
    Prototype::to_zoned_date_time
);
temporal_function!(ToPlainDate, toPlainDate, 0, Prototype::to_plain_date);
temporal_function!(ToPlainTime, toPlainTime, 0, Prototype::to_plain_time);

pub(crate) struct TemporalPlainDateTimePrototype;

impl TemporalPlainDateTimePrototype {
    /// ### [5.3.25 Temporal.PlainDateTime.prototype.with ( temporalDateTimeLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If ? IsPartialTemporalObject(temporalDateTimeLike) is false, throw a TypeError
        //    exception.
        let fields = require_partial_temporal_object(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 12. Let partialDateTime be ? PrepareCalendarFields(calendar, temporalDateTimeLike,
        //     « year, month, month-code, day », « hour, minute, second, millisecond,
        //     microsecond, nanosecond », partial).
        let fields = prepare_calendar_fields(
            agent,
            date_time.calendar(),
            &fields,
            Field::DATE_TIME,
            Needed::One,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 14. Let resolvedOptions be ? GetOptionsObject(options).
        // 15. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
        // 13. Set fields to CalendarMergeFields(calendar, fields, partialDateTime).
        // 16. Let result be ? InterpretTemporalDateTimeFields(calendar, fields, overflow).
        // 17. Return ? CreateTemporalDateTime(result, calendar).
        let fields = DateTimeFields {
            calendar_fields: fields.date,
            time: fields.time.regulate(overflow),
        };
        temporal_result(agent, date_time.with(fields, Some(overflow)), gc)
    }

    /// ### [5.3.26 Temporal.PlainDateTime.prototype.withPlainTime ( [ plainTimeLike ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.withplaintime)
    fn with_plain_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let time be ? ToTimeRecordOrMidnight(plainTimeLike).
        let time = to_time_or_midnight(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. Return ? CreateTemporalDateTime(isoDateTime, plainDateTime.[[Calendar]]).
        temporal_result(agent, date_time.with_time(time), gc)
    }

    /// ### [5.3.27 Temporal.PlainDateTime.prototype.withCalendar ( calendarLike )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.withcalendar)
    fn with_calendar<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let calendar be ? ToTemporalCalendarIdentifier(calendarLike).
        let calendar = to_temporal_calendar(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Return ! CreateTemporalDateTime(plainDateTime.[[ISODateTime]], calendar).
        Ok(create_temporal(
            agent,
            date_time.with_calendar(calendar),
            gc.into_nogc(),
        ))
    }

    /// ### [5.3.32 Temporal.PlainDateTime.prototype.round ( roundTo )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.round)
    fn round<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date_time: PlainDateTime =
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
        // 16. Let result be RoundISODateTime(plainDateTime.[[ISODateTime]], roundingIncrement,
        //     smallestUnit, roundingMode).
        // 17. Return ? CreateTemporalDateTime(result, plainDateTime.[[Calendar]]).
        temporal_result(agent, date_time.round(options), gc)
    }

    /// ### [5.3.33 Temporal.PlainDateTime.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalDateTime(other).
        let other = to_temporal_date_time(agent, args.get(0).unbind(), None, gc)?;
        // 4. If CompareISODateTime(plainDateTime.[[ISODateTime]], other.[[ISODateTime]]) ≠ 0,
        //    return false.
        // 5. Return CalendarEquals(plainDateTime.[[Calendar]], other.[[Calendar]]).
        Ok(Value::from(date_time == other))
    }

    /// ### [5.3.34 Temporal.PlainDateTime.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 5. Let showCalendar be ? GetTemporalShowCalendarNameOption(resolvedOptions).
        let show_calendar = options
            .calendar_name(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let digits be ? GetTemporalFractionalSecondDigitsOption(resolvedOptions).
        // 7. Let roundingMode be ? GetRoundingModeOption(resolvedOptions, trunc).
        // 8. Let smallestUnit be ? GetTemporalUnitValuedOption(resolvedOptions, "smallestUnit",
        //    unset).
        let options = options
            .seconds_text(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 14. Return ISODateTimeToString(result, plainDateTime.[[Calendar]],
        //     precision.[[Precision]], showCalendar).
        temporal_text(agent, date_time.to_ixdtf_string(options, show_calendar), gc)
    }

    /// ### [5.3.36 Temporal.PlainDateTime.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Return ISODateTimeToString(plainDateTime.[[ISODateTime]],
        //    plainDateTime.[[Calendar]], auto, auto).
        let text =
            date_time.to_ixdtf_string(ToStringRoundingOptions::default(), DisplayCalendar::Auto);
        temporal_text(agent, text, gc)
    }

    /// ### [5.3.37 Temporal.PlainDateTime.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<PlainDateTime>(agent, "Temporal.PlainDateTime.compare", gc)
    }

    /// ### [5.3.38 Temporal.PlainDateTime.prototype.toZonedDateTime ( temporalTimeZoneLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.tozoneddatetime)
    fn to_zoned_date_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let date_time: PlainDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let timeZone be ? ToTemporalTimeZoneIdentifier(temporalTimeZoneLike).
        let time_zone = to_temporal_time_zone(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let resolvedOptions be ? GetOptionsObject(options).
        let options = options.get(agent);
        let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
        // 5. Let disambiguation be ? GetTemporalDisambiguationOption(resolvedOptions).
        let disambiguation = options
            .disambiguation(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let epochNs be ? GetEpochNanosecondsFor(timeZone, plainDateTime.[[ISODateTime]],
        //    disambiguation).
        // 7. Return ! CreateTemporalZonedDateTime(epochNs, timeZone, plainDateTime.[[Calendar]]).
        let result = date_time.to_zoned_date_time(time_zone, disambiguation);
        temporal_result(agent, result, gc)
    }

    /// ### [5.3.39 Temporal.PlainDateTime.prototype.toPlainDate ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.toplaindate)
    fn to_plain_date<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let date_time: PlainDateTime = require_temporal(agent, this_value, gc)?;
        Ok(create_temporal(agent, date_time.to_plain_date(), gc))
    }

    /// ### [5.3.40 Temporal.PlainDateTime.prototype.toPlainTime ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindatetime.prototype.toplaintime)
    fn to_plain_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let date_time: PlainDateTime = require_temporal(agent, this_value, gc)?;
        Ok(create_temporal(agent, date_time.to_plain_time(), gc))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_plain_date_time_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_plain_date_time();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(40)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_PlainDateTime.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<CalendarId<PlainDateTime>>()
            .with_builtin_function_getter_property::<Era<PlainDateTime>>()
            .with_builtin_function_getter_property::<EraYear<PlainDateTime>>()
            .with_builtin_function_getter_property::<Year<PlainDateTime>>()
            .with_builtin_function_getter_property::<Month<PlainDateTime>>()
            .with_builtin_function_getter_property::<MonthCodeOf<PlainDateTime>>()
            .with_builtin_function_getter_property::<Day<PlainDateTime>>()
            .with_builtin_function_getter_property::<Hour<PlainDateTime>>()
            .with_builtin_function_getter_property::<Minute<PlainDateTime>>()
            .with_builtin_function_getter_property::<Second<PlainDateTime>>()
            .with_builtin_function_getter_property::<Millisecond<PlainDateTime>>()
            .with_builtin_function_getter_property::<Microsecond<PlainDateTime>>()
            .with_builtin_function_getter_property::<Nanosecond<PlainDateTime>>()
            .with_builtin_function_getter_property::<DayOfWeek<PlainDateTime>>()
            .with_builtin_function_getter_property::<DayOfYear<PlainDateTime>>()
            .with_builtin_function_getter_property::<WeekOfYear<PlainDateTime>>()
            .with_builtin_function_getter_property::<YearOfWeek<PlainDateTime>>()
            .with_builtin_function_getter_property::<DaysInWeek<PlainDateTime>>()
            .with_builtin_function_getter_property::<DaysInMonth<PlainDateTime>>()
            .with_builtin_function_getter_property::<DaysInYear<PlainDateTime>>()
            .with_builtin_function_getter_property::<MonthsInYear<PlainDateTime>>()
            .with_builtin_function_getter_property::<InLeapYear<PlainDateTime>>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<WithPlainTime>()
            .with_builtin_function_property::<WithCalendar>()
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
            .with_builtin_function_property::<ToZonedDateTime>()
            .with_builtin_function_property::<ToPlainDate>()
            .with_builtin_function_property::<ToPlainTime>()
            .build();
    }
}
