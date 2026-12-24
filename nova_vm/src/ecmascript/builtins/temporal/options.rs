// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::str::FromStr;

use temporal_rs::{
    options::{
        DifferenceSettings, Disambiguation, DisplayCalendar, DisplayOffset, DisplayTimeZone,
        OffsetDisambiguation, Overflow, RoundingIncrement, RoundingMode, RoundingOptions,
        ToStringRoundingOptions, Unit, UnitGroup,
    },
    parsers::Precision,
    provider::TransitionDirection,
};

use crate::{
    ecmascript::{
        Agent, BUILTIN_STRING_MEMORY, ExceptionType, JsError, JsResult, Number, Object, String,
        Value, get, temporal_value, throw_range_error, to_integer_with_truncation,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
};

/// The options that a function of Temporal was called with.
///
/// Options are read one by one in the order of their names, and each one is
/// converted before the next one is read. Scripts can see that.
pub(crate) enum TemporalOptions<'scope> {
    /// No options were given, so each one has its default value.
    None,
    Object(Scoped<'scope, Object<'static>>),
    /// A text was given in place of an object with this one property.
    Single(String<'static>, Scoped<'scope, String<'static>>),
}

impl<'scope> TemporalOptions<'scope> {
    /// ### [7.3.36 GetOptionsObject ( options )](https://tc39.es/ecma262/#sec-getoptionsobject)
    pub(crate) fn new<'gc>(
        agent: &mut Agent,
        options: Value,
        gc: NoGcScope<'gc, 'scope>,
    ) -> JsResult<'gc, Self> {
        // 1. If options is undefined, then
        if options.is_undefined() {
            // a. Return OrdinaryObjectCreate(null).
            return Ok(Self::None);
        }
        // 2. If options is an Object, then
        if let Ok(options) = Object::try_from(options) {
            // a. Return options.
            return Ok(Self::Object(options.scope(agent, gc)));
        }
        // 3. Throw a TypeError exception.
        Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "options must be an object or undefined",
            gc,
        ))
    }

    /// The options of the functions that need one option above all: they also
    /// take the text of this option, and don't work without an argument.
    pub(crate) fn with_text<'gc>(
        agent: &mut Agent,
        options: Value,
        name: String<'static>,
        gc: NoGcScope<'gc, 'scope>,
    ) -> JsResult<'gc, Self> {
        if options.is_undefined() {
            return Err(agent.throw_exception(
                ExceptionType::TypeError,
                format!("the option {} is needed", name.to_string_lossy(agent)),
                gc,
            ));
        }
        if let Ok(text) = String::try_from(options) {
            return Ok(Self::Single(name, text.scope(agent, gc)));
        }
        Self::new(agent, options, gc)
    }

    /// The value of the property with this name.
    pub(crate) fn get<'gc>(
        &self,
        agent: &mut Agent,
        name: String<'static>,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        match self {
            Self::None => Ok(Value::Undefined),
            Self::Object(options) => {
                let options = options.get(agent);
                get(agent, options, name.to_property_key(), gc)
            }
            Self::Single(option, text) if *option == name => Ok(text.get(agent).into()),
            Self::Single(..) => Ok(Value::Undefined),
        }
    }

    /// GetOption for the options whose value is one of a few texts. The result
    /// is None if there is no such property.
    fn choice<'gc, T: FromStr>(
        &self,
        agent: &mut Agent,
        name: String<'static>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Option<T>> {
        // 1. Let value be ? Get(options, property).
        let value = self.get(agent, name, gc.reborrow()).unbind()?;
        // 2. If value is undefined, then
        if value.is_undefined() {
            return Ok(None);
        }
        // 4. Else, a. Assert: type is string.
        // b. Set value to ? ToString(value).
        let value = value
            .to_string(agent, gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let text = value.to_string_lossy(agent).into_owned();
        // 5. If values is not empty and values does not contain value, throw a RangeError exception.
        match text.parse() {
            Ok(value) => Ok(Some(value)),
            Err(_) => {
                let name = name.to_string_lossy(agent).into_owned();
                let message = format!("\"{text}\" is not a value of the option {name}");
                throw_range_error(agent, message, gc.into_nogc())
            }
        }
    }

    /// ### [13.6 GetTemporalOverflowOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporaloverflowoption)
    pub(crate) fn overflow<'gc>(
        &self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Overflow> {
        self.choice(agent, BUILTIN_STRING_MEMORY.overflow, gc)
            .map(|value| value.unwrap_or(Overflow::Constrain))
    }

    /// ### [13.7 GetTemporalDisambiguationOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporaldisambiguationoption)
    pub(crate) fn disambiguation<'gc>(
        &self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Disambiguation> {
        self.choice(agent, BUILTIN_STRING_MEMORY.disambiguation, gc)
            .map(|value| value.unwrap_or(Disambiguation::Compatible))
    }

    /// ### [13.9 GetTemporalOffsetOption ( options, fallback: one of ~prefer~, ~use~, ~ignore~, or ~reject~ )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporaloffsetoption)
    pub(crate) fn offset<'gc>(
        &self,
        agent: &mut Agent,
        fallback: OffsetDisambiguation,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, OffsetDisambiguation> {
        self.choice(agent, BUILTIN_STRING_MEMORY.offset, gc)
            .map(|value| value.unwrap_or(fallback))
    }

    /// ### [13.10 GetTemporalShowCalendarNameOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalshowcalendarnameoption)
    pub(crate) fn calendar_name<'gc>(
        &self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, DisplayCalendar> {
        self.choice(agent, BUILTIN_STRING_MEMORY.calendarName, gc)
            .map(|value| value.unwrap_or(DisplayCalendar::Auto))
    }

    /// ### [13.11 GetTemporalShowTimeZoneNameOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalshowtimezonenameoption)
    pub(crate) fn time_zone_name<'gc>(
        &self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, DisplayTimeZone> {
        self.choice(agent, BUILTIN_STRING_MEMORY.timeZoneName, gc)
            .map(|value| value.unwrap_or(DisplayTimeZone::Auto))
    }

    /// ### [13.12 GetTemporalShowOffsetOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalshowoffsetoption)
    pub(crate) fn show_offset<'gc>(
        &self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, DisplayOffset> {
        self.choice(agent, BUILTIN_STRING_MEMORY.offset, gc)
            .map(|value| value.unwrap_or(DisplayOffset::Auto))
    }

    /// ### [13.13 GetDirectionOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-getdirectionoption)
    pub(crate) fn direction<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, TransitionDirection> {
        let name = BUILTIN_STRING_MEMORY.direction;
        match self
            .choice(agent, name, gc.reborrow())
            .map_err(JsError::unbind)?
        {
            Some(direction) => Ok(direction),
            None => throw_range_error(
                agent,
                "the option direction is needed".into(),
                gc.into_nogc(),
            ),
        }
    }

    /// GetRoundingModeOption
    pub(crate) fn rounding_mode<'gc>(
        &self,
        agent: &mut Agent,
        fallback: RoundingMode,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, RoundingMode> {
        self.choice(agent, BUILTIN_STRING_MEMORY.roundingMode, gc)
            .map(|value| value.unwrap_or(fallback))
    }

    /// GetRoundingIncrementOption
    pub(crate) fn rounding_increment<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, RoundingIncrement> {
        // 1. Let value be ? Get(options, "roundingIncrement").
        let name = BUILTIN_STRING_MEMORY.roundingIncrement;
        let value = self.get(agent, name, gc.reborrow()).unbind()?;
        // 2. If value is undefined, return 1𝔽.
        if value.is_undefined() {
            return Ok(RoundingIncrement::ONE);
        }
        // 3. Let integerIncrement be ? ToIntegerWithTruncation(value).
        let increment =
            to_integer_with_truncation(agent, value, gc.reborrow()).map_err(JsError::unbind)?;
        // 4. If integerIncrement < 1 or integerIncrement > 10**9, throw a RangeError exception.
        let gc = gc.into_nogc();
        if !(1.0..=1e9).contains(&increment) {
            return throw_range_error(
                agent,
                format!("{increment} is not a rounding increment"),
                gc,
            );
        }
        // 5. Return integerIncrement.
        temporal_value(agent, RoundingIncrement::try_new(increment as u32), gc)
    }

    /// ### [13.15 GetTemporalFractionalSecondDigitsOption ( options )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalfractionalseconddigitsoption)
    pub(crate) fn fractional_second_digits<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Precision> {
        // 1. Let digitsValue be ? Get(options, "fractionalSecondDigits").
        let name = BUILTIN_STRING_MEMORY.fractionalSecondDigits;
        let value = self.get(agent, name, gc.reborrow()).unbind()?;
        // 2. If digitsValue is undefined, return auto.
        if value.is_undefined() {
            return Ok(Precision::Auto);
        }
        let digits = if let Ok(number) = Number::try_from(value) {
            // 4. If digitsValue is NaN, +∞𝔽, or -∞𝔽, throw a RangeError exception.
            // 5. Let digitCount be floor(ℝ(digitsValue)).
            number.into_f64(agent).floor()
        } else {
            // 3. If digitsValue is not a Number, then
            // a. If ? ToString(digitsValue) is not "auto", throw a RangeError exception.
            let text = value
                .to_string(agent, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());
            if text.to_string_lossy(agent) == "auto" {
                // b. Return auto.
                return Ok(Precision::Auto);
            }
            f64::NAN
        };
        // 6. If digitCount < 0 or digitCount > 9, throw a RangeError exception.
        // 7. Return digitCount.
        if (0.0..=9.0).contains(&digits) {
            Ok(Precision::Digit(digits as u8))
        } else {
            throw_range_error(
                agent,
                "fractionalSecondDigits must be \"auto\" or a number from 0 to 9".into(),
                gc.into_nogc(),
            )
        }
    }

    /// ### [13.17 GetTemporalUnitValuedOption ( options, key, default )](https://tc39.es/proposal-temporal/#sec-temporal-gettemporalunitvaluedoption)
    pub(crate) fn unit<'gc>(
        &self,
        agent: &mut Agent,
        name: String<'static>,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Option<Unit>> {
        self.choice(agent, name, gc)
    }

    /// The options of the until and since functions. What the units may be is
    /// checked by the calculation, after all options are read.
    ///
    /// ### [13.43 GetDifferenceSettings ( operation, options, unitGroup: one of ~date~, ~time~, or ~datetime~, disallowedUnits, fallbackSmallestUnit, smallestLargestDefaultUnit )](https://tc39.es/proposal-temporal/#sec-temporal-getdifferencesettings)
    pub(crate) fn difference_settings<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, DifferenceSettings> {
        let mut settings = DifferenceSettings::default();
        // 2. Let largestUnit be ? GetTemporalUnitValuedOption(options, "largestUnit", unset).
        settings.largest_unit = self
            .unit(agent, BUILTIN_STRING_MEMORY.largestUnit, gc.reborrow())
            .map_err(JsError::unbind)?;
        // 3. Let roundingIncrement be ? GetRoundingIncrementOption(options).
        settings.increment = Some(
            self.rounding_increment(agent, gc.reborrow())
                .map_err(JsError::unbind)?,
        );
        // 4. Let roundingMode be ? GetRoundingModeOption(options, trunc).
        settings.rounding_mode = Some(
            self.rounding_mode(agent, RoundingMode::Trunc, gc.reborrow())
                .map_err(JsError::unbind)?,
        );
        // 5. Let smallestUnit be ? GetTemporalUnitValuedOption(options, "smallestUnit", unset).
        settings.smallest_unit = self
            .unit(agent, BUILTIN_STRING_MEMORY.smallestUnit, gc)
            .map_err(JsError::unbind)?;
        Ok(settings)
    }

    /// The options of the round functions, except for the one of durations.
    pub(crate) fn rounding<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, RoundingOptions> {
        let mut options = RoundingOptions::default();
        options.increment = Some(
            self.rounding_increment(agent, gc.reborrow())
                .map_err(JsError::unbind)?,
        );
        options.rounding_mode = Some(
            self.rounding_mode(agent, RoundingMode::HalfExpand, gc.reborrow())
                .map_err(JsError::unbind)?,
        );
        options.smallest_unit = self
            .unit(agent, BUILTIN_STRING_MEMORY.smallestUnit, gc.reborrow())
            .map_err(JsError::unbind)?;
        if options.smallest_unit.is_none() {
            return throw_range_error(
                agent,
                "the option smallestUnit is needed".into(),
                gc.into_nogc(),
            );
        }
        Ok(options)
    }

    /// The options for the seconds in a text: fractionalSecondDigits,
    /// roundingMode and smallestUnit.
    pub(crate) fn seconds_text<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, ToStringRoundingOptions> {
        let precision = self
            .fractional_second_digits(agent, gc.reborrow())
            .map_err(JsError::unbind)?;
        let rounding_mode = self
            .rounding_mode(agent, RoundingMode::Trunc, gc.reborrow())
            .map_err(JsError::unbind)?;
        let smallest_unit = self
            .unit(agent, BUILTIN_STRING_MEMORY.smallestUnit, gc.reborrow())
            .map_err(JsError::unbind)?;
        seconds_text_options(
            agent,
            precision,
            rounding_mode,
            smallest_unit,
            gc.into_nogc(),
        )
    }
}

/// The options for the seconds in a text, if the smallest unit is one that a
/// text can end with.
pub(crate) fn seconds_text_options<'gc>(
    agent: &mut Agent,
    precision: Precision,
    rounding_mode: RoundingMode,
    smallest_unit: Option<Unit>,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, ToStringRoundingOptions> {
    // Perform ? ValidateTemporalUnitValue(smallestUnit, time).
    temporal_value(
        agent,
        UnitGroup::Time.validate_unit(smallest_unit, None),
        gc,
    )?;
    // If smallestUnit is hour, throw a RangeError exception.
    if smallest_unit == Some(Unit::Hour) {
        return throw_range_error(agent, "smallestUnit can't be \"hour\" here".into(), gc);
    }
    Ok(ToStringRoundingOptions {
        precision,
        smallest_unit,
        rounding_mode: Some(rounding_mode),
    })
}

/// The overflow option, which many functions read alone.
///
/// Without options it is "constrain".
pub(crate) fn get_overflow_option<'gc>(
    agent: &mut Agent,
    options: Option<&Scoped<Value<'static>>>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Overflow> {
    let Some(options) = options else {
        return Ok(Overflow::Constrain);
    };
    let options = options.get(agent);
    // Let resolvedOptions be ? GetOptionsObject(options).
    // Return ? GetTemporalOverflowOption(resolvedOptions).
    TemporalOptions::new(agent, options, gc.nogc())
        .map_err(JsError::unbind)?
        .overflow(agent, gc)
}
