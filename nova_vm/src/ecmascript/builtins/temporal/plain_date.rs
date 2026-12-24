// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    PlainDate, options::DisplayCalendar, parsers::intermediates::ParsedDate, partial::PartialDate,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, CalendarId, Day, DayOfWeek, DayOfYear,
        DaysInMonth, DaysInWeek, DaysInYear, Era, EraYear, Field, InLeapYear, JsError, JsResult,
        Month, MonthCodeOf, MonthsInYear, Needed, Object, Realm, String, TemporalOptions, Value,
        WeekOfYear, Year, YearOfWeek, as_u8,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        calendar_argument, construct_temporal, create_temporal, get, get_overflow_option,
        get_temporal_calendar_with_iso_default, parse_date_text, prepare_calendar_fields,
        require_date_fields, require_new_target, require_partial_temporal_object, require_string,
        require_temporal, temporal_constructor, temporal_function, temporal_object,
        temporal_result, temporal_value, throw_range_error, throw_value_of,
        to_integer_with_truncation, to_temporal_calendar, to_temporal_duration, to_temporal_time,
        to_temporal_time_zone, to_time_or_midnight,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [3 Temporal.PlainDate Objects](https://tc39.es/proposal-temporal/#sec-temporal-plaindate-objects)
    ///
    /// A Temporal.PlainDate object is an Object that contains integers
    /// corresponding to a particular year, month, and day in the ISO 8601
    /// calendar, as well as a calendar type.
    TemporalPlainDate, PlainDate, PlainDateRecord, plain_dates, PlainDate
);

/// ### [3.5.4 ToTemporalDate ( item, optional options )](https://tc39.es/proposal-temporal/#sec-temporal-totemporaldate)
pub(crate) fn to_temporal_date<'gc>(
    agent: &mut Agent,
    item: Value,
    options: Option<&Scoped<Value<'static>>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, PlainDate> {
    // 2. If item is an Object, then
    if let Ok(object) = Object::try_from(item) {
        // a. If item has an [[InitializedTemporalDate]] internal slot, then
        // b. If item has an [[InitializedTemporalZonedDateTime]] internal slot, then
        // c. If item has an [[InitializedTemporalDateTime]] internal slot, then
        let date = match object {
            Object::PlainDate(object) => Some(object.get(agent).value.clone()),
            Object::ZonedDateTime(object) => Some(object.get(agent).value.to_plain_date()),
            Object::PlainDateTime(object) => Some(object.get(agent).value.to_plain_date()),
            _ => None,
        };
        if let Some(date) = date {
            // i. Let resolvedOptions be ? GetOptionsObject(options).
            // ii. Perform ? GetTemporalOverflowOption(resolvedOptions).
            get_overflow_option(agent, options, gc)?;
            return Ok(date);
        }
        let object = object.scope(agent, gc.nogc());
        // d. Let calendar be ? GetTemporalCalendarIdentifierWithISODefault(item).
        let calendar =
            get_temporal_calendar_with_iso_default(agent, object.get(agent), gc.reborrow())
                .map_err(JsError::unbind)?;
        // e. Let fields be ? PrepareCalendarFields(calendar, item, « year, month, month-code,
        //    day », «», «»).
        let fields = prepare_calendar_fields(
            agent,
            &calendar,
            &object,
            Field::DATE,
            Needed::None,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // f. Let resolvedOptions be ? GetOptionsObject(options).
        // g. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
        // h. Let isoDate be ? CalendarDateFromFields(calendar, fields, overflow).
        // i. Return ! CreateTemporalDate(isoDate, calendar).
        require_date_fields(agent, &fields.date, true, gc.nogc()).map_err(JsError::unbind)?;
        let date = PlainDate::from_partial(
            PartialDate {
                calendar_fields: fields.date,
                calendar,
            },
            Some(overflow),
        );
        return temporal_value(agent, date, gc.into_nogc());
    }
    // 3. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item, "a date", gc.nogc()).unbind()?;
    // 4. Let result be ? ParseISODateTime(item, « TemporalDateTimeString[~Zoned] »).
    // 7. Set calendar to ? CanonicalizeCalendar(calendar).
    let parsed = parse_date_text(text.as_bytes(agent), ParsedDate::from_utf8);
    let parsed = temporal_value(agent, parsed, gc.nogc()).map_err(JsError::unbind)?;
    // 8. Let resolvedOptions be ? GetOptionsObject(options).
    // 9. Perform ? GetTemporalOverflowOption(resolvedOptions).
    get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
    // 11. Return ? CreateTemporalDate(isoDate, calendar).
    temporal_value(agent, PlainDate::from_parsed(parsed), gc.into_nogc())
}

/// ### [3.5.15 AddDurationToDate ( operation, temporalDate, temporalDurationLike, options )](https://tc39.es/proposal-temporal/#sec-temporal-adddurationtodate)
fn add_duration_to_date<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let date: PlainDate =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 2. Let duration be ? ToTemporalDuration(temporalDurationLike).
    let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 5. Let resolvedOptions be ? GetOptionsObject(options).
    // 6. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
    let overflow =
        get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
    // 3. If operation is subtract, set duration to CreateNegatedTemporalDuration(duration).
    // 7. Let result be ? CalendarDateAdd(calendar, temporalDate.[[ISODate]], dateDuration,
    //    overflow).
    // 8. Return ! CreateTemporalDate(result, calendar).
    let result = if IS_ADD {
        date.add(&duration, Some(overflow))
    } else {
        date.subtract(&duration, Some(overflow))
    };
    temporal_result(agent, result, gc)
}

/// ### [3.5.14 DifferenceTemporalPlainDate ( operation, temporalDate, other, options )](https://tc39.es/proposal-temporal/#sec-temporal-differencetemporalplaindate)
fn difference_temporal_plain_date<'gc, const IS_UNTIL: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let date: PlainDate =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalDate(other).
    let other = to_temporal_date(agent, args.get(0).unbind(), None, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 2. If CalendarEquals(temporalDate.[[Calendar]], other.[[Calendar]]) is false, throw a
    //    RangeError exception.
    if date.calendar() != other.calendar() {
        return throw_range_error(
            agent,
            "the dates have different calendars".into(),
            gc.into_nogc(),
        );
    }
    // 3. Let resolvedOptions be ? GetOptionsObject(options).
    let options = options.get(agent);
    let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
    // 4. Let settings be ? GetDifferenceSettings(operation, resolvedOptions, date, « », day, day).
    let settings = options
        .difference_settings(agent, gc.reborrow())
        .map_err(JsError::unbind)?;
    let result = if IS_UNTIL {
        date.until(&other, settings)
    } else {
        date.since(&other, settings)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(
    TemporalPlainDateConstructor,
    TemporalPlainDate,
    PlainDate,
    3
);
temporal_function!(
    TemporalPlainDateFrom,
    from,
    1,
    TemporalPlainDateConstructor::from
);
temporal_function!(
    TemporalPlainDateCompare,
    compare,
    2,
    TemporalPlainDateConstructor::compare
);

impl TemporalPlainDateConstructor {
    /// ### [3.1.1 Temporal.PlainDate ( isoYear, isoMonth, isoDay [ , calendar ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<PlainDate>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let [year, month, day, calendar] =
            [0, 1, 2, 3].map(|index| args.get(index).scope(agent, gc.nogc()));
        // 2. Let y be ? ToIntegerWithTruncation(isoYear).
        let year = to_integer_with_truncation(agent, year.get(agent), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 3. Let m be ? ToIntegerWithTruncation(isoMonth).
        let month = to_integer_with_truncation(agent, month.get(agent), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let d be ? ToIntegerWithTruncation(isoDay).
        let day = to_integer_with_truncation(agent, day.get(agent), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. If calendar is undefined, set calendar to "iso8601".
        // 6. If calendar is not a String, throw a TypeError exception.
        // 7. Set calendar to ? CanonicalizeCalendar(calendar).
        let calendar =
            calendar_argument(agent, &calendar, gc.reborrow()).map_err(JsError::unbind)?;
        // 8. If IsValidISODate(y, m, d) is false, throw a RangeError exception.
        // 9. Let isoDate be CreateISODateRecord(y, m, d).
        // 10. Return ? CreateTemporalDate(isoDate, calendar, NewTarget).
        let date = PlainDate::try_new(year as i32, as_u8(month), as_u8(day), calendar);
        construct_temporal(agent, date, new_target.get(agent), gc)
    }

    /// ### [3.2.2 Temporal.PlainDate.from ( item [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalDate(item, options).
        let options = args.get(1).scope(agent, gc.nogc());
        let date = to_temporal_date(agent, args.get(0).unbind(), Some(&options), gc.reborrow())
            .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, date, gc.into_nogc()))
    }

    /// ### [3.2.3 Temporal.PlainDate.compare ( one, two )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalDate(one).
        let one = to_temporal_date(agent, args.get(0).unbind(), None, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalDate(two).
        let two = to_temporal_date(agent, two.get(agent), None, gc).map_err(JsError::unbind)?;
        // 3. Return 𝔽(CompareISODate(one.[[ISODate]], two.[[ISODate]])).
        Ok(Value::from(one.compare_iso(&two) as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_plain_date_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(3)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalPlainDateFrom>()
            .with_builtin_function_property::<TemporalPlainDateCompare>()
            .build();
    }
}

type Prototype = TemporalPlainDatePrototype;
temporal_function!(
    ToPlainYearMonth,
    toPlainYearMonth,
    0,
    Prototype::to_plain_year_month
);
temporal_function!(
    ToPlainMonthDay,
    toPlainMonthDay,
    0,
    Prototype::to_plain_month_day
);
temporal_function!(Add, add, 1, add_duration_to_date::<true>);
temporal_function!(Subtract, subtract, 1, add_duration_to_date::<false>);
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(WithCalendar, withCalendar, 1, Prototype::with_calendar);
temporal_function!(Until, until, 1, difference_temporal_plain_date::<true>);
temporal_function!(Since, since, 1, difference_temporal_plain_date::<false>);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(
    ToPlainDateTime,
    toPlainDateTime,
    0,
    Prototype::to_plain_date_time
);
temporal_function!(
    ToZonedDateTime,
    toZonedDateTime,
    1,
    Prototype::to_zoned_date_time
);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);

pub(crate) struct TemporalPlainDatePrototype;

impl TemporalPlainDatePrototype {
    /// ### [3.3.19 Temporal.PlainDate.prototype.toPlainYearMonth ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.toplainyearmonth)
    fn to_plain_year_month<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        temporal_result(agent, date.to_plain_year_month(), gc)
    }

    /// ### [3.3.20 Temporal.PlainDate.prototype.toPlainMonthDay ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.toplainmonthday)
    fn to_plain_month_day<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        temporal_result(agent, date.to_plain_month_day(), gc)
    }

    /// ### [3.3.23 Temporal.PlainDate.prototype.with ( temporalDateLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If ? IsPartialTemporalObject(temporalDateLike) is false, throw a TypeError exception.
        let fields = require_partial_temporal_object(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let partialDate be ? PrepareCalendarFields(calendar, temporalDateLike, « year,
        //    month, month-code, day », « », partial).
        let fields = prepare_calendar_fields(
            agent,
            date.calendar(),
            &fields,
            Field::DATE,
            Needed::One,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 8. Let resolvedOptions be ? GetOptionsObject(options).
        // 9. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
        // 7. Set fields to CalendarMergeFields(calendar, fields, partialDate).
        // 10. Let isoDate be ? CalendarDateFromFields(calendar, fields, overflow).
        // 11. Return ! CreateTemporalDate(isoDate, calendar).
        temporal_result(agent, date.with(fields.date, Some(overflow)), gc)
    }

    /// ### [3.3.24 Temporal.PlainDate.prototype.withCalendar ( calendarLike )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.withcalendar)
    fn with_calendar<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let calendar be ? ToTemporalCalendarIdentifier(calendarLike).
        let calendar = to_temporal_calendar(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Return ! CreateTemporalDate(plainDate.[[ISODate]], calendar).
        Ok(create_temporal(
            agent,
            date.with_calendar(calendar),
            gc.into_nogc(),
        ))
    }

    /// ### [3.3.27 Temporal.PlainDate.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalDate(other).
        let other = to_temporal_date(agent, args.get(0).unbind(), None, gc)?;
        // 4. If CompareISODate(plainDate.[[ISODate]], other.[[ISODate]]) ≠ 0, return false.
        // 5. Return CalendarEquals(plainDate.[[Calendar]], other.[[Calendar]]).
        Ok(Value::from(date == other))
    }

    /// ### [3.3.28 Temporal.PlainDate.prototype.toPlainDateTime ( [ temporalTime ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.toplaindatetime)
    fn to_plain_date_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let time be ? ToTimeRecordOrMidnight(temporalTime).
        let time = to_time_or_midnight(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. Return ? CreateTemporalDateTime(isoDateTime, plainDate.[[Calendar]]).
        temporal_result(agent, date.to_plain_date_time(time), gc)
    }

    /// ### [3.3.29 Temporal.PlainDate.prototype.toZonedDateTime ( item )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.tozoneddatetime)
    fn to_zoned_date_time<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        let item = args.get(0).unbind();
        let (time_zone, time) = if let Ok(object) = Object::try_from(item) {
            // 3. If item is an Object, then
            let object = object.scope(agent, gc.nogc());
            // a. Let timeZoneLike be ? Get(item, "timeZone").
            let key = BUILTIN_STRING_MEMORY.timeZone.to_property_key();
            let time_zone = get(agent, object.get(agent), key, gc.reborrow()).unbind()?;
            if time_zone.is_undefined() {
                // b. If timeZoneLike is undefined, then
                // i. Let timeZone be ? ToTemporalTimeZoneIdentifier(item).
                // ii. Let temporalTime be undefined.
                let item = object.get(agent).into();
                let time_zone =
                    to_temporal_time_zone(agent, item, gc.reborrow()).map_err(JsError::unbind)?;
                (time_zone, None)
            } else {
                // c. Else,
                // i. Let timeZone be ? ToTemporalTimeZoneIdentifier(timeZoneLike).
                let time_zone = to_temporal_time_zone(agent, time_zone, gc.reborrow())
                    .map_err(JsError::unbind)?;
                // ii. Let temporalTime be ? Get(item, "plainTime").
                let key = BUILTIN_STRING_MEMORY.plainTime.to_property_key();
                let time = get(agent, object.get(agent), key, gc.reborrow()).unbind()?;
                // 5. If temporalTime is undefined, then
                // a. Let epochNs be ? GetStartOfDay(timeZone, plainDate.[[ISODate]]).
                // 6. Else,
                // a. Set temporalTime to ? ToTemporalTime(temporalTime).
                let time = if time.is_undefined() {
                    None
                } else {
                    Some(
                        to_temporal_time(agent, time, None, gc.reborrow())
                            .map_err(JsError::unbind)?,
                    )
                };
                (time_zone, time)
            }
        } else {
            // 4. Else,
            // a. Let timeZone be ? ToTemporalTimeZoneIdentifier(item).
            // b. Let temporalTime be undefined.
            let time_zone =
                to_temporal_time_zone(agent, item, gc.reborrow()).map_err(JsError::unbind)?;
            (time_zone, None)
        };
        // 7. Return ! CreateTemporalZonedDateTime(epochNs, timeZone, plainDate.[[Calendar]]).
        temporal_result(agent, date.to_zoned_date_time(time_zone, time), gc)
    }

    /// ### [3.3.30 Temporal.PlainDate.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let date: PlainDate =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 4. Let showCalendar be ? GetTemporalShowCalendarNameOption(resolvedOptions).
        let show_calendar = options
            .calendar_name(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. Return TemporalDateToString(plainDate, showCalendar).
        let text = date.to_ixdtf_string(show_calendar);
        Ok(String::from_string(agent, text, gc.into_nogc()).into())
    }

    /// ### [3.3.32 Temporal.PlainDate.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let date: PlainDate = require_temporal(agent, this_value, gc)?;
        // 3. Return TemporalDateToString(plainDate, auto).
        let text = date.to_ixdtf_string(DisplayCalendar::Auto);
        Ok(String::from_string(agent, text, gc).into())
    }

    /// ### [3.3.33 Temporal.PlainDate.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.plaindate.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<PlainDate>(agent, "Temporal.PlainDate.compare", gc)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_plain_date_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_plain_date();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(33)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_PlainDate.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<CalendarId<PlainDate>>()
            .with_builtin_function_getter_property::<Era<PlainDate>>()
            .with_builtin_function_getter_property::<EraYear<PlainDate>>()
            .with_builtin_function_getter_property::<Year<PlainDate>>()
            .with_builtin_function_getter_property::<Month<PlainDate>>()
            .with_builtin_function_getter_property::<MonthCodeOf<PlainDate>>()
            .with_builtin_function_getter_property::<Day<PlainDate>>()
            .with_builtin_function_getter_property::<DayOfWeek<PlainDate>>()
            .with_builtin_function_getter_property::<DayOfYear<PlainDate>>()
            .with_builtin_function_getter_property::<WeekOfYear<PlainDate>>()
            .with_builtin_function_getter_property::<YearOfWeek<PlainDate>>()
            .with_builtin_function_getter_property::<DaysInWeek<PlainDate>>()
            .with_builtin_function_getter_property::<DaysInMonth<PlainDate>>()
            .with_builtin_function_getter_property::<DaysInYear<PlainDate>>()
            .with_builtin_function_getter_property::<MonthsInYear<PlainDate>>()
            .with_builtin_function_getter_property::<InLeapYear<PlainDate>>()
            .with_builtin_function_property::<ToPlainYearMonth>()
            .with_builtin_function_property::<ToPlainMonthDay>()
            .with_builtin_function_property::<Add>()
            .with_builtin_function_property::<Subtract>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<WithCalendar>()
            .with_builtin_function_property::<Until>()
            .with_builtin_function_property::<Since>()
            .with_builtin_function_property::<Equals>()
            .with_builtin_function_property::<ToPlainDateTime>()
            .with_builtin_function_property::<ToZonedDateTime>()
            .with_builtin_function_property::<ToString>()
            .with_builtin_function_property::<ToLocaleString>()
            .with_builtin_function_property::<ToJSON>()
            .with_builtin_function_property::<ValueOf>()
            .build();
    }
}
