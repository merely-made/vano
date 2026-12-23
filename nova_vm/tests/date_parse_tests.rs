// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![cfg(feature = "date")]

use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String},
    engine::Bindable,
};

#[test]
fn parse_utc_strings_and_preserve_iso_dates() {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let script = String::from_static_str(
            agent,
            r#"
            const epoch = 'Thu, 01 Jan 1970 00:00:00 GMT';
            if (Date.parse(epoch) !== 0 || new Date(epoch).valueOf() !== 0)
                throw new Error('HTTP date did not parse');

            for (const date of [
                new Date(0),
                new Date(-1000),
                new Date('0000-02-29T12:34:56Z'),
                new Date('-000001-02-03T04:05:06Z'),
                new Date('+010000-01-01T00:00:00Z'),
                new Date(-8640000000000000),
                new Date(8640000000000000),
            ]) {
                const utc = date.toUTCString();
                if (Date.parse(utc) !== date.valueOf() || new Date(utc).valueOf() !== date.valueOf())
                    throw new Error('Did not round-trip ' + utc);
            }

            const day = 86400000;
            for (const [informal, value] of [
                ['Bad, 01 Jan 1970 00:00:00 GMT', 0],
                ['Thu, 30 Feb 1970 00:00:00 GMT', 60 * day],
                ['Thu, 01 Jan 1970 24:00:00 GMT', day],
                ['Thu, 01 Jan 1970 00:00:00 UTC', 0],
            ]) {
                if (Date.parse(informal) !== value || new Date(informal).valueOf() !== value)
                    throw new Error('Did not parse ' + informal);
            }

            for (const invalid of [
                'Thu, 01 Jax 1970 00:00:00 GMT',
                'Thu, 01 Jan 1970 00:00:00 GMT trailing',
                'Thu, 01 Jan 999999 00:00:00 GMT',
            ]) {
                if (!Number.isNaN(Date.parse(invalid)) || !Number.isNaN(new Date(invalid).valueOf()))
                    throw new Error('Parsed invalid date ' + invalid);
            }

            if (Date.parse('1970-01-01T01:00:00.123+01:00') !== 123)
                throw new Error('ISO 8601 offset parsing changed');
            "#,
            gc.nogc(),
        )
        .unbind();
        if let Err(error) = agent.run_script(script, gc.reborrow()) {
            panic!(
                "{}",
                error.unbind().to_string(agent, gc).to_string_lossy(agent)
            );
        }
    });
}
