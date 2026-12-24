// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    Instant, TimeZone, ZonedDateTime,
    fields::ZonedDateTimeFields,
    options::{
        Disambiguation, DisplayCalendar, DisplayOffset, DisplayTimeZone, OffsetDisambiguation,
        Overflow, RoundingMode, ToStringRoundingOptions,
    },
    parsers::intermediates::ParsedZonedDateTime,
    partial::PartialZonedDateTime,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, CalendarId, Day, DayOfWeek, DayOfYear,
        DaysInMonth, DaysInWeek, DaysInYear, EpochMilliseconds, EpochNanosecondsOf, Era, EraYear,
        ExceptionType, Field, Hour, HoursInDay, InLeapYear, JsError, JsResult, Microsecond,
        Millisecond, Minute, Month, MonthCodeOf, MonthsInYear, Nanosecond, Needed, Object, Offset,
        OffsetNanoseconds, Realm, Second, String, TemporalOptions, TimeZoneId, Value, WeekOfYear,
        Year, YearOfWeek,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        calendar_argument, construct_temporal, create_temporal, epoch_nanoseconds,
        get_overflow_option, get_temporal_calendar_with_iso_default, parse_date_text,
        prepare_calendar_fields, require_date_fields, require_new_target,
        require_partial_temporal_object, require_string, require_temporal, seconds_text_options,
        temporal_constructor, temporal_function, temporal_object, temporal_result, temporal_text,
        temporal_value, throw_range_error, throw_value_of, to_temporal_calendar,
        to_temporal_duration, to_temporal_time, to_temporal_time_zone,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped, trivially_bindable},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [6 Temporal.ZonedDateTime Objects](https://tc39.es/proposal-temporal/#sec-temporal-zoneddatetime-objects)
    ///
    /// A Temporal.ZonedDateTime object is an Object referencing a fixed point in
    /// time with nanoseconds precision, and containing Object values
    /// corresponding to a particular time zone and calendar system.
    TemporalZonedDateTime, ZonedDateTime, ZonedDateTimeRecord, zoned_date_times, ZonedDateTime
);

/// The options that say how a date and time are put on a time zone.
#[derive(Debug, Clone, Copy)]
struct ZoneOptions {
    disambiguation: Disambiguation,
    offset: OffsetDisambiguation,
    overflow: Overflow,
}
trivially_bindable!(ZoneOptions);

impl ZoneOptions {
    /// Reads the options in the order of their names.
    fn read<'gc>(
        agent: &mut Agent,
        options: Option<&Scoped<Value<'static>>>,
        offset: OffsetDisambiguation,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Self> {
        let Some(options) = options else {
            return Ok(Self {
                disambiguation: Disambiguation::Compatible,
                offset,
                overflow: Overflow::Constrain,
            });
        };
        // Let resolvedOptions be ? GetOptionsObject(options).
        let options = options.get(agent);
        let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
        Ok(Self {
            // Let disambiguation be ? GetTemporalDisambiguationOption(resolvedOptions).
            disambiguation: options
                .disambiguation(agent, gc.reborrow())
                .map_err(JsError::unbind)?,
            // Let offsetOption be ? GetTemporalOffsetOption(resolvedOptions, reject).
            offset: options
                .offset(agent, offset, gc.reborrow())
                .map_err(JsError::unbind)?,
            // Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
            overflow: options.overflow(agent, gc).map_err(JsError::unbind)?,
        })
    }
}

/// ### [6.5.2 ToTemporalZonedDateTime ( item, optional options )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalzoneddatetime)
fn to_temporal_zoned_date_time<'gc>(
    agent: &mut Agent,
    item: Value,
    options: Option<&Scoped<Value<'static>>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ZonedDateTime> {
    // 4. If item is an Object, then
    if let Ok(object) = Object::try_from(item) {
        // a. If item has an [[InitializedTemporalZonedDateTime]] internal slot, then
        if let Object::ZonedDateTime(object) = object {
            let zoned_date_time = object.get(agent).value.clone();
            // ii. Let resolvedOptions be ? GetOptionsObject(options).
            // iii. Perform ? GetTemporalDisambiguationOption(resolvedOptions).
            // iv. Perform ? GetTemporalOffsetOption(resolvedOptions, reject).
            // v. Perform ? GetTemporalOverflowOption(resolvedOptions).
            ZoneOptions::read(agent, options, OffsetDisambiguation::Reject, gc)?;
            // vi. Return ! CreateTemporalZonedDateTime(item.[[EpochNanoseconds]],
            //     item.[[TimeZone]], item.[[Calendar]]).
            return Ok(zoned_date_time);
        }
        let object = object.scope(agent, gc.nogc());
        // b. Let calendar be ? GetTemporalCalendarIdentifierWithISODefault(item).
        let calendar =
            get_temporal_calendar_with_iso_default(agent, object.get(agent), gc.reborrow())
                .map_err(JsError::unbind)?;
        // c. Let fields be ? PrepareCalendarFields(calendar, item, « year, month, month-code,
        //    day », « hour, minute, second, millisecond, microsecond, nanosecond, offset,
        //    time-zone », « time-zone »).
        let fields = prepare_calendar_fields(
            agent,
            &calendar,
            &object,
            Field::ZONED_DATE_TIME,
            Needed::TimeZone,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // f. - i. Read the options.
        let options =
            ZoneOptions::read(agent, options, OffsetDisambiguation::Reject, gc.reborrow())
                .map_err(JsError::unbind)?;
        // j. Let result be ? InterpretTemporalDateTimeFields(calendar, fields, overflow).
        // 10. Let epochNanoseconds be ? InterpretISODateTimeOffset(isoDate, time,
        //     offsetBehaviour, offsetNanoseconds, timeZone, disambiguation, offsetOption,
        //     matchBehaviour).
        // 11. Return ! CreateTemporalZonedDateTime(epochNanoseconds, timeZone, calendar).
        require_date_fields(agent, &fields.date, true, gc.nogc()).map_err(JsError::unbind)?;
        let zoned_date_time = ZonedDateTime::from_partial(
            PartialZonedDateTime {
                fields: ZonedDateTimeFields {
                    calendar_fields: fields.date,
                    time: fields.time.regulate(options.overflow),
                    offset: fields.offset,
                },
                timezone: fields.time_zone,
                calendar,
            },
            Some(options.overflow),
            Some(options.disambiguation),
            Some(options.offset),
        );
        return temporal_value(agent, zoned_date_time, gc.into_nogc());
    }
    // 5. Else,
    // a. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item, "a date and time", gc.nogc()).unbind()?;
    // b. Let result be ? ParseISODateTime(item, « TemporalDateTimeString[+Zoned] »).
    // e. Let timeZone be ? ToTemporalTimeZoneIdentifier(annotation).
    // j. Set calendar to ? CanonicalizeCalendar(calendar).
    let parsed = parse_date_text(text.as_bytes(agent), ParsedZonedDateTime::from_utf8);
    let parsed = temporal_value(agent, parsed, gc.nogc()).map_err(JsError::unbind)?;
    // m. - p. Read the options.
    let options = ZoneOptions::read(agent, options, OffsetDisambiguation::Reject, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 11. Return ! CreateTemporalZonedDateTime(epochNanoseconds, timeZone, calendar).
    let zoned_date_time =
        ZonedDateTime::from_parsed(parsed, options.disambiguation, options.offset);
    temporal_value(agent, zoned_date_time, gc.into_nogc())
}

/// ### [6.5.10 AddDurationToZonedDateTime ( operation, zonedDateTime, temporalDurationLike, options )](https://tc39.es/proposal-temporal/#sec-temporal-adddurationtozoneddatetime)
fn add_duration_to_zoned_date_time<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let zoned_date_time: ZonedDateTime =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Let duration be ? ToTemporalDuration(temporalDurationLike).
    let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 3. Let resolvedOptions be ? GetOptionsObject(options).
    // 4. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
    let overflow =
        get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
    // 2. If operation is subtract, set duration to CreateNegatedTemporalDuration(duration).
    // 8. Let epochNanoseconds be ? AddZonedDateTime(zonedDateTime.[[EpochNanoseconds]],
    //    timeZone, calendar, internalDuration, overflow).
    // 9. Return ! CreateTemporalZonedDateTime(epochNanoseconds, timeZone, calendar).
    let result = if IS_ADD {
        zoned_date_time.add(&duration, Some(overflow))
    } else {
        zoned_date_time.subtract(&duration, Some(overflow))
    };
    temporal_result(agent, result, gc)
}

/// ### [6.5.9 DifferenceTemporalZonedDateTime ( operation, zonedDateTime, other, options )](https://tc39.es/proposal-temporal/#sec-temporal-differencetemporalzoneddatetime)
fn difference_temporal_zoned_date_time<'gc, const IS_UNTIL: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let zoned_date_time: ZonedDateTime =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalZonedDateTime(other).
    let other = to_temporal_zoned_date_time(agent, args.get(0).unbind(), None, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. If CalendarEquals(zonedDateTime.[[Calendar]], other.[[Calendar]]) is false, throw a
    //    RangeError exception.
    if zoned_date_time.calendar() != other.calendar() {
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
    //    nanosecond, hour).
    let settings = options
        .difference_settings(agent, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 7. If TimeZoneEquals(zonedDateTime.[[TimeZone]], other.[[TimeZone]]) is false, throw a
    //    RangeError exception.
    let result = if IS_UNTIL {
        zoned_date_time.until(&other, settings)
    } else {
        zoned_date_time.since(&other, settings)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(
    TemporalZonedDateTimeConstructor,
    TemporalZonedDateTime,
    ZonedDateTime,
    2
);
temporal_function!(
    TemporalZonedDateTimeFrom,
    from,
    1,
    TemporalZonedDateTimeConstructor::from
);
temporal_function!(
    TemporalZonedDateTimeCompare,
    compare,
    2,
    TemporalZonedDateTimeConstructor::compare
);

impl TemporalZonedDateTimeConstructor {
    /// ### [6.1.1 Temporal.ZonedDateTime ( epochNanoseconds, timeZone [ , calendar ] )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<ZonedDateTime>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let [time_zone, calendar] = [1, 2].map(|index| args.get(index).scope(agent, gc.nogc()));
        // 2. Set epochNanoseconds to ? ToBigInt(epochNanoseconds).
        let nanoseconds = epoch_nanoseconds(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 3. If IsValidEpochNanoseconds(epochNanoseconds) is false, throw a RangeError exception.
        temporal_value(agent, Instant::try_new(nanoseconds), gc.nogc()).map_err(JsError::unbind)?;
        // 4. If timeZone is not a String, throw a TypeError exception.
        let Ok(time_zone) = String::try_from(time_zone.get(agent)) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "the time zone must be a string",
                gc.into_nogc(),
            ));
        };
        // 5. Let timeZoneParse be ? ParseTimeZoneIdentifier(timeZone).
        // 6. If timeZoneParse.[[OffsetMinutes]] is empty, then
        // a. Let identifierRecord be GetAvailableNamedTimeZoneIdentifier(timeZoneParse.[[Name]]).
        // b. If identifierRecord is empty, throw a RangeError exception.
        // c. Set timeZone to identifierRecord.[[Identifier]].
        // 7. Else,
        // a. Set timeZone to FormatOffsetTimeZoneIdentifier(timeZoneParse.[[OffsetMinutes]]).
        let time_zone = TimeZone::try_from_identifier_str(&time_zone.to_string_lossy(agent));
        let time_zone = temporal_value(agent, time_zone, gc.nogc()).map_err(JsError::unbind)?;
        // 8. If calendar is undefined, set calendar to "iso8601".
        // 9. If calendar is not a String, throw a TypeError exception.
        // 10. Set calendar to ? CanonicalizeCalendar(calendar).
        let calendar =
            calendar_argument(agent, &calendar, gc.reborrow()).map_err(JsError::unbind)?;
        // 11. Return ? CreateTemporalZonedDateTime(epochNanoseconds, timeZone, calendar,
        //     NewTarget).
        let zoned_date_time = ZonedDateTime::try_new(nanoseconds, time_zone, calendar);
        construct_temporal(agent, zoned_date_time, new_target.get(agent), gc)
    }

    /// ### [6.2.2 Temporal.ZonedDateTime.from ( item [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalZonedDateTime(item, options).
        let options = args.get(1).scope(agent, gc.nogc());
        let zoned_date_time =
            to_temporal_zoned_date_time(agent, args.get(0).unbind(), Some(&options), gc.reborrow())
                .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, zoned_date_time, gc.into_nogc()))
    }

    /// ### [6.2.3 Temporal.ZonedDateTime.compare ( one, two )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalZonedDateTime(one).
        let one = to_temporal_zoned_date_time(agent, args.get(0).unbind(), None, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalZonedDateTime(two).
        let two = to_temporal_zoned_date_time(agent, two.get(agent), None, gc)
            .map_err(JsError::unbind)?;
        // 3. Return 𝔽(CompareEpochNanoseconds(one.[[EpochNanoseconds]],
        //    two.[[EpochNanoseconds]])).
        Ok(Value::from(one.compare_instant(&two) as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_zoned_date_time_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(3)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalZonedDateTimeFrom>()
            .with_builtin_function_property::<TemporalZonedDateTimeCompare>()
            .build();
    }
}

type Prototype = TemporalZonedDateTimePrototype;
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(WithPlainTime, withPlainTime, 0, Prototype::with_plain_time);
temporal_function!(WithTimeZone, withTimeZone, 1, Prototype::with_time_zone);
temporal_function!(WithCalendar, withCalendar, 1, Prototype::with_calendar);
temporal_function!(Add, add, 1, add_duration_to_zoned_date_time::<true>);
temporal_function!(
    Subtract,
    subtract,
    1,
    add_duration_to_zoned_date_time::<false>
);
temporal_function!(Until, until, 1, difference_temporal_zoned_date_time::<true>);
temporal_function!(
    Since,
    since,
    1,
    difference_temporal_zoned_date_time::<false>
);
temporal_function!(Round, round, 1, Prototype::round);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);
temporal_function!(StartOfDay, startOfDay, 0, Prototype::start_of_day);
temporal_function!(
    GetTimeZoneTransition,
    getTimeZoneTransition,
    1,
    Prototype::get_time_zone_transition
);
temporal_function!(ToInstant, toInstant, 0, Prototype::to_instant);
temporal_function!(ToPlainDate, toPlainDate, 0, Prototype::to_plain_date);
temporal_function!(ToPlainTime, toPlainTime, 0, Prototype::to_plain_time);
temporal_function!(
    ToPlainDateTime,
    toPlainDateTime,
    0,
    Prototype::to_plain_date_time
);

pub(crate) struct TemporalZonedDateTimePrototype;

impl TemporalZonedDateTimePrototype {
    /// ### [6.3.31 Temporal.ZonedDateTime.prototype.with ( temporalZonedDateTimeLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If ? IsPartialTemporalObject(temporalZonedDateTimeLike) is false, throw a TypeError
        //    exception.
        let fields = require_partial_temporal_object(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 17. Let partialZonedDateTime be ? PrepareCalendarFields(calendar,
        //     temporalZonedDateTimeLike, « year, month, month-code, day », « hour, minute,
        //     second, millisecond, microsecond, nanosecond, offset », partial).
        let fields = prepare_calendar_fields(
            agent,
            zoned_date_time.calendar(),
            &fields,
            Field::DATE_TIME_OFFSET,
            Needed::One,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 19. Let resolvedOptions be ? GetOptionsObject(options).
        // 20. Let disambiguation be ? GetTemporalDisambiguationOption(resolvedOptions).
        // 21. Let offset be ? GetTemporalOffsetOption(resolvedOptions, prefer).
        // 22. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let options = ZoneOptions::read(
            agent,
            Some(&options),
            OffsetDisambiguation::Prefer,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 18. Set fields to CalendarMergeFields(calendar, fields, partialZonedDateTime).
        // 23. Let dateTimeResult be ? InterpretTemporalDateTimeFields(calendar, fields,
        //     overflow).
        // 25. Let epochNanoseconds be ? InterpretISODateTimeOffset(dateTimeResult.[[ISODate]],
        //     dateTimeResult.[[Time]], option, newOffsetNanoseconds, timeZone, disambiguation,
        //     offset, match-exactly).
        // 26. Return ! CreateTemporalZonedDateTime(epochNanoseconds, timeZone, calendar).
        let result = zoned_date_time.with(
            ZonedDateTimeFields {
                calendar_fields: fields.date,
                time: fields.time.regulate(options.overflow),
                offset: fields.offset,
            },
            Some(options.disambiguation),
            Some(options.offset),
            Some(options.overflow),
        );
        temporal_result(agent, result, gc)
    }

    /// ### [6.3.32 Temporal.ZonedDateTime.prototype.withPlainTime ( [ plainTimeLike ] )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.withplaintime)
    fn with_plain_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        let time = args.get(0).unbind();
        // 6. If plainTimeLike is undefined, then
        let time = if time.is_undefined() {
            // a. Let epochNs be ? GetStartOfDay(timeZone, isoDateTime.[[ISODate]]).
            None
        } else {
            // 7. Else,
            // a. Let plainTime be ? ToTemporalTime(plainTimeLike).
            let time = to_temporal_time(agent, time, None, gc.reborrow());
            Some(time.map_err(JsError::unbind)?)
        };
        // 8. Return ! CreateTemporalZonedDateTime(epochNs, timeZone, calendar).
        temporal_result(agent, zoned_date_time.with_plain_time(time), gc)
    }

    /// ### [6.3.33 Temporal.ZonedDateTime.prototype.withTimeZone ( timeZoneLike )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.withtimezone)
    fn with_time_zone<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let timeZone be ? ToTemporalTimeZoneIdentifier(timeZoneLike).
        let time_zone = to_temporal_time_zone(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Return ! CreateTemporalZonedDateTime(zonedDateTime.[[EpochNanoseconds]], timeZone,
        //    zonedDateTime.[[Calendar]]).
        temporal_result(agent, zoned_date_time.with_timezone(time_zone), gc)
    }

    /// ### [6.3.34 Temporal.ZonedDateTime.prototype.withCalendar ( calendarLike )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.withcalendar)
    fn with_calendar<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let calendar be ? ToTemporalCalendarIdentifier(calendarLike).
        let calendar = to_temporal_calendar(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Return ! CreateTemporalZonedDateTime(zonedDateTime.[[EpochNanoseconds]],
        //    zonedDateTime.[[TimeZone]], calendar).
        Ok(create_temporal(
            agent,
            zoned_date_time.with_calendar(calendar),
            gc.into_nogc(),
        ))
    }

    /// ### [6.3.39 Temporal.ZonedDateTime.prototype.round ( roundTo )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.round)
    fn round<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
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
        // 21. Return ! CreateTemporalZonedDateTime(epochNanoseconds, timeZone, calendar).
        temporal_result(agent, zoned_date_time.round(options), gc)
    }

    /// ### [6.3.40 Temporal.ZonedDateTime.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalZonedDateTime(other).
        let other = to_temporal_zoned_date_time(agent, args.get(0).unbind(), None, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. If zonedDateTime.[[EpochNanoseconds]] ≠ other.[[EpochNanoseconds]], return false.
        // 5. If TimeZoneEquals(zonedDateTime.[[TimeZone]], other.[[TimeZone]]) is false, return
        //    false.
        // 6. Return CalendarEquals(zonedDateTime.[[Calendar]], other.[[Calendar]]).
        temporal_value(agent, zoned_date_time.equals(&other), gc.into_nogc()).map(Value::from)
    }

    /// ### [6.3.41 Temporal.ZonedDateTime.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 5. Let showCalendar be ? GetTemporalShowCalendarNameOption(resolvedOptions).
        let show_calendar = options
            .calendar_name(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let digits be ? GetTemporalFractionalSecondDigitsOption(resolvedOptions).
        let precision = options
            .fractional_second_digits(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 7. Let showOffset be ? GetTemporalShowOffsetOption(resolvedOptions).
        let show_offset = options
            .show_offset(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 8. Let roundingMode be ? GetRoundingModeOption(resolvedOptions, trunc).
        let rounding_mode = options
            .rounding_mode(agent, RoundingMode::Trunc, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 9. Let smallestUnit be ? GetTemporalUnitValuedOption(resolvedOptions, "smallestUnit",
        //    unset).
        let smallest_unit = options
            .unit(agent, BUILTIN_STRING_MEMORY.smallestUnit, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 10. Let showTimeZone be ? GetTemporalShowTimeZoneNameOption(resolvedOptions).
        let show_time_zone = options
            .time_zone_name(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 11. Perform ? ValidateTemporalUnitValue(smallestUnit, time).
        // 12. If smallestUnit is hour, throw a RangeError exception.
        // 13. Let precision be ToSecondsStringPrecisionRecord(smallestUnit, digits).
        let options =
            seconds_text_options(agent, precision, rounding_mode, smallest_unit, gc.nogc())
                .map_err(JsError::unbind)?;
        // 14. Return TemporalZonedDateTimeToString(zonedDateTime, precision.[[Precision]],
        //     showCalendar, showTimeZone, showOffset, precision.[[Increment]],
        //     precision.[[Unit]], roundingMode).
        let text =
            zoned_date_time.to_ixdtf_string(show_offset, show_time_zone, show_calendar, options);
        temporal_text(agent, text, gc)
    }

    /// ### [6.3.43 Temporal.ZonedDateTime.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Return TemporalZonedDateTimeToString(zonedDateTime, auto, auto, auto, auto).
        let text = zoned_date_time.to_ixdtf_string(
            DisplayOffset::Auto,
            DisplayTimeZone::Auto,
            DisplayCalendar::Auto,
            ToStringRoundingOptions::default(),
        );
        temporal_text(agent, text, gc)
    }

    /// ### [6.3.44 Temporal.ZonedDateTime.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<ZonedDateTime>(agent, "Temporal.ZonedDateTime.compare", gc)
    }

    /// ### [6.3.45 Temporal.ZonedDateTime.prototype.startOfDay ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.startofday)
    fn start_of_day<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        temporal_result(agent, zoned_date_time.start_of_day(), gc)
    }

    /// ### [6.3.46 Temporal.ZonedDateTime.prototype.getTimeZoneTransition ( directionParam )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.gettimezonetransition)
    fn get_time_zone_transition<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let zoned_date_time: ZonedDateTime =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 4. If directionParam is undefined, throw a TypeError exception.
        // 5. If directionParam is a String, then set directionParam to an object with the
        //    property direction.
        // 6. Else, set directionParam to ? GetOptionsObject(directionParam).
        let name = BUILTIN_STRING_MEMORY.direction;
        let options = TemporalOptions::with_text(agent, args.get(0), name, gc.nogc())
            .map_err(JsError::unbind)?;
        // 7. Let direction be ? GetDirectionOption(directionParam).
        let direction = options
            .direction(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 8. If IsOffsetTimeZoneIdentifier(timeZone) is true, return null.
        // 11. If transition is null, return null.
        // 12. Return ! CreateTemporalZonedDateTime(transition, timeZone,
        //     zonedDateTime.[[Calendar]]).
        let gc = gc.into_nogc();
        let transition = zoned_date_time.get_time_zone_transition(direction);
        match temporal_value(agent, transition, gc)? {
            Some(transition) => Ok(create_temporal(agent, transition, gc)),
            None => Ok(Value::Null),
        }
    }

    /// ### [6.3.47 Temporal.ZonedDateTime.prototype.toInstant ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.toinstant)
    fn to_instant<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let zoned_date_time: ZonedDateTime = require_temporal(agent, this_value, gc)?;
        Ok(create_temporal(agent, zoned_date_time.to_instant(), gc))
    }

    /// ### [6.3.48 Temporal.ZonedDateTime.prototype.toPlainDate ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.toplaindate)
    fn to_plain_date<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let zoned_date_time: ZonedDateTime = require_temporal(agent, this_value, gc)?;
        Ok(create_temporal(agent, zoned_date_time.to_plain_date(), gc))
    }

    /// ### [6.3.49 Temporal.ZonedDateTime.prototype.toPlainTime ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.toplaintime)
    fn to_plain_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let zoned_date_time: ZonedDateTime = require_temporal(agent, this_value, gc)?;
        Ok(create_temporal(agent, zoned_date_time.to_plain_time(), gc))
    }

    /// ### [6.3.50 Temporal.ZonedDateTime.prototype.toPlainDateTime ( )](https://tc39.es/proposal-temporal/#sec-temporal.zoneddatetime.prototype.toplaindatetime)
    fn to_plain_date_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let zoned_date_time: ZonedDateTime = require_temporal(agent, this_value, gc)?;
        Ok(create_temporal(
            agent,
            zoned_date_time.to_plain_date_time(),
            gc,
        ))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_zoned_date_time_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_zoned_date_time();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(50)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_ZonedDateTime.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<CalendarId<ZonedDateTime>>()
            .with_builtin_function_getter_property::<TimeZoneId<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Era<ZonedDateTime>>()
            .with_builtin_function_getter_property::<EraYear<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Year<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Month<ZonedDateTime>>()
            .with_builtin_function_getter_property::<MonthCodeOf<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Day<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Hour<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Minute<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Second<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Millisecond<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Microsecond<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Nanosecond<ZonedDateTime>>()
            .with_builtin_function_getter_property::<EpochMilliseconds<ZonedDateTime>>()
            .with_builtin_function_getter_property::<EpochNanosecondsOf<ZonedDateTime>>()
            .with_builtin_function_getter_property::<DayOfWeek<ZonedDateTime>>()
            .with_builtin_function_getter_property::<DayOfYear<ZonedDateTime>>()
            .with_builtin_function_getter_property::<WeekOfYear<ZonedDateTime>>()
            .with_builtin_function_getter_property::<YearOfWeek<ZonedDateTime>>()
            .with_builtin_function_getter_property::<HoursInDay<ZonedDateTime>>()
            .with_builtin_function_getter_property::<DaysInWeek<ZonedDateTime>>()
            .with_builtin_function_getter_property::<DaysInMonth<ZonedDateTime>>()
            .with_builtin_function_getter_property::<DaysInYear<ZonedDateTime>>()
            .with_builtin_function_getter_property::<MonthsInYear<ZonedDateTime>>()
            .with_builtin_function_getter_property::<InLeapYear<ZonedDateTime>>()
            .with_builtin_function_getter_property::<OffsetNanoseconds<ZonedDateTime>>()
            .with_builtin_function_getter_property::<Offset<ZonedDateTime>>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<WithPlainTime>()
            .with_builtin_function_property::<WithTimeZone>()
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
            .with_builtin_function_property::<StartOfDay>()
            .with_builtin_function_property::<GetTimeZoneTransition>()
            .with_builtin_function_property::<ToInstant>()
            .with_builtin_function_property::<ToPlainDate>()
            .with_builtin_function_property::<ToPlainTime>()
            .with_builtin_function_property::<ToPlainDateTime>()
            .build();
    }
}
