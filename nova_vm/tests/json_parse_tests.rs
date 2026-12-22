// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString, Value},
    engine::Bindable,
};

fn script_is_true(source: &str) {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, gc| {
        let source = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
        let value = agent
            .run_script(source, gc)
            .expect("script should complete");
        assert_eq!(value, Value::Boolean(true));
    });
    agent.remove_realm(realm);
}

/// JSON.parse reads the code points of its string, so lone surrogates, raw
/// or escaped, survive into keys and values.
#[test]
fn json_parse_keeps_lone_surrogates() {
    script_is_true(
        r#"
        const a = JSON.parse('"\\ud800x\\udc00\\ud834\\udd1e"');
        const raw = JSON.parse('"' + String.fromCharCode(0xd800) + '"');
        const b = JSON.parse('{"\\udc00": 1}');
        a.length === 5 && a.charCodeAt(0) === 0xd800 && a.charCodeAt(2) === 0xdc00 &&
            a.codePointAt(3) === 0x1d11e && raw.charCodeAt(0) === 0xd800 &&
            Object.keys(b)[0].charCodeAt(0) === 0xdc00
        "#,
    );
}

#[test]
fn json_parse_grammar_and_values() {
    script_is_true(
        r#"
        const v = JSON.parse(' {"0": [1, -0, 1.5e3, "\\u0041"], "__proto__": null} ');
        const deep = JSON.parse('['.repeat(100000) + ']'.repeat(100000));
        let errors = 0;
        for (const t of ['[1,]', '{"a":1,}', '01', '"\\x"', '"\t"', '1 2', '-', '.5', '1.', '1e', '', '[', '{"a" 1}', 'tru']) {
            try { JSON.parse(t); } catch (e) { if (e instanceof SyntaxError) errors++; }
        }
        1 / v[0][1] === -Infinity && v[0][2] === 1500 && v[0][3] === 'A' &&
            Object.getPrototypeOf(v) === Object.prototype && Object.hasOwn(v, '__proto__') &&
            Array.isArray(deep) && errors === 14
        "#,
    );
}

/// A reviver or `JSON.stringify` over a very deep value throws a RangeError
/// instead of overflowing the native stack.
#[test]
fn deep_values_throw_instead_of_overflowing() {
    script_is_true(
        r#"
        const text = '['.repeat(100000) + ']'.repeat(100000);
        function range(f) { try { f(); return false; } catch (e) { return e instanceof RangeError; } }
        range(() => JSON.parse(text, (k, v) => v)) && range(() => JSON.stringify(JSON.parse(text)))
        "#,
    );
}
