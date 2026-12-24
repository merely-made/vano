// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Dates and times that are given as objects with fields, and the calendars and
//! time zones that belong to them.

use temporal_rs::{
    Calendar, MonthCode, TimeZone, TinyAsciiStr, UtcOffset, fields::CalendarFields,
    options::Overflow, parsers::TemporalParser, partial::PartialTime,
};

use crate::{
    ecmascript::{
        Agent, BUILTIN_STRING_MEMORY, ExceptionType, JsError, JsResult, Object, PreferredType,
        String, Value, get, parse_time_text, require_string, temporal_value, throw_range_error,
        to_number, to_primitive,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::ArenaAccess,
};

/// ### [13.40 ToIntegerWithTruncation ( argument )](https://tc39.es/proposal-temporal/#sec-tointegerwithtruncation)
///
/// The integers that Temporal uses all fit into a Number without loss.
pub(crate) fn to_integer_with_truncation<'gc>(
    agent: &mut Agent,
    argument: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, f64> {
    // 1. Let number be ? ToNumber(argument).
    let number = to_number(agent, argument, gc.reborrow())
        .unbind()?
        .into_f64(agent);
    // 2. If number is NaN, +∞𝔽 or -∞𝔽, throw a RangeError exception.
    if !number.is_finite() {
        return throw_range_error(
            agent,
            format!("{number} can't be used as an integer"),
            gc.into_nogc(),
        );
    }
    // 3. Return truncate(ℝ(number)).
    Ok(number.trunc())
}

/// ### [13.39 ToPositiveIntegerWithTruncation ( argument )](https://tc39.es/proposal-temporal/#sec-topositiveintegerwithtruncation)
fn to_positive_integer_with_truncation<'gc>(
    agent: &mut Agent,
    argument: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, f64> {
    // 1. Let integer be ? ToIntegerWithTruncation(argument).
    let integer =
        to_integer_with_truncation(agent, argument, gc.reborrow()).map_err(JsError::unbind)?;
    // 2. If integer ≤ 0, throw a RangeError exception.
    if integer <= 0.0 {
        return throw_range_error(
            agent,
            format!("{integer} is not a positive integer"),
            gc.into_nogc(),
        );
    }
    // 3. Return integer.
    Ok(integer)
}

/// The argument of a constructor that is an integer, or 0 if there is none.
pub(crate) fn integer_argument<'gc>(
    agent: &mut Agent,
    argument: &Scoped<Value<'static>>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, f64> {
    let argument = argument.get(agent);
    if argument.is_undefined() {
        Ok(0.0)
    } else {
        to_integer_with_truncation(agent, argument, gc)
    }
}

/// A number as the value of a small field. One that is out of range becomes the
/// greatest value of the type, which no field can have.
pub(crate) fn as_u8(value: f64) -> u8 {
    if (0.0..=255.0).contains(&value) {
        value as u8
    } else {
        u8::MAX
    }
}

/// The same as [`as_u8`] for the parts of a second.
pub(crate) fn as_u16(value: f64) -> u16 {
    if (0.0..=65535.0).contains(&value) {
        value as u16
    } else {
        u16::MAX
    }
}

/// A year as the type that the date library uses for it.
///
/// A year that is too large for the library stays too large, and it keeps its
/// place in the cycle of leap years, which decides about February 29 of a
/// Temporal.PlainMonthDay.
fn as_year(value: f64) -> i32 {
    const TOO_LARGE: f64 = 1_000_000.0;
    const CYCLE: f64 = 400.0;
    if value.abs() <= TOO_LARGE {
        value as i32
    } else {
        (TOO_LARGE.copysign(value) + value.rem_euclid(CYCLE)) as i32
    }
}

/// The names of the fields that describe a date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Day,
    Era,
    EraYear,
    Hour,
    Microsecond,
    Millisecond,
    Minute,
    Month,
    MonthCode,
    Nanosecond,
    Offset,
    Second,
    TimeZone,
    Year,
}

impl Field {
    // The lists are in the order of the names, which is the order in which the
    // fields are read.
    pub(crate) const DAY: &[Self] = &[Self::Day];
    pub(crate) const YEAR: &[Self] = &[Self::Era, Self::EraYear, Self::Year];
    pub(crate) const YEAR_MONTH: &[Self] = &[
        Self::Era,
        Self::EraYear,
        Self::Month,
        Self::MonthCode,
        Self::Year,
    ];
    pub(crate) const DATE: &[Self] = &[
        Self::Day,
        Self::Era,
        Self::EraYear,
        Self::Month,
        Self::MonthCode,
        Self::Year,
    ];
    pub(crate) const TIME: &[Self] = &[
        Self::Hour,
        Self::Microsecond,
        Self::Millisecond,
        Self::Minute,
        Self::Nanosecond,
        Self::Second,
    ];
    pub(crate) const DATE_TIME: &[Self] = &[
        Self::Day,
        Self::Era,
        Self::EraYear,
        Self::Hour,
        Self::Microsecond,
        Self::Millisecond,
        Self::Minute,
        Self::Month,
        Self::MonthCode,
        Self::Nanosecond,
        Self::Second,
        Self::Year,
    ];
    pub(crate) const DATE_TIME_OFFSET: &[Self] = &[
        Self::Day,
        Self::Era,
        Self::EraYear,
        Self::Hour,
        Self::Microsecond,
        Self::Millisecond,
        Self::Minute,
        Self::Month,
        Self::MonthCode,
        Self::Nanosecond,
        Self::Offset,
        Self::Second,
        Self::Year,
    ];
    pub(crate) const ZONED_DATE_TIME: &[Self] = &[
        Self::Day,
        Self::Era,
        Self::EraYear,
        Self::Hour,
        Self::Microsecond,
        Self::Millisecond,
        Self::Minute,
        Self::Month,
        Self::MonthCode,
        Self::Nanosecond,
        Self::Offset,
        Self::Second,
        Self::TimeZone,
        Self::Year,
    ];

    fn name(self) -> String<'static> {
        match self {
            Self::Day => BUILTIN_STRING_MEMORY.day,
            Self::Era => BUILTIN_STRING_MEMORY.era,
            Self::EraYear => BUILTIN_STRING_MEMORY.eraYear,
            Self::Hour => BUILTIN_STRING_MEMORY.hour,
            Self::Microsecond => BUILTIN_STRING_MEMORY.microsecond,
            Self::Millisecond => BUILTIN_STRING_MEMORY.millisecond,
            Self::Minute => BUILTIN_STRING_MEMORY.minute,
            Self::Month => BUILTIN_STRING_MEMORY.month,
            Self::MonthCode => BUILTIN_STRING_MEMORY.monthCode,
            Self::Nanosecond => BUILTIN_STRING_MEMORY.nanosecond,
            Self::Offset => BUILTIN_STRING_MEMORY.offset,
            Self::Second => BUILTIN_STRING_MEMORY.second,
            Self::TimeZone => BUILTIN_STRING_MEMORY.timeZone,
            Self::Year => BUILTIN_STRING_MEMORY.year,
        }
    }
}

/// Which of the fields have to be there.
///
/// The calendar decides later, after the options are read, which fields of the
/// date it can't do without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needed {
    /// No field.
    None,
    /// The time zone.
    TimeZone,
    /// At least one, whichever it is.
    One,
}

/// The fields of a time as integers. What becomes of those that are out of range
/// depends on the overflow option, which is read after the fields.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct TimeFields {
    hour: Option<f64>,
    minute: Option<f64>,
    second: Option<f64>,
    millisecond: Option<f64>,
    microsecond: Option<f64>,
    nanosecond: Option<f64>,
}

impl TimeFields {
    pub(crate) fn regulate(self, overflow: Overflow) -> PartialTime {
        let field = |value: Option<f64>, greatest: u16| {
            value.map(|value| match overflow {
                Overflow::Constrain => value.clamp(0.0, greatest.into()) as u16,
                Overflow::Reject => as_u16(value),
            })
        };
        let small_field = |value: Option<f64>, greatest: u16| {
            field(value, greatest).map(|value| u8::try_from(value).unwrap_or(u8::MAX))
        };
        PartialTime::new()
            .with_hour(small_field(self.hour, 23))
            .with_minute(small_field(self.minute, 59))
            .with_second(small_field(self.second, 59))
            .with_millisecond(field(self.millisecond, 999))
            .with_microsecond(field(self.microsecond, 999))
            .with_nanosecond(field(self.nanosecond, 999))
    }
}

/// The fields that an object has.
#[derive(Debug, Default)]
pub(crate) struct Fields {
    pub(crate) date: CalendarFields,
    pub(crate) time: TimeFields,
    pub(crate) offset: Option<UtcOffset>,
    pub(crate) time_zone: Option<TimeZone>,
}

/// ### [12.3.3 PrepareCalendarFields ( calendar, fields, calendarFieldNames, nonCalendarFieldNames, requiredFieldNames )](https://tc39.es/proposal-temporal/#sec-temporal-preparecalendarfields)
///
/// This is also ToTemporalTimeRecord, which reads the fields of a time in the
/// same way.
pub(crate) fn prepare_calendar_fields<'gc>(
    agent: &mut Agent,
    calendar: &Calendar,
    object: &Scoped<Object<'static>>,
    names: &[Field],
    needed: Needed,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Fields> {
    // 3. Let extraFieldNames be CalendarExtraFields(calendar, calendarFieldNames).
    let has_eras = !matches!(calendar.identifier(), "iso8601" | "chinese" | "dangi");
    // 5. Let result be a Calendar Fields Record with all fields equal to unset.
    let mut result = Fields::default();
    // 6. Let any be false.
    let mut any = false;
    // 7. Let sortedPropertyNames be a List whose elements are the values in the Property Key
    //    column of Table 19 corresponding to the elements of fieldNames, sorted according to
    //    lexicographic code unit order.
    // 8. For each property name property of sortedPropertyNames, do
    for &name in names {
        if matches!(name, Field::Era | Field::EraYear) && !has_eras {
            continue;
        }
        // b. Let value be ? Get(fields, property).
        let key = name.name().to_property_key();
        let value = get(agent, object.get(agent), key, gc.reborrow()).unbind()?;
        // d. Else if requiredFieldNames is a List, then
        if value.is_undefined() {
            // i. If requiredFieldNames contains key, throw a TypeError exception.
            if name == Field::TimeZone && needed == Needed::TimeZone {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::TypeError,
                    "the field timeZone is needed",
                    gc.into_nogc(),
                ));
            }
            continue;
        }
        // c. If value is not undefined, then
        // i. Set any to true.
        any = true;
        // ii. Let Conversion be the Conversion value of the same row.
        let gc = gc.reborrow();
        match name {
            Field::Day => {
                let value = to_positive_integer_with_truncation(agent, value, gc)
                    .map_err(JsError::unbind)?;
                result.date.day = Some(as_u8(value));
            }
            Field::Era => {
                let era = value.to_string(agent, gc).unbind()?;
                // No calendar has an era with a name that is too long for this type.
                result.date.era = Some(
                    TinyAsciiStr::try_from_utf8(era.as_bytes(agent))
                        .unwrap_or(TinyAsciiStr::try_from_str("unknown").unwrap()),
                );
            }
            Field::EraYear => {
                let value =
                    to_integer_with_truncation(agent, value, gc).map_err(JsError::unbind)?;
                result.date.era_year = Some(value as i32);
            }
            Field::Month => {
                let value = to_positive_integer_with_truncation(agent, value, gc)
                    .map_err(JsError::unbind)?;
                result.date.month = Some(as_u8(value));
            }
            Field::MonthCode => {
                result.date.month_code =
                    Some(parse_month_code(agent, value, gc).map_err(JsError::unbind)?);
            }
            Field::Offset => {
                result.offset = Some(to_offset(agent, value, gc).map_err(JsError::unbind)?);
            }
            Field::TimeZone => {
                result.time_zone =
                    Some(to_temporal_time_zone(agent, value, gc).map_err(JsError::unbind)?);
            }
            Field::Year => {
                let value =
                    to_integer_with_truncation(agent, value, gc).map_err(JsError::unbind)?;
                result.date.year = Some(as_year(value));
            }
            Field::Hour
            | Field::Minute
            | Field::Second
            | Field::Millisecond
            | Field::Microsecond
            | Field::Nanosecond => {
                let value =
                    to_integer_with_truncation(agent, value, gc).map_err(JsError::unbind)?;
                let time = &mut result.time;
                *match name {
                    Field::Hour => &mut time.hour,
                    Field::Minute => &mut time.minute,
                    Field::Second => &mut time.second,
                    Field::Millisecond => &mut time.millisecond,
                    Field::Microsecond => &mut time.microsecond,
                    _ => &mut time.nanosecond,
                } = Some(value);
            }
        }
    }
    // 9. If requiredFieldNames is partial and any is false, throw a TypeError exception.
    if needed == Needed::One && !any {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "the object has none of the fields that are read here",
            gc.into_nogc(),
        ));
    }
    // 10. Return result.
    Ok(result)
}

/// Throw a TypeError if a field is missing that every calendar needs for a date,
/// or for a year and month.
///
/// The date library does this as well, but only after it has thrown a RangeError
/// for a year that is too large.
pub(crate) fn require_date_fields<'gc>(
    agent: &mut Agent,
    fields: &CalendarFields,
    needs_day: bool,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    let has_year = fields.year.is_some() || (fields.era.is_some() && fields.era_year.is_some());
    let has_month = fields.month.is_some() || fields.month_code.is_some();
    let message = if !has_year {
        "the field year is needed"
    } else if needs_day && fields.day.is_none() {
        "the field day is needed"
    } else if !has_month {
        "the field month or monthCode is needed"
    } else {
        return Ok(());
    };
    Err(agent.throw_exception_with_static_message(ExceptionType::TypeError, message, gc))
}

/// ### [12.2.1 ParseMonthCode ( argument )](https://tc39.es/proposal-temporal/#sec-temporal-parsemonthcode)
fn parse_month_code<'gc>(
    agent: &mut Agent,
    argument: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, MonthCode> {
    // 1. Let monthCode be ? ToPrimitive(argument, string).
    let month_code =
        to_primitive(agent, argument, Some(PreferredType::String), gc.reborrow()).unbind()?;
    // 2. If monthCode is not a String, throw a TypeError exception.
    let gc = gc.into_nogc();
    let month_code = require_string(agent, month_code.into(), "monthCode", gc)?;
    // 3. If ParseText(StringToCodePoints(monthCode), MonthCode) is a List of errors, throw a
    //    RangeError exception.
    let month_code = MonthCode::try_from_utf8(month_code.as_bytes(agent));
    temporal_value(agent, month_code, gc)
}

/// ### [13.41 ToOffsetString ( argument )](https://tc39.es/proposal-temporal/#sec-temporal-tooffsetstring)
fn to_offset<'gc>(
    agent: &mut Agent,
    argument: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, UtcOffset> {
    // 1. Let offset be ? ToPrimitive(argument, string).
    let offset =
        to_primitive(agent, argument, Some(PreferredType::String), gc.reborrow()).unbind()?;
    // 2. If offset is not a String, throw a TypeError exception.
    let gc = gc.into_nogc();
    let offset = require_string(agent, offset.into(), "offset", gc)?;
    // 3. Perform ? ParseDateTimeUTCOffset(offset).
    // 4. Return offset.
    let offset = UtcOffset::from_utf8(offset.as_bytes(agent));
    temporal_value(agent, offset, gc)
}

/// ### [13.24 IsPartialTemporalObject ( value )](https://tc39.es/proposal-temporal/#sec-temporal-ispartialtemporalobject)
///
/// The result is the object, or a TypeError if it isn't a partial one: that is
/// what each caller throws.
pub(crate) fn require_partial_temporal_object<'gc, 'scope>(
    agent: &mut Agent,
    value: Value,
    mut gc: GcScope<'gc, 'scope>,
) -> JsResult<'gc, Scoped<'scope, Object<'static>>> {
    // 1. If value is not an Object, return false.
    // 2. If value has an [[InitializedTemporalDate]], [[InitializedTemporalDateTime]],
    //    [[InitializedTemporalMonthDay]], [[InitializedTemporalTime]],
    //    [[InitializedTemporalYearMonth]], or [[InitializedTemporalZonedDateTime]] internal
    //    slot, return false.
    let object = match Object::try_from(value) {
        Err(_)
        | Ok(
            Object::PlainDate(_)
            | Object::PlainDateTime(_)
            | Object::PlainMonthDay(_)
            | Object::PlainTime(_)
            | Object::PlainYearMonth(_)
            | Object::ZonedDateTime(_),
        ) => None,
        Ok(object) => Some(object),
    };
    if let Some(object) = object {
        let object = object.scope(agent, gc.nogc());
        // 3. Let calendarProperty be ? Get(value, "calendar").
        // 4. If calendarProperty is not undefined, return false.
        // 5. Let timeZoneProperty be ? Get(value, "timeZone").
        // 6. If timeZoneProperty is not undefined, return false.
        let mut is_partial = true;
        for name in [
            BUILTIN_STRING_MEMORY.calendar,
            BUILTIN_STRING_MEMORY.timeZone,
        ] {
            let key = name.to_property_key();
            let property = get(agent, object.get(agent), key, gc.reborrow()).unbind()?;
            if !property.is_undefined() {
                is_partial = false;
                break;
            }
        }
        // 7. Return true.
        if is_partial {
            return Ok(object);
        }
    }
    Err(agent.throw_exception_with_static_message(
        ExceptionType::TypeError,
        "the fields to change must be in an object without calendar and timeZone",
        gc.into_nogc(),
    ))
}

/// The calendar of an object that has one in an internal slot.
fn own_calendar(agent: &Agent, object: Object) -> Option<Calendar> {
    match object {
        Object::PlainDate(object) => Some(object.get(agent).value.calendar().clone()),
        Object::PlainDateTime(object) => Some(object.get(agent).value.calendar().clone()),
        Object::PlainMonthDay(object) => Some(object.get(agent).value.calendar().clone()),
        Object::PlainYearMonth(object) => Some(object.get(agent).value.calendar().clone()),
        Object::ZonedDateTime(object) => Some(object.get(agent).value.calendar().clone()),
        _ => None,
    }
}

/// ### [12.3.10 ToTemporalCalendarIdentifier ( temporalCalendarLike )](https://tc39.es/proposal-temporal/#sec-temporal-totemporalcalendaridentifier)
pub(crate) fn to_temporal_calendar<'gc>(
    agent: &mut Agent,
    calendar: Value,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Calendar> {
    // 1. If temporalCalendarLike is an Object, then
    // a. If temporalCalendarLike has an [[InitializedTemporalDate]],
    //    [[InitializedTemporalDateTime]], [[InitializedTemporalMonthDay]],
    //    [[InitializedTemporalYearMonth]], or [[InitializedTemporalZonedDateTime]] internal
    //    slot, then
    if let Ok(object) = Object::try_from(calendar)
        && let Some(calendar) = own_calendar(agent, object)
    {
        // i. Return temporalCalendarLike.[[Calendar]].
        return Ok(calendar);
    }
    // 2. If temporalCalendarLike is not a String, throw a TypeError exception.
    let gc = gc.into_nogc();
    let calendar = require_string(agent, calendar, "a calendar", gc)?;
    // 3. Let identifier be ? ParseTemporalCalendarString(temporalCalendarLike).
    // 4. Return ? CanonicalizeCalendar(identifier).
    let calendar = parse_time_text(calendar.as_bytes(agent), |text| {
        TemporalParser::from_utf8(text).parse_calendar()
    });
    temporal_value(agent, calendar, gc)
}

/// The calendar argument of a constructor, which can only be an identifier.
pub(crate) fn calendar_argument<'gc>(
    agent: &mut Agent,
    calendar: &Scoped<Value<'static>>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Calendar> {
    let calendar = calendar.get(agent);
    // If calendar is undefined, set calendar to "iso8601".
    if calendar.is_undefined() {
        return Ok(Calendar::ISO);
    }
    // If calendar is not a String, throw a TypeError exception.
    let gc = gc.into_nogc();
    let Ok(calendar) = String::try_from(calendar) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "the calendar must be a string",
            gc,
        ));
    };
    // Set calendar to ? CanonicalizeCalendar(calendar).
    let calendar = Calendar::try_from_utf8(calendar.as_bytes(agent));
    temporal_value(agent, calendar, gc)
}

/// ### [12.3.11 GetTemporalCalendarIdentifierWithISODefault ( item )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalcalendarslotvaluewithisodefault)
pub(crate) fn get_temporal_calendar_with_iso_default<'gc>(
    agent: &mut Agent,
    item: Object,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Calendar> {
    // 1. If item has an internal slot with a calendar, return it.
    if let Some(calendar) = own_calendar(agent, item) {
        return Ok(calendar);
    }
    // 2. Let calendarLike be ? Get(item, "calendar").
    let key = BUILTIN_STRING_MEMORY.calendar.to_property_key();
    let calendar = get(agent, item, key, gc.reborrow()).unbind()?;
    // 3. If calendarLike is undefined, return "iso8601".
    if calendar.is_undefined() {
        return Ok(Calendar::ISO);
    }
    // 4. Return ? ToTemporalCalendarIdentifier(calendarLike).
    to_temporal_calendar(agent, calendar, gc)
}

/// ### [11.1.8 ToTemporalTimeZoneIdentifier ( temporalTimeZoneLike )](https://tc39.es/proposal-temporal/#sec-temporal-totemporaltimezoneidentifier)
pub(crate) fn to_temporal_time_zone<'gc>(
    agent: &mut Agent,
    time_zone: Value,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, TimeZone> {
    // 1. If temporalTimeZoneLike is an Object, then
    // a. If temporalTimeZoneLike has an [[InitializedTemporalZonedDateTime]] internal slot, then
    if let Value::ZonedDateTime(object) = time_zone {
        // i. Return temporalTimeZoneLike.[[TimeZone]].
        return Ok(*object.get(agent).value.time_zone());
    }
    // 2. If temporalTimeZoneLike is not a String, throw a TypeError exception.
    let gc = gc.into_nogc();
    let time_zone = require_string(agent, time_zone, "a time zone", gc)?;
    // 3. Let parseResult be ? ParseTemporalTimeZoneString(temporalTimeZoneLike).
    // 6. Let timeZoneIdentifierRecord be GetAvailableNamedTimeZoneIdentifier(name).
    let time_zone = parse_time_text(time_zone.as_bytes(agent), |text| {
        TemporalParser::from_utf8(text).parse_time_zone()
    });
    temporal_value(agent, time_zone, gc)
}
