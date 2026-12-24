// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [Temporal](https://tc39.es/proposal-temporal/)
//!
//! The dates, times and durations themselves, with their calendars and time
//! zones, are those of the crate `temporal`, which goes by its former name
//! `temporal_rs` here. What is here reads arguments and options in the order that
//! scripts can see, and holds the values in objects.

mod duration;
mod error;
mod fields;
mod getters;
mod instant;
mod now;
mod objects;
mod options;
mod plain_date;
mod plain_date_time;
mod plain_month_day;
mod plain_time;
mod plain_year_month;
mod texts;
mod zoned_date_time;

pub(crate) use duration::*;
pub(crate) use error::*;
pub(crate) use fields::*;
pub(crate) use getters::*;
pub(crate) use instant::*;
pub(crate) use now::*;
pub(crate) use objects::*;
pub(crate) use options::*;
pub(crate) use plain_date::*;
pub(crate) use plain_date_time::*;
pub(crate) use plain_month_day::*;
pub(crate) use plain_time::*;
pub(crate) use plain_year_month::*;
pub(crate) use texts::*;
pub(crate) use zoned_date_time::*;

pub use duration::TemporalDuration;
pub use instant::TemporalInstant;
pub use plain_date::TemporalPlainDate;
pub use plain_date_time::TemporalPlainDateTime;
pub use plain_month_day::TemporalPlainMonthDay;
pub use plain_time::TemporalPlainTime;
pub use plain_year_month::TemporalPlainYearMonth;
pub use zoned_date_time::TemporalZonedDateTime;

use crate::{
    ecmascript::{Agent, BUILTIN_STRING_MEMORY, Realm, builders::OrdinaryObjectBuilder},
    engine::NoGcScope,
    heap::WellKnownSymbols,
};

pub(crate) struct TemporalObject;

impl TemporalObject {
    /// ### [1 The Temporal Object](https://tc39.es/proposal-temporal/#sec-temporal-objects)
    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>, _: NoGcScope) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.temporal();
        let names = BUILTIN_STRING_MEMORY;
        let properties = [
            (names.Instant, intrinsics.temporal_instant().into()),
            (
                names.PlainDateTime,
                intrinsics.temporal_plain_date_time().into(),
            ),
            (names.PlainDate, intrinsics.temporal_plain_date().into()),
            (names.PlainTime, intrinsics.temporal_plain_time().into()),
            (
                names.PlainYearMonth,
                intrinsics.temporal_plain_year_month().into(),
            ),
            (
                names.PlainMonthDay,
                intrinsics.temporal_plain_month_day().into(),
            ),
            (names.Duration, intrinsics.temporal_duration().into()),
            (
                names.ZonedDateTime,
                intrinsics.temporal_zoned_date_time().into(),
            ),
            (names.Now, intrinsics.temporal_now().into()),
        ];

        let mut builder = OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(properties.len() + 1)
            .with_prototype(object_prototype);
        for (name, value) in properties {
            builder = builder.with_property(|builder| {
                builder
                    .with_key(name.into())
                    .with_value(value)
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            });
        }
        builder
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Temporal.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}
