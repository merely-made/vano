// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{
    PlainMonthDay,
    options::{DisplayCalendar, Overflow},
    parsers::intermediates::ParsedDate,
    partial::PartialDate,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, CalendarId, Day, ExceptionType, Field,
        JsError, JsResult, MonthCodeOf, Needed, Object, Realm, String, TemporalOptions, Value,
        as_u8,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        calendar_argument, construct_temporal, create_temporal, get_overflow_option,
        get_temporal_calendar_with_iso_default, parse_date_text, prepare_calendar_fields,
        require_new_target, require_partial_temporal_object, require_string, require_temporal,
        temporal_constructor, temporal_function, temporal_object, temporal_result, temporal_value,
        throw_value_of, to_integer_with_truncation,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, WellKnownSymbols},
};

temporal_object!(
    /// ## [10 Temporal.PlainMonthDay Objects](https://tc39.es/proposal-temporal/#sec-temporal-plainmonthday-objects)
    ///
    /// A Temporal.PlainMonthDay object is an Object that contains integers
    /// corresponding to a particular month and day in a particular calendar.
    TemporalPlainMonthDay, PlainMonthDay, PlainMonthDayRecord, plain_month_days, PlainMonthDay
);

/// ### [10.5.1 ToTemporalMonthDay ( item, optional options )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalmonthday)
fn to_temporal_month_day<'gc>(
    agent: &mut Agent,
    item: Value,
    options: Option<&Scoped<Value<'static>>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, PlainMonthDay> {
    // 2. If item is an Object, then
    if let Ok(object) = Object::try_from(item) {
        // a. If item has an [[InitializedTemporalMonthDay]] internal slot, then
        if let Object::PlainMonthDay(object) = object {
            let month_day = object.get(agent).value.clone();
            // i. Let resolvedOptions be ? GetOptionsObject(options).
            // ii. Perform ? GetTemporalOverflowOption(resolvedOptions).
            get_overflow_option(agent, options, gc)?;
            // iii. Return ! CreateTemporalMonthDay(item.[[ISODate]], item.[[Calendar]]).
            return Ok(month_day);
        }
        let object = object.scope(agent, gc.nogc());
        // b. Let calendar be ? GetTemporalCalendarIdentifierWithISODefault(item).
        let calendar =
            get_temporal_calendar_with_iso_default(agent, object.get(agent), gc.reborrow())
                .map_err(JsError::unbind)?;
        // c. Let fields be ? PrepareCalendarFields(calendar, item, « year, month, month-code,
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
        // d. Let resolvedOptions be ? GetOptionsObject(options).
        // e. Let overflow be ? GetTemporalOverflowOption(resolvedOptions).
        let overflow =
            get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
        // f. Let isoDate be ? CalendarMonthDayFromFields(calendar, fields, overflow).
        // g. Return ! CreateTemporalMonthDay(isoDate, calendar).
        let month_day = PlainMonthDay::from_partial(
            PartialDate {
                calendar_fields: fields.date,
                calendar,
            },
            Some(overflow),
        );
        return temporal_value(agent, month_day, gc.into_nogc());
    }
    // 3. If item is not a String, throw a TypeError exception.
    let text = require_string(agent, item, "a month and day", gc.nogc()).unbind()?;
    // 4. Let result be ? ParseISODateTime(item, « TemporalMonthDayString »).
    // 7. Set calendar to ? CanonicalizeCalendar(calendar).
    let parsed = parse_date_text(text.as_bytes(agent), ParsedDate::month_day_from_utf8);
    let parsed = temporal_value(agent, parsed, gc.nogc()).map_err(JsError::unbind)?;
    // 8. Let resolvedOptions be ? GetOptionsObject(options).
    // 9. Perform ? GetTemporalOverflowOption(resolvedOptions).
    get_overflow_option(agent, options, gc.reborrow()).map_err(JsError::unbind)?;
    // 15. Set isoDate to ? CalendarMonthDayFromFields(calendar, result, constrain).
    // 16. Return ! CreateTemporalMonthDay(isoDate, calendar).
    temporal_value(agent, PlainMonthDay::from_parsed(parsed), gc.into_nogc())
}

temporal_constructor!(
    TemporalPlainMonthDayConstructor,
    TemporalPlainMonthDay,
    PlainMonthDay,
    2
);
temporal_function!(
    TemporalPlainMonthDayFrom,
    from,
    1,
    TemporalPlainMonthDayConstructor::from
);

impl TemporalPlainMonthDayConstructor {
    /// ### [10.1.1 Temporal.PlainMonthDay ( isoMonth, isoDay [ , calendar [ , referenceISOYear ] ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday)
    fn constructor<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let new_target = require_new_target::<PlainMonthDay>(agent, new_target, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        let [month, day, calendar, reference_year] =
            [0, 1, 2, 3].map(|index| args.get(index).scope(agent, gc.nogc()));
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
        // 2. If referenceISOYear is undefined, then
        // a. Set referenceISOYear to 1972𝔽 (the first ISO 8601 leap year after the epoch).
        // 8. Let y be ? ToIntegerWithTruncation(referenceISOYear).
        let reference_year = reference_year.get(agent);
        let reference_year = if reference_year.is_undefined() {
            1972.0
        } else {
            to_integer_with_truncation(agent, reference_year, gc.reborrow())
                .map_err(JsError::unbind)?
        };
        // 9. If IsValidISODate(y, m, d) is false, throw a RangeError exception.
        // 10. Let isoDate be CreateISODateRecord(y, m, d).
        // 11. Return ? CreateTemporalMonthDay(isoDate, calendar, NewTarget).
        let month_day = PlainMonthDay::new_with_overflow(
            as_u8(month),
            as_u8(day),
            calendar,
            Overflow::Reject,
            Some(reference_year as i32),
        );
        construct_temporal(agent, month_day, new_target.get(agent), gc)
    }

    /// ### [10.2.2 Temporal.PlainMonthDay.from ( item [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.from)
    fn from<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? ToTemporalMonthDay(item, options).
        let options = args.get(1).scope(agent, gc.nogc());
        let month_day =
            to_temporal_month_day(agent, args.get(0).unbind(), Some(&options), gc.reborrow())
                .map_err(JsError::unbind)?;
        Ok(create_temporal(agent, month_day, gc.into_nogc()))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let prototype = intrinsics.temporal_plain_month_day_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(2)
            .with_prototype_property(prototype.into())
            .with_builtin_function_property::<TemporalPlainMonthDayFrom>()
            .build();
    }
}

type Prototype = TemporalPlainMonthDayPrototype;
temporal_function!(With, with, 1, Prototype::with);
temporal_function!(Equals, equals, 1, Prototype::equals);
temporal_function!(ToString, toString, 0, Prototype::to_string);
temporal_function!(ToLocaleString, toLocaleString, 0, Prototype::to_json);
temporal_function!(ToJSON, toJSON, 0, Prototype::to_json);
temporal_function!(ValueOf, valueOf, 0, Prototype::value_of);
temporal_function!(ToPlainDate, toPlainDate, 1, Prototype::to_plain_date);

pub(crate) struct TemporalPlainMonthDayPrototype;

impl TemporalPlainMonthDayPrototype {
    /// ### [10.3.6 Temporal.PlainMonthDay.prototype.with ( temporalMonthDayLike [ , options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.prototype.with)
    fn with<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let options = args.get(1).scope(agent, gc.nogc());
        let month_day: PlainMonthDay =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If ? IsPartialTemporalObject(temporalMonthDayLike) is false, throw a TypeError
        //    exception.
        let fields = require_partial_temporal_object(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 6. Let partialMonthDay be ? PrepareCalendarFields(calendar, temporalMonthDayLike,
        //    « year, month, month-code, day », « », partial).
        let fields = prepare_calendar_fields(
            agent,
            month_day.calendar(),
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
        // 7. Set fields to CalendarMergeFields(calendar, fields, partialMonthDay).
        // 10. Let isoDate be ? CalendarMonthDayFromFields(calendar, fields, overflow).
        // 11. Return ! CreateTemporalMonthDay(isoDate, calendar).
        temporal_result(agent, month_day.with(fields.date, Some(overflow)), gc)
    }

    /// ### [10.3.7 Temporal.PlainMonthDay.prototype.equals ( other )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.prototype.equals)
    fn equals<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let month_day: PlainMonthDay =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Set other to ? ToTemporalMonthDay(other).
        let other = to_temporal_month_day(agent, args.get(0).unbind(), None, gc)?;
        // 4. If CompareISODate(plainMonthDay.[[ISODate]], other.[[ISODate]]) ≠ 0, return false.
        // 5. Return CalendarEquals(plainMonthDay.[[Calendar]], other.[[Calendar]]).
        Ok(Value::from(month_day == other))
    }

    /// ### [10.3.8 Temporal.PlainMonthDay.prototype.toString ( [ options ] )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let month_day: PlainMonthDay =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. Let resolvedOptions be ? GetOptionsObject(options).
        let options =
            TemporalOptions::new(agent, args.get(0), gc.nogc()).map_err(JsError::unbind)?;
        // 4. Let showCalendar be ? GetTemporalShowCalendarNameOption(resolvedOptions).
        let show_calendar = options
            .calendar_name(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 5. Return TemporalMonthDayToString(plainMonthDay, showCalendar).
        let text = month_day.to_ixdtf_string(show_calendar);
        Ok(String::from_string(agent, text, gc.into_nogc()).into())
    }

    /// ### [10.3.10 Temporal.PlainMonthDay.prototype.toJSON ( )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.prototype.tojson)
    ///
    /// Without ECMA-402 toLocaleString does the same.
    fn to_json<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let month_day: PlainMonthDay = require_temporal(agent, this_value, gc)?;
        // 3. Return TemporalMonthDayToString(plainMonthDay, auto).
        let text = month_day.to_ixdtf_string(DisplayCalendar::Auto);
        Ok(String::from_string(agent, text, gc).into())
    }

    /// ### [10.3.11 Temporal.PlainMonthDay.prototype.valueOf ( )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.prototype.valueof)
    fn value_of<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        throw_value_of::<PlainMonthDay>(agent, "the function equals", gc)
    }

    /// ### [10.3.12 Temporal.PlainMonthDay.prototype.toPlainDate ( item )](https://tc39.es/proposal-temporal/#sec-temporal.plainmonthday.prototype.toplaindate)
    fn to_plain_date<'gc>(
        agent: &mut Agent,
        this_value: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let month_day: PlainMonthDay =
            require_temporal(agent, this_value, gc.nogc()).map_err(JsError::unbind)?;
        // 3. If item is not an Object, throw a TypeError exception.
        let Ok(item) = Object::try_from(args.get(0)) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "the year must be given in an object",
                gc.into_nogc(),
            ));
        };
        let item = item.scope(agent, gc.nogc());
        // 6. Let inputFields be ? PrepareCalendarFields(calendar, item, « year », « », « »).
        let fields = prepare_calendar_fields(
            agent,
            month_day.calendar(),
            &item,
            Field::YEAR,
            Needed::None,
            gc.reborrow(),
        )
        .map_err(JsError::unbind)?;
        // 7. Let mergedFields be CalendarMergeFields(calendar, fields, inputFields).
        // 8. Let isoDate be ? CalendarDateFromFields(calendar, mergedFields, constrain).
        // 9. Return ! CreateTemporalDate(isoDate, calendar).
        temporal_result(agent, month_day.to_plain_date(Some(fields.date)), gc)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_plain_month_day_prototype();
        let object_prototype = intrinsics.object_prototype();
        let constructor = intrinsics.temporal_plain_month_day();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(12)
            .with_prototype(object_prototype)
            .with_constructor_property(constructor)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_PlainMonthDay.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_getter_property::<CalendarId<PlainMonthDay>>()
            .with_builtin_function_getter_property::<MonthCodeOf<PlainMonthDay>>()
            .with_builtin_function_getter_property::<Day<PlainMonthDay>>()
            .with_builtin_function_property::<With>()
            .with_builtin_function_property::<Equals>()
            .with_builtin_function_property::<ToString>()
            .with_builtin_function_property::<ToLocaleString>()
            .with_builtin_function_property::<ToJSON>()
            .with_builtin_function_property::<ValueOf>()
            .with_builtin_function_property::<ToPlainDate>()
            .build();
    }
}
