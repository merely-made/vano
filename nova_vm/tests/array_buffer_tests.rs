#![cfg(feature = "shared-array-buffer")]

use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString},
    engine::Bindable,
};

fn run(source: &str) -> String {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    let mut shown = String::new();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let text = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
        match agent.run_script(text, gc.reborrow()) {
            Ok(value) => {
                let value = value.unbind();
                shown = value
                    .string_repr(agent, gc)
                    .to_string_lossy(agent)
                    .into_owned();
            }
            Err(error) => {
                let message = error.unbind().to_string(agent, gc);
                panic!("script threw {}", message.to_string_lossy(agent));
            }
        }
    });
    agent.remove_realm(realm);
    shown
}

#[test]
fn is_view_knows_every_kind_of_view() {
    let missed = run(r#"
        [
            "Int8Array", "Uint8Array", "Uint8ClampedArray", "Int16Array", "Uint16Array",
            "Int32Array", "Uint32Array", "Float16Array", "Float32Array", "Float64Array",
            "BigInt64Array", "BigUint64Array", "DataView",
        ]
            .filter(name => name in globalThis)
            .flatMap(name => [ArrayBuffer, SharedArrayBuffer].map(memory => [name, memory]))
            .filter(([name, memory]) => !ArrayBuffer.isView(new globalThis[name](new memory(8))))
            .map(([name, memory]) => `${name} on ${memory.name}`)
            .join() || "none";
        "#);
    assert_eq!(missed, "none");
}

#[test]
fn is_view_refuses_everything_else() {
    let taken = run(r#"
        [undefined, null, 1, "view", {}, [], new ArrayBuffer(8), new SharedArrayBuffer(8),
            new Proxy(new Uint8Array(1), {})]
            .filter(value => ArrayBuffer.isView(value)).length;
        "#);
    assert_eq!(taken, "0");
}
