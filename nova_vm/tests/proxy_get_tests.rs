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
fn untrapped_get_keeps_the_original_receiver() {
    assert_script(
        r#"
        const target = { value: 7, get receiver() { 'use strict'; return this; }, set writeOnly(_) {} };
        const prototype = { get inheritedReceiver() { 'use strict'; return this; } };
        Object.setPrototypeOf(target, prototype);
        const proxy = new Proxy(target, Object.create(null));
        const child = Object.create(proxy);
        const direct = proxy.receiver === proxy;
        const inherited = child.receiver === child;
        const explicit = Reflect.get(proxy, 'receiver', 3) === 3;
        const fromTargetPrototype = proxy.inheritedReceiver === proxy && child.inheritedReceiver === child;
        const explicitInherited = Reflect.get(proxy, 'inheritedReceiver', 3) === 3;
        const methodHome = { method() { 'use strict'; return super.inheritedReceiver; } };
        Object.setPrototypeOf(methodHome, proxy);
        const superReceiver = methodHome.method.call(5) === 5;
        direct && inherited && explicit && fromTargetPrototype && explicitInherited &&
            superReceiver && proxy.value === 7 && proxy.writeOnly === undefined;
        "#,
    );
}

#[test]
fn reads_recheck_the_handler_after_mutations() {
    assert_script(
        r#"
        const handler = Object.create(null);
        const target = { value: 3 };
        const proxy = new Proxy(target, handler);
        const child = Object.create(proxy);
        function read(object) { return object.value; }
        for (let i = 0; i < 8; i++) {
            if (read(proxy) !== 3 || read(child) !== 3) throw new Error('initial read');
        }
        handler.get = function (object, key, receiver) {
            if (this !== handler || object !== target || key !== 'value') throw new Error('trap arguments');
            return receiver === child ? 11 : 13;
        };
        const ownTrap = read(proxy) === 13 && read(child) === 11;
        delete handler.get;
        const prototype = Object.create(null);
        Object.setPrototypeOf(handler, prototype);
        const untrapped = read(proxy) === 3 && read(child) === 3;
        prototype.get = function () { return 17; };
        const inheritedTrap = read(proxy) === 17 && read(child) === 17;
        delete prototype.get;
        target.value = 5;
        const targetMutated = read(proxy) === 5 && read(child) === 5;
        delete target.value;
        Object.setPrototypeOf(target, {value: 19});
        const targetInherited = read(proxy) === 19 && read(child) === 19;
        ownTrap && untrapped && inheritedTrap && targetMutated && targetInherited;
        "#,
    );
}

#[test]
fn accessor_and_invalid_traps_use_the_regular_get_path() {
    assert_script(
        r#"
        const target = { value: 1 };
        let traps = 0;
        let calls = 0;
        const handler = {
            get get() {
                traps++;
                return function (object, key, receiver) {
                    calls++;
                    return this === handler && object === target && key === 'value' && receiver === proxy;
                };
            },
        };
        const proxy = new Proxy(target, handler);
        const trapped = proxy.value;
        const invalid = new Proxy(target, {get: 42});
        let rejected = false;
        try { invalid.value; } catch (error) { rejected = error instanceof TypeError; }
        trapped && traps === 1 && calls === 1 && rejected;
        "#,
    );
}

#[test]
fn exotic_target_prototype_uses_the_regular_get_path() {
    assert_script(
        r#"
        const prototype = new Proxy({}, {
            get(target, key, receiver) {
                if (key !== 'receiver') throw new Error('unexpected key');
                return receiver;
            },
        });
        const target = Object.create(prototype);
        const proxy = new Proxy(target, Object.create(null));
        const child = Object.create(proxy);
        proxy.receiver === proxy && child.receiver === child &&
            Reflect.get(proxy, 'receiver', 3) === 3;
        "#,
    );
}

#[test]
fn exotic_handler_prototype_uses_the_regular_trap_lookup() {
    assert_script(
        r#"
        let lookups = 0;
        const handlerPrototype = new Proxy(Object.create(null), {
            get(target, key) {
                if (key !== 'get') throw new Error('unexpected trap lookup');
                lookups++;
                return function (object, key, receiver) {
                    return this === handler && key === 'receiver' ? receiver : null;
                };
            },
        });
        const handler = Object.create(handlerPrototype);
        const proxy = new Proxy({}, handler);
        proxy.receiver === proxy && lookups === 1;
        "#,
    );
}
