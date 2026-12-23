use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString, Value},
    engine::Bindable,
};

const PRELUDE: &str = r#"
    function garbage() {
        for (let i = 0; i < 2000; i++) ({ i });
    }
    function collect() {
        for (let round = 0; round < 10; round++) {
            const kept = [];
            for (let i = 0; i < 40000; i++) kept.push({ i });
        }
    }
"#;

fn assert_script(source: &str) {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let text = JsString::from_string(agent, format!("{PRELUDE}{source}"), gc.nogc()).unbind();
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
fn push_keeps_its_items_while_a_set_trap_collects() {
    assert_script(
        r#"
        const target = [];
        const proxy = new Proxy(target, {
            set(object, key, value) {
                collect();
                object[key] = value;
                return true;
            },
        });
        garbage();
        Array.prototype.push.call(proxy, { n: 1 }, { n: 2 }, { n: 3 });
        target.length === 3 && target.map((item) => item.n).join() === "1,2,3";
        "#,
    );
}

#[test]
fn string_concat_keeps_its_arguments() {
    assert_script(
        r#"
        garbage();
        "start/".concat(
            { toString() { collect(); return "first part/"; } },
            { toString() { return "second part/"; } },
            "third part of the text".toUpperCase(),
        ) === "start/first part/second part/THIRD PART OF THE TEXT";
        "#,
    );
}

#[test]
fn integrity_levels_keep_their_object() {
    assert_script(
        r#"
        garbage();
        const frozen = Object.freeze(new Proxy({ a: 1 }, {
            preventExtensions(target) {
                collect();
                return Reflect.preventExtensions(target);
            },
        }));
        garbage();
        const tested = Object.isFrozen(new Proxy(Object.freeze({ b: 2 }), {
            isExtensible(target) {
                collect();
                return Reflect.isExtensible(target);
            },
        }));
        tested && Object.isFrozen(frozen) && frozen.a === 1;
        "#,
    );
}

#[test]
fn data_view_setters_keep_their_value() {
    assert_script(
        r#"
        const view = new DataView(new ArrayBuffer(16));
        garbage();
        view.setFloat64({ valueOf() { collect(); return 0; } }, { valueOf() { return 7; } });
        garbage();
        view.setInt32({ valueOf() { collect(); return 8; } }, { valueOf() { return 9; } });
        view.getFloat64(0) === 7 && view.getInt32(8) === 9;
        "#,
    );
}

#[test]
fn the_function_constructor_keeps_its_arguments() {
    assert_script(
        r#"
        garbage();
        const add = new Function(
            { toString() { collect(); return "a"; } },
            { toString() { return "b"; } },
            { toString() { return "return a + b"; } },
        );
        add(2, 3) === 5;
        "#,
    );
}

#[test]
fn own_property_tests_keep_their_receiver() {
    assert_script(
        r#"
        const key = { toString() { collect(); return "zz"; } };
        garbage();
        const own = Object.prototype.hasOwnProperty.call({ zz: 1 }, key);
        garbage();
        const enumerable = Object.prototype.propertyIsEnumerable.call({ zz: 1 }, key);
        own && enumerable;
        "#,
    );
}

#[test]
fn typed_arrays_keep_the_array_like_they_copy() {
    assert_script(
        r#"
        garbage();
        const bytes = new Uint8Array({ get length() { collect(); return 2; }, 0: 5, 1: 6 });
        bytes.join() === "5,6";
        "#,
    );
}

#[test]
fn hypot_keeps_its_arguments() {
    assert_script(
        r#"
        garbage();
        Math.hypot({ valueOf() { collect(); return 3; } }, { valueOf() { return 4; } }) === 5;
        "#,
    );
}
