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
            Ok(value) => {
                let value = value.unbind();
                let shown = value
                    .string_repr(agent, gc)
                    .to_string_lossy(agent)
                    .into_owned();
                assert_eq!(value, Value::Boolean(true), "script returned {shown}");
            }
            Err(error) => {
                let message = error.unbind().to_string(agent, gc);
                panic!("script threw {}", message.to_string_lossy(agent));
            }
        }
    });
    agent.remove_realm(realm);
}

#[test]
fn equal_numbers_are_one_key_when_built_from_an_array() {
    assert_script(
        r#"
        const number = 0.1234567890123;
        const bigint = 123456789012345678901234567890n;
        const values = [number, number * 1, bigint, bigint + 0n, NaN, 0 / 0, 0, -0];
        const set = new Set(values);
        const map = new Map(values.map((value, index) => [value, index]));
        const added = new Set();
        for (const value of values) added.add(value);
        set.size === 4 && map.size === 4 && added.size === 4
            && [...map.values()].join() === "1,3,5,7"
            && [...set].join() === [...added].join();
        "#,
    );
}
