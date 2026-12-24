// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The getters of the Temporal prototypes. Most of them are the same for
//! several types: they check their receiver and return a part of its value.

use core::marker::PhantomData;

use temporal_rs::{
    Duration, Instant, MonthCode, PlainDate, PlainDateTime, PlainMonthDay, PlainTime,
    PlainYearMonth, TemporalResult, TinyAsciiStr, ZonedDateTime, unix_time::EpochNanoseconds,
};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, BigInt, Builtin, BuiltinGetter,
        JsResult, Number, PropertyKey, String, Value, require_temporal, temporal_value,
    },
    engine::{GcScope, NoGcScope},
};

/// What the getters return.
trait GetterResult {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>>;
}

macro_rules! integer_results {
    ($($type:ty),*) => {$(
        impl GetterResult for $type {
            fn into_js<'gc>(
                self,
                _: &mut Agent,
                _: NoGcScope<'gc, '_>,
            ) -> JsResult<'gc, Value<'gc>> {
                Ok(Value::from(self))
            }
        }
    )*};
}
integer_results!(i8, u8, u16, i32, bool);

/// Milliseconds and the parts of durations, which are always safe integers or
/// Numbers without a remainder.
impl GetterResult for i64 {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        (self as f64).into_js(agent, gc)
    }
}

impl GetterResult for i128 {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        (self as f64).into_js(agent, gc)
    }
}

impl GetterResult for f64 {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        Ok(Number::from_f64(agent, self, gc).into())
    }
}

impl GetterResult for EpochNanoseconds {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        Ok(BigInt::from_i128(agent, self.as_i128(), gc).into())
    }
}

impl GetterResult for &str {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        Ok(String::from_str(agent, self, gc).into())
    }
}

impl GetterResult for std::string::String {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        Ok(String::from_string(agent, self, gc).into())
    }
}

impl GetterResult for MonthCode {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        self.as_str().into_js(agent, gc)
    }
}

impl<const N: usize> GetterResult for TinyAsciiStr<N> {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        self.as_str().into_js(agent, gc)
    }
}

/// A part that not every calendar has.
impl<T: GetterResult> GetterResult for Option<T> {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        match self {
            Some(value) => value.into_js(agent, gc),
            None => Ok(Value::Undefined),
        }
    }
}

impl<T: GetterResult> GetterResult for TemporalResult<T> {
    fn into_js<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> JsResult<'gc, Value<'gc>> {
        temporal_value(agent, self, gc)?.into_js(agent, gc)
    }
}

macro_rules! getters {
    ($($getter:ident($name:ident, $key:ident), $($type:ident)|+: |$value:ident| $result:expr;)*) => {$(
        pub(crate) struct $getter<T>(PhantomData<T>);

        $(
            impl Builtin for $getter<$type> {
                const NAME: String<'static> = BUILTIN_STRING_MEMORY.$name;
                const KEY: Option<PropertyKey<'static>> =
                    Some(BUILTIN_STRING_MEMORY.$key.to_property_key());
                const LENGTH: u8 = 0;
                const BEHAVIOUR: Behaviour = Behaviour::Regular(Self::get);
            }
            impl BuiltinGetter for $getter<$type> {}

            impl $getter<$type> {
                fn get<'gc>(
                    agent: &mut Agent,
                    this_value: Value,
                    _: ArgumentsList,
                    gc: GcScope<'gc, '_>,
                ) -> JsResult<'gc, Value<'gc>> {
                    let gc = gc.into_nogc();
                    let $value: $type = require_temporal(agent, this_value, gc)?;
                    $result.into_js(agent, gc)
                }
            }
        )+
    )*};
}

getters! {
    // Dates.
    CalendarId(get_calendarId, calendarId),
        PlainDate | PlainDateTime | PlainMonthDay | PlainYearMonth | ZonedDateTime:
        |value| value.calendar().identifier();
    Era(get_era, era), PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.era();
    EraYear(get_eraYear, eraYear), PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.era_year();
    Year(get_year, year), PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.year();
    Month(get_month, month), PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.month();
    MonthCodeOf(get_monthCode, monthCode),
        PlainDate | PlainDateTime | PlainMonthDay | PlainYearMonth | ZonedDateTime:
        |value| value.month_code();
    Day(get_day, day), PlainDate | PlainDateTime | PlainMonthDay | ZonedDateTime:
        |value| value.day();
    DayOfWeek(get_dayOfWeek, dayOfWeek), PlainDate | PlainDateTime | ZonedDateTime:
        |value| value.day_of_week();
    DayOfYear(get_dayOfYear, dayOfYear), PlainDate | PlainDateTime | ZonedDateTime:
        |value| value.day_of_year();
    WeekOfYear(get_weekOfYear, weekOfYear), PlainDate | PlainDateTime | ZonedDateTime:
        |value| value.week_of_year();
    YearOfWeek(get_yearOfWeek, yearOfWeek), PlainDate | PlainDateTime | ZonedDateTime:
        |value| value.year_of_week();
    DaysInWeek(get_daysInWeek, daysInWeek), PlainDate | PlainDateTime | ZonedDateTime:
        |value| value.days_in_week();
    DaysInMonth(get_daysInMonth, daysInMonth),
        PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.days_in_month();
    DaysInYear(get_daysInYear, daysInYear),
        PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.days_in_year();
    MonthsInYear(get_monthsInYear, monthsInYear),
        PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.months_in_year();
    InLeapYear(get_inLeapYear, inLeapYear),
        PlainDate | PlainDateTime | PlainYearMonth | ZonedDateTime:
        |value| value.in_leap_year();

    // Times.
    Hour(get_hour, hour), PlainDateTime | PlainTime | ZonedDateTime: |value| value.hour();
    Minute(get_minute, minute), PlainDateTime | PlainTime | ZonedDateTime: |value| value.minute();
    Second(get_second, second), PlainDateTime | PlainTime | ZonedDateTime: |value| value.second();
    Millisecond(get_millisecond, millisecond), PlainDateTime | PlainTime | ZonedDateTime:
        |value| value.millisecond();
    Microsecond(get_microsecond, microsecond), PlainDateTime | PlainTime | ZonedDateTime:
        |value| value.microsecond();
    Nanosecond(get_nanosecond, nanosecond), PlainDateTime | PlainTime | ZonedDateTime:
        |value| value.nanosecond();

    // Points in time.
    EpochMilliseconds(get_epochMilliseconds, epochMilliseconds), Instant | ZonedDateTime:
        |value| value.epoch_milliseconds();
    EpochNanosecondsOf(get_epochNanoseconds, epochNanoseconds), Instant | ZonedDateTime:
        |value| *value.epoch_nanoseconds();
    TimeZoneId(get_timeZoneId, timeZoneId), ZonedDateTime: |value| value.time_zone().identifier();
    HoursInDay(get_hoursInDay, hoursInDay), ZonedDateTime: |value| value.hours_in_day();
    Offset(get_offset, offset), ZonedDateTime: |value| value.offset();
    OffsetNanoseconds(get_offsetNanoseconds, offsetNanoseconds), ZonedDateTime:
        |value| value.offset_nanoseconds();

    // Durations.
    Years(get_years, years), Duration: |value| value.years();
    Months(get_months, months), Duration: |value| value.months();
    Weeks(get_weeks, weeks), Duration: |value| value.weeks();
    Days(get_days, days), Duration: |value| value.days();
    Hours(get_hours, hours), Duration: |value| value.hours();
    Minutes(get_minutes, minutes), Duration: |value| value.minutes();
    Seconds(get_seconds, seconds), Duration: |value| value.seconds();
    Milliseconds(get_milliseconds, milliseconds), Duration: |value| value.milliseconds();
    Microseconds(get_microseconds, microseconds), Duration: |value| value.microseconds();
    Nanoseconds(get_nanoseconds, nanoseconds), Duration: |value| value.nanoseconds();
    Sign(get_sign, sign), Duration: |value| value.sign() as i8;
    Blank(get_blank, blank), Duration: |value| value.is_zero();
}
