// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString, Value},
    engine::Bindable,
};

fn assert_script(source: &str) {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let text = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
        match agent.run_script(text, gc.reborrow()) {
            Ok(value) => assert_eq!(value, Value::Boolean(true)),
            Err(error) => {
                let message = error.unbind().to_string(agent, gc);
                panic!("script threw {}", message.to_string_lossy(agent));
            }
        }
    });
    agent.remove_realm(realm);
}

#[test]
fn direct_and_reflect_apply_forward_through_nested_proxies() {
    assert_script(
        r#"
        function target(first, second) {
            'use strict';
            return [this, arguments.length, first, second];
        }
        const proxy = new Proxy(new Proxy(target, {}), {});
        const token = {};
        const bare = proxy(token, 2);
        const receiver = { proxy };
        const method = receiver.proxy(3, token);
        const reflected = Reflect.apply(proxy, null, [4, token]);
        typeof proxy === 'function' &&
            bare[0] === undefined && bare[1] === 2 && bare[2] === token && bare[3] === 2 &&
            method[0] === receiver && method[1] === 2 && method[2] === 3 && method[3] === token &&
            reflected[0] === null && reflected[1] === 2 && reflected[2] === 4 && reflected[3] === token;
        "#,
    );
}

#[test]
fn apply_getter_can_return_a_callable_proxy_as_the_trap() {
    assert_script(
        r#"
        const receiver = {};
        const token = {};
        let reads = 0;
        let calls = 0;
        let valid = false;
        function target() { throw new Error('target called'); }
        const trap = new Proxy(function (fn, self, args) {
            calls++;
            valid = this === handler && fn === target && self === receiver &&
                Array.isArray(args) && args.length === 2 && args[0] === token && args[1] === 5;
            return token;
        }, {});
        const handler = {
            get apply() {
                reads++;
                return trap;
            },
        };
        const inner = new Proxy(target, handler);
        const outer = new Proxy(inner, { apply: null });
        Reflect.apply(outer, receiver, [token, 5]) === token &&
            reads === 1 && calls === 1 && valid;
        "#,
    );
}

#[test]
fn function_prototype_call_and_apply_accept_a_callable_proxy() {
    assert_script(
        r#"
        const receiver = {};
        const token = {};
        const proxy = new Proxy(function (first, second) {
            'use strict';
            return [this, arguments.length, first, second];
        }, {});
        const called = Function.prototype.call.call(proxy, receiver, 9, token);
        const applied = Function.prototype.apply.call(proxy, null, { 0: token, 1: 8, length: 2 });
        called[0] === receiver && called[1] === 2 && called[2] === 9 && called[3] === token &&
            applied[0] === null && applied[1] === 2 && applied[2] === token && applied[3] === 8;
        "#,
    );
}

#[test]
fn reflect_apply_checks_callability_before_reading_arguments() {
    assert_script(
        r#"
        let order = '';
        const failure = {};
        const callable = new Proxy(() => 0, {
            get apply() { order += 'trap '; throw failure; },
        });
        const args = {
            get length() { order += 'length '; return 1; },
            get 0() { order += 'value '; return 0; },
        };
        const nonCallable = new Proxy({}, {
            get apply() { order += 'unexpected '; return () => 0; },
        });
        let caught;
        try {
            Reflect.apply(callable, null, args);
        } catch (error) {
            caught = error;
        }
        let rejected;
        try {
            Reflect.apply(nonCallable, null, args);
        } catch (error) {
            rejected = error;
        }
        let argumentError;
        try {
            Reflect.apply(callable, null, { length: 2, 0: {}, get 1() { throw failure; } });
        } catch (error) {
            argumentError = error;
        }
        typeof callable === 'function' && typeof nonCallable === 'object' &&
            caught === failure && rejected instanceof TypeError && argumentError === failure &&
            order === 'length value trap ';
        "#,
    );
}

#[test]
fn callable_proxy_for_an_arrow_has_no_constructor() {
    assert_script(
        r#"
        let constructReads = 0;
        const proxy = new Proxy(value => value, {
            get construct() { constructReads++; return () => ({}); },
        });
        const token = {};
        let rejected;
        try {
            new proxy(token);
        } catch (error) {
            rejected = error;
        }
        proxy(token) === token && rejected instanceof TypeError && constructReads === 0;
        "#,
    );
}
