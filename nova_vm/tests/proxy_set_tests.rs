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
fn undeclared_variables_pass_an_untrapped_proxy_above_the_global() {
    assert_script(
        r#"
        Object.setPrototypeOf(globalThis, new Proxy(Object.create(Object.prototype), {}));
        function write(value) { undeclared = value; return globalThis.undeclared === value; }
        let right = true;
        for (let i = 0; i < 8; i++) {
            right = right && write(i) && delete globalThis.undeclared;
        }
        undeclared = 7;
        right && Object.hasOwn(globalThis, 'undeclared') && undeclared === 7;
        "#,
    );
}

#[test]
fn undeclared_variables_reach_the_set_trap_with_the_global_as_receiver() {
    assert_script(
        r#"
        let seen = [];
        const global = globalThis;
        Object.setPrototypeOf(global, new Proxy({}, {
            set(target, key, value, receiver) {
                seen.push(key, value, receiver === global);
                return true;
            }
        }));
        undeclared = 3;
        seen.length === 3 && seen[0] === 'undeclared' && seen[1] === 3 && seen[2] &&
            !Object.hasOwn(global, 'undeclared');
        "#,
    );
}

#[test]
fn undeclared_variables_call_a_setter_behind_a_proxy() {
    assert_script(
        r#"
        let given;
        const global = globalThis;
        const target = { set hidden(value) { given = [this === global, value]; } };
        Object.setPrototypeOf(global, new Proxy(target, { has() { return false; } }));
        hidden = 5;
        given[0] && given[1] === 5;
        "#,
    );
}

#[test]
fn a_variable_that_goes_away_during_its_assignment_passes_the_proxy() {
    assert_script(
        r#"
        Object.setPrototypeOf(globalThis, new Proxy({}, {}));
        globalThis.gone = 1;
        gone = (delete globalThis.gone, 2);
        gone === 2;
        "#,
    );
}

#[test]
fn undeclared_variables_still_throw_in_strict_mode() {
    assert_script(
        r#"
        Object.setPrototypeOf(globalThis, new Proxy({}, {}));
        let thrown;
        (function () {
            'use strict';
            try { undeclared = 1; } catch (error) { thrown = error; }
        })();
        thrown instanceof ReferenceError && !('undeclared' in globalThis);
        "#,
    );
}
