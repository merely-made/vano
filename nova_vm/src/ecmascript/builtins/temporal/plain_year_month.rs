// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    PlainYearMonth, options::DisplayCalendar, parsers::intermediates::ParsedDate,
    partial::PartialYearMonth,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, CalendarId, DaysInMonth, DaysInYear, Era,
        EraYear, ExceptionType, Field, InLeapYear, JsError, JsResult, Month, MonthCodeOf,
        MonthsInYear, Needed, Object, Realm, String, TemporalOptions, Value, Year, as_u8,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        calendar_argument, construct_temporal, create_temporal, get_overflow_option,
        get_temporal_calendar_with_iso_default, parse_date_text, prepare_calendar_fields,
        require_date_fields, require_new_target, require_partial_temporal_object, require_string,
        require_temporal, temporal_constructor, temporal_function, temporal_object,
        temporal_result, temporal_value, throw_range_error, throw_value_of,
        to_integer_with_truncation, to_temporal_duration,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [9 Temporal.PlainYearMonth Objects](https://tc39.es/proposal-temporal/#sec-temporal-plainyearmonth-objects)
    ///
    /// A Temporal.PlainYearMonth object is an Object that contains integers
    /// corresponding to a particular year and month in a particular calendar.
    TemporalPlainYearMonth, PlainYearMonth, PlainYearMonthRecord, plain_year_months, PlainYearMonth
);

/// ### [9.5.2 ToTemporalYearMonth ( item, optional options )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalyearmonth)
fn to_temporal_year_month<'gc>(
    agent: &mut Agent,
    item: Value,
    options: Option<&Scoped<Value<'static>>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, PlainYearMonth> {
    // 2. If item is an Object, then
    if let Ok(object) = Object::try_from(item) {
        // a. If item has an [[InitializedTemporalYearMonth]] internal slot, then
        if let Object::PlainYearMonth(object) = object {
            let year_month = object.get(agent).value.clone();
            // i. Let resolvedOptions be ? GetOptionsObject(options).
            // ii. Perform ? GetTemporalOverflowOption(resolvedOptions).
            get_overflow_option(agent, options, gc)?;
            // iii. Return ! CreateTemporalYearMonth(item.[[ISODate]], item.[[Calendar]]).
            return Ok(year_month);
        }
        let object = object.scope(agent, gc.nogc());
        // b. Let calendar be ? GetTemporalCalendarIdentifierWithISODefault(item).
        let calendar =
            get_temporal_calendar_with_iso_default(agent, object.get(agent), gc.reborrow())
                .map_err(JsError::unbind)?;
        // c. Let fields be ? PrepareCalendarFields(calendar, item, « year, month, month-code »,
        //    «», «»).
        let fields = prepare_calendar_fields(
            agent,
            &calendar,
            &object,
            Field::YEAR_MONTH,
            Needed::None,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // d. Let resolvedOptions be ? GetOptionsObject(options).
        // e. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
        // f. Let isoDate be ? CalendarYearMonthFromFields(calendar, fields, overflow).
        // g. Return ! CreateTemporalYearMonth(isoDate, calendar).
        require_date_fields(agent, &fields.date, false, gc.nogc()).map_err(JsError::unbind)?;
        let year_month = PlainYearMonth::from_partial(
            PartialYearMonth {
                calendar_fields: fields.date.into(),
                calendar,
            },
            Some(overflow),
        );
        return temporal_value(agent, year_month, gc.into_nogc());
    }
    // 3. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item, "a year and month", gc.nogc()).unbind()?;
    // 4. Let result be ? ParseISODateTime(item, « TemporalYearMonthString »).
    // 7. Set calendar to ? CanonicalizeCalendar(calendar).
    let parsed = parse_date_text(text.as_bytes(agent), ParsedDate::year_month_from_utf8);
    let parsed = temporal_value(agent, parsed, gc.nogc()).map_err(JsError::unbind)?;
    // 8. Let resolvedOptions be ? GetOptionsObject(options).
    // 9. Perform ? GetTemporalOverflowOption(resolvedOptions).
    get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
    // 11. If ISOYearMonthWithinLimits(isoDate) is false, throw a RangeError exception.
    // 14. Set isoDate to ? CalendarYearMonthFromFields(calendar, result, constrain).
    // 15. Return ! CreateTemporalYearMonth(isoDate, calendar).
    temporal_value(agent, PlainYearMonth::from_parsed(parsed), gc.into_nogc())
}

/// ### [9.5.8 AddDurationToYearMonth ( operation, yearMonth, temporalDurationLike, options )](https://tc39.es/proposal-temporal/#sec-temporal-adddurationtoyearmonth)
fn add_duration_to_year_month<'gc, const IS_ADD: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let year_month: PlainYearMonth =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Let duration be ? ToTemporalDuration(temporalDurationLike).
    let duration = to_temporal_duration(agent, args.get(0).unbind(), gc.reborrow())
        .map_err(JsError::unbind)?;
    // 4. Let resolvedOptions be ? GetOptionsObject(options).
    // 5. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
    let overflow =
        get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
    // 2. If operation is subtract, set duration to CreateNegatedTemporalDuration(duration).
    // 12. Let addedDate be ? CalendarDateAdd(calendar, date, durationToAdd, overflow).
    // 14. Let isoDate be ? CalendarYearMonthFromFields(calendar, addedDateFields, overflow).
    // 15. Return ! CreateTemporalYearMonth(isoDate, calendar).
    let result = if IS_ADD {
        year_month.add(&duration, overflow)
    } else {
        year_month.subtract(&duration, overflow)
    };
    temporal_result(agent, result, gc)
}

/// ### [9.5.7 DifferenceTemporalPlainYearMonth ( operation, yearMonth, other, options )](https://tc39.es/proposal-temporal/#sec-temporal-differencetemporalplainyearmonth)
fn difference_temporal_plain_year_month<'gc, const IS_UNTIL: bool>(
    agent: &mut Agent,
    this_value: Value,
    args: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = args.get(1).scope(agent, gc.nogc());
    let year_month: PlainYearMonth =
        require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
    // 1. Set other to ? ToTemporalYearMonth(other).
    let other = to_temporal_year_month(agent, args.get(0).unbind(), None, gc.reborrow())
        .map_err(JsError::unbind)?;
    // 3. If CalendarEquals(calendar, other.[[Calendar]]) is false, throw a RangeError exception.
    if year_month.calendar() != other.calendar() {
        return throw_range_error(
            agent,
            "the months have different calendars".into(),
            gc.into_nogc(),
        );
    }
    // 4. Let resolvedOptions be ? GetOptionsObject(options).
    let options = options.get(agent);
    let options = TemporalOptions::new(agent, options, gc.nogc()).map_err(JsError::unbind)?;
    // 5. Let settings be ? GetDifferenceSettings(operation, resolvedOptions, date, « week, day »,
    //    month, year).
    let settings = options
        .difference_settings(agent, gc.reborrow())
        .map_err(JsError::unbind)?;
    let result = if IS_UNTIL {
        year_month.until(&other, settings)
    } else {
        year_month.since(&other, settings)
    };
    temporal_result(agent, result, gc)
}

temporal_constructor!(
    TemporalPlainYearMonthConstructor,
    TemporalPlainYearMonth,
    PlainYearMonth,
    2
);
temporal_function!(
    TemporalPlainYearMonthFrom,
    from,
    1,
    TemporalPlainYearMonthConstructor::from
);
temporal_function!(
    TemporalPlainYearMonthCompare,
    compare,
    2,
    TemporalPlainYearMonthConstructor::compare
);

impl TemporalPlainYearMonthConstructor {
    /// ### [9.1.1 Temporal.PlainYearMonth ( isoYear, isoMonth [ , calendar [ , referenceISODay ] ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<PlainYearMonth>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let [year, month, calendar, reference_day] =
            [0, 1, 2, 3].map(|index| args.get(index).scope(agent, gc.nogc()));
        // 3. Let y be ? ToIntegerWithTruncation(isoYear).
        let year = to_integer_with_truncation(agent, year.get(agent), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let m be ? ToIntegerWithTruncation(isoMonth).
        let month = to_integer_with_truncation(agent, month.get(agent), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. If calendar is undefined, set calendar to "iso8601".
        // 6. If calendar is not a String, throw a TypeError exception.
        // 7. Set calendar to ? CanonicalizeCalendar(calendar).
        let calendar =
            calendar_argument(agent, &calendar, gc.reborrow()).map_err(JsError::unbind)?;
        // 2. If referenceISODay is undefined, then
        // a. Set referenceISODay to 1𝔽.
        // 8. Let ref be ? ToIntegerWithTruncation(referenceISODay).
        let reference_day = reference_day.get(agent);
        let reference_day = if reference_day.is_undefined() {
            1.0
        } else {
            to_integer_with_truncation(agent, reference_day, gc.reborrow())
                .map_err(JsError::unbind)?
        };
        // 9. If IsValidISODate(y, m, ref) is false, throw a RangeError exception.
        // 10. Let isoDate be CreateISODateRecord(y, m, ref).
        // 11. Return ? CreateTemporalYearMonth(isoDate, calendar, NewTarget).
        let year_month = PlainYearMonth::try_new(
            year as i32,
            as_u8(month),
            Some(as_u8(reference_day)),
            calendar,
        );
        construct_temporal(agent, year_month, new_target.get(agent), gc)
    }

    /// ### [9.2.2 Temporal.PlainYearMonth.from ( item [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalYearMonth(item, options).
        let options = args.get(1).scope(agent, gc.nogc());
        let year_month =
            to_temporal_year_month(agent, args.get(0).unbind(), Some(&options), gc.reborrow())
                .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, year_month, gc.into_nogc()))
    }

    /// ### [9.2.3 Temporal.PlainYearMonth.compare ( one, two )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.compare)
    fn compare<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let two = args.get(1).scope(agent, gc.nogc());
        // 1. Set one to ? ToTemporalYearMonth(one).
        let one = to_temporal_year_month(agent, args.get(0).unbind(), None, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Set two to ? ToTemporalYearMonth(two).
        let two =
            to_temporal_year_month(agent, two.get(agent), None, gc).map_err(JsError::unbind)?;
        // 3. Return 𝔽(CompareISODate(one.[[ISODate]], two.[[ISODate]])).
        Ok(Value::from(one.compare_iso(&two) as i8))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_plain_year_month_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(3)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalPlainYearMonthFrom>()
            .with_builtin_function_property::<TemporalPlainYearMonthCompare>()
            .build();
    }
}

type Prototype = TemporalPlainYearMonthPrototype;
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(Add, add, 1, add_duration_to_year_month::<true>);
temporal_function!(Subtract, subtract, 1, add_duration_to_year_month::<false>);
temporal_function!(
    Until,
    until,
    1,
    difference_temporal_plain_year_month::<true>
);
temporal_function!(
    Since,
    since,
    1,
    difference_temporal_plain_year_month::<false>
);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);
temporal_function!(ToPlainDate, toPlainDate, 1, Prototype::to_plain_date);

pub(crate) struct TemporalPlainYearMonthPrototype;

impl TemporalPlainYearMonthPrototype {
    /// ### [9.3.13 Temporal.PlainYearMonth.prototype.with ( temporalYearMonthLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let year_month: PlainYearMonth =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If ? IsPartialTemporalObject(temporalYearMonthLike) is false, throw a TypeError
        //    exception.
        let fields = require_partial_temporal_object(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let partialYearMonth be ? PrepareCalendarFields(calendar, temporalYearMonthLike,
        //    « year, month, month-code », « », partial).
        let fields = prepare_calendar_fields(
            agent,
            year_month.calendar(),
            &fields,
            Field::YEAR_MONTH,
            Needed::One,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 8. Let resolvedOptions be ? GetOptionsObject(options).
        // 9. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, Some(&options), gc.reborrow()).map_err(JsError::unbind)?;
        // 7. Set fields to CalendarMergeFields(calendar, fields, partialYearMonth).
        // 10. Let isoDate be ? CalendarYearMonthFromFields(calendar, fields, overflow).
        // 11. Return ! CreateTemporalYearMonth(isoDate, calendar).
        let result = year_month.with(fields.date.into(), Some(overflow));
        temporal_result(agent, result, gc)
    }

    /// ### [9.3.18 Temporal.PlainYearMonth.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let year_month: PlainYearMonth =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalYearMonth(other).
        let other = to_temporal_year_month(agent, args.get(0).unbind(), None, gc)?;
        // 4. If CompareISODate(plainYearMonth.[[ISODate]], other.[[ISODate]]) ≠ 0, return false.
        // 5. Return CalendarEquals(plainYearMonth.[[Calendar]], other.[[Calendar]]).
        Ok(Value::from(year_month == other))
    }

    /// ### [9.3.19 Temporal.PlainYearMonth.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let year_month: PlainYearMonth =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 4. Let showCalendar be ? GetTemporalShowCalendarNameOption(resolvedOptions).
        let show_calendar = options
            .calendar_name(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. Return TemporalYearMonthToString(plainYearMonth, showCalendar).
        let text = year_month.to_ixdtf_string(show_calendar);
        Ok(String::from_string(agent, text, gc.into_nogc()).into())
    }

    /// ### [9.3.21 Temporal.PlainYearMonth.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let year_month: PlainYearMonth = require_temporal(agent, this_value, gc)?;
        // 3. Return TemporalYearMonthToString(plainYearMonth, auto).
        let text = year_month.to_ixdtf_string(DisplayCalendar::Auto);
        Ok(String::from_string(agent, text, gc).into())
    }

    /// ### [9.3.22 Temporal.PlainYearMonth.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<PlainYearMonth>(agent, "Temporal.PlainYearMonth.compare", gc)
    }

    /// ### [9.3.23 Temporal.PlainYearMonth.prototype.toPlainDate ( item )](https://tc39.es/proposal-temporal/#sec-temporal.plainyearmonth.prototype.toplaindate)
    fn to_plain_date<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let year_month: PlainYearMonth =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If item is not an Object, throw a TypeError exception.
        let Ok(item) = Object::try_from(args.get(0)) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "the day of the month must be given in an object",
                gc.into_nogc(),
            ));
        };
        let item = item.scope(agent, gc.nogc());
        // 6. Let inputFields be ? PrepareCalendarFields(calendar, item, « day », « », « »).
        let fields = prepare_calendar_fields(
            agent,
            year_month.calendar(),
            &item,
            Field::DAY,
            Needed::None,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 7. Let mergedFields be CalendarMergeFields(calendar, fields, inputFields).
        // 8. Let isoDate be ? CalendarDateFromFields(calendar, mergedFields, constrain).
        // 9. Return ! CreateTemporalDate(isoDate, calendar).
        temporal_result(agent, year_month.to_plain_date(Some(fields.date)), gc)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_plain_year_month_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_plain_year_month();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(23)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_PlainYearMonth.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<CalendarId<PlainYearMonth>>()
            .with_builtin_function_getter_property::<Era<PlainYearMonth>>()
            .with_builtin_function_getter_property::<EraYear<PlainYearMonth>>()
            .with_builtin_function_getter_property::<Year<PlainYearMonth>>()
            .with_builtin_function_getter_property::<Month<PlainYearMonth>>()
            .with_builtin_function_getter_property::<MonthCodeOf<PlainYearMonth>>()
            .with_builtin_function_getter_property::<DaysInYear<PlainYearMonth>>()
            .with_builtin_function_getter_property::<DaysInMonth<PlainYearMonth>>()
            .with_builtin_function_getter_property::<MonthsInYear<PlainYearMonth>>()
            .with_builtin_function_getter_property::<InLeapYear<PlainYearMonth>>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<Add>()
            .with_builtin_function_property::<Subtract>()
            .with_builtin_function_property::<Until>()
            .with_builtin_function_property::<Since>()
            .with_builtin_function_property::<Equals>()
            .with_builtin_function_property::<ToString>()
            .with_builtin_function_property::<ToLocaleString>()
            .with_builtin_function_property::<ToJSON>()
            .with_builtin_function_property::<ValueOf>()
            .with_builtin_function_property::<ToPlainDate>()
            .build();
    }
}
