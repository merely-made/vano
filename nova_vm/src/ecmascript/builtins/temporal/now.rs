// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use temporal_rs::{Instant, TimeZone, ZonedDateTime};

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, JsError, JsResult, Realm, Value,
        builders::OrdinaryObjectBuilder, create_temporal, temporal_function, temporal_result,
        temporal_value, to_temporal_time_zone,
    },
    engine::{Bindable, GcScope, NoGcScope},
    heap::WellKnownSymbols,
};

/// ### [2.3.3 SystemUTCEpochNanoseconds ( )](https://tc39.es/proposal-temporal/#sec-temporal-systemutcepochnanoseconds)
fn system_utc_epoch_nanoseconds(agent: &Agent) -> i128 {
    // The host's clock counts milliseconds. Without one, this is the clock of
    // the system.
    if let Some(milliseconds) = agent.host_hooks.system_time_millis() {
        return i128::from(milliseconds) * 1_000_000;
    }
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => after.as_nanos() as i128,
        Err(before) => -(before.duration().as_nanos() as i128),
    }
}

/// The current time in a time zone, or in the zone of the system if none is
/// given.
///
/// ### [2.3.4 SystemDateTime ( temporalTimeZoneLike )](https://tc39.es/proposal-temporal/#sec-temporal-systemdatetime)
fn system_date_time<'gc>(
    agent: &mut Agent,
    time_zone: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ZonedDateTime> {
    // 1. If temporalTimeZoneLike is undefined, then
    let time_zone = if time_zone.is_undefined() {
        // a. Let timeZone be SystemTimeZoneIdentifier().
        // Dates know no other time zone than UTC either.
        TimeZone::utc()
    } else {
        // 2. Else,
        // a. Let timeZone be ? ToTemporalTimeZoneIdentifier(temporalTimeZoneLike).
        to_temporal_time_zone(agent, time_zone, gc.reborrow()).map_err(JsError::unbind)?
    };
    // 3. Let epochNs be SystemUTCEpochNanoseconds().
    let nanoseconds = system_utc_epoch_nanoseconds(agent);
    // 4. Return GetISODateTimeFor(timeZone, epochNs).
    let now = ZonedDateTime::try_new_iso(nanoseconds, time_zone);
    temporal_value(agent, now, gc.into_nogc())
}

temporal_function!(TimeZoneId, timeZoneId, 0, TemporalNow::time_zone_id);
temporal_function!(InstantNow, instant, 0, TemporalNow::instant);
temporal_function!(
    PlainDateTimeISO,
    plainDateTimeISO,
    0,
    TemporalNow::plain_date_time_iso
);
temporal_function!(
    ZonedDateTimeISO,
    zonedDateTimeISO,
    0,
    TemporalNow::zoned_date_time_iso
);
temporal_function!(PlainDateISO, plainDateISO, 0, TemporalNow::plain_date_iso);
temporal_function!(PlainTimeISO, plainTimeISO, 0, TemporalNow::plain_time_iso);

pub(crate) struct TemporalNow;

impl TemporalNow {
    /// ### [2.2.1 Temporal.Now.timeZoneId ( )](https://tc39.es/proposal-temporal/#sec-temporal.now.timezoneid)
    fn time_zone_id<'gc>(
        _: &mut Agent,
        _: Value,
        _: ArgumentsList,
        _: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return SystemTimeZoneIdentifier().
        Ok(BUILTIN_STRING_MEMORY.UTC.into())
    }

    /// ### [2.2.2 Temporal.Now.instant ( )](https://tc39.es/proposal-temporal/#sec-temporal.now.instant)
    fn instant<'gc>(
        agent: &mut Agent,
        _: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let ns be SystemUTCEpochNanoseconds().
        let nanoseconds = system_utc_epoch_nanoseconds(agent);
        // 2. Return ! CreateTemporalInstant(ns).
        temporal_result(agent, Instant::try_new(nanoseconds), gc)
    }

    /// ### [2.2.3 Temporal.Now.plainDateTimeISO ( [ temporalTimeZoneLike ] )](https://tc39.es/proposal-temporal/#sec-temporal.now.plaindatetimeiso)
    fn plain_date_time_iso<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let isoDateTime be ? SystemDateTime(temporalTimeZoneLike).
        let now = system_date_time(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Return ! CreateTemporalDateTime(isoDateTime, "iso8601").
        Ok(create_temporal(
            agent,
            now.to_plain_date_time(),
            gc.into_nogc(),
        ))
    }

    /// ### [2.2.4 Temporal.Now.zonedDateTimeISO ( [ temporalTimeZoneLike ] )](https://tc39.es/proposal-temporal/#sec-temporal.now.zoneddatetimeiso)
    fn zoned_date_time_iso<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let now = system_date_time(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Return ! CreateTemporalZonedDateTime(ns, timeZone, "iso8601").
        Ok(create_temporal(agent, now, gc.into_nogc()))
    }

    /// ### [2.2.5 Temporal.Now.plainDateISO ( [ temporalTimeZoneLike ] )](https://tc39.es/proposal-temporal/#sec-temporal.now.plaindateiso)
    fn plain_date_iso<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let isoDateTime be ? SystemDateTime(temporalTimeZoneLike).
        let now = system_date_time(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Return ! CreateTemporalDate(isoDateTime.[[ISODate]], "iso8601").
        Ok(create_temporal(agent, now.to_plain_date(), gc.into_nogc()))
    }

    /// ### [2.2.6 Temporal.Now.plainTimeISO ( [ temporalTimeZoneLike ] )](https://tc39.es/proposal-temporal/#sec-temporal.now.plaintimeiso)
    fn plain_time_iso<'gc>(
        agent: &mut Agent,
        _: Value,
        args: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let isoDateTime be ? SystemDateTime(temporalTimeZoneLike).
        let now = system_date_time(agent, args.get(0).unbind(), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 2. Return ! CreateTemporalTime(isoDateTime.[[Time]]).
        Ok(create_temporal(agent, now.to_plain_time(), gc.into_nogc()))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.temporal_now();
        let object_prototype = intrinsics.object_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(7)
            .with_prototype(object_prototype)
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal_Now.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .with_builtin_function_property::<TimeZoneId>()
            .with_builtin_function_property::<InstantNow>()
            .with_builtin_function_property::<PlainDateTimeISO>()
            .with_builtin_function_property::<ZonedDateTimeISO>()
            .with_builtin_function_property::<PlainDateISO>()
            .with_builtin_function_property::<PlainTimeISO>()
            .build();
    }
}
