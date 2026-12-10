// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A realm the host removes becomes collectable: its intrinsics die with it.

use nova_vm::{
    ecmascript::{
        AgentOptions, DefaultHostHooks, GcAgent, InternalMethods, PropertyDescriptor, PropertyKey,
        RealmRoot, String as JsString,
    },
    engine::{Bindable, Global},
};

const CHILD_WORK: &str = "class A { #x = 1; get x() { return this.#x; } }
let a = new A();
var o = { a, f() { return a.x; } };
Object.setPrototypeOf({}, A.prototype);
[1, 2, 3].map(x => ({ x }));
JSON.parse('{\"k\":1}');
var q = { shared: 1 };
for (let i = 0; i < 4; i++) q.shared + [i].length;
Object";

/// A long-lived parent function that reads the same property names as the
/// child: property lookup caches are shared by key across the agent.
const PARENT_WORK: &str = "function readShared(o) { return o.shared + [o].length; }
for (let i = 0; i < 4; i++) readShared({ shared: i });
0";

fn run(agent: &mut GcAgent, realm: &RealmRoot, source: &str) -> std::string::String {
    agent.run_in_realm(realm, |agent, mut gc| {
        let text = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
        let value = agent.run_script(text, gc.reborrow()).unwrap().unbind();
        value
            .to_string(agent, gc)
            .unwrap()
            .to_string_lossy(agent)
            .into_owned()
    })
}

#[test]
fn removed_realm_intrinsics_are_collected() {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let parent = agent.create_default_realm();
    let child = agent.create_default_realm();
    run(&mut agent, &parent, PARENT_WORK);
    let object = agent.run_in_realm(&child, |agent, mut gc| {
        let text = JsString::from_string(agent, CHILD_WORK.to_owned(), gc.nogc()).unbind();
        let value = agent.run_script(text, gc.reborrow()).unwrap().unbind();
        Global::new(agent, value)
    });
    agent.run_in_realm(&parent, |agent, mut gc| {
        let object = object.take(agent);
        let global = agent.current_realm(gc.nogc()).global_object(agent).unbind();
        let key = PropertyKey::from_str(agent, "probe", gc.nogc()).unbind();
        global
            .internal_define_own_property(
                agent,
                key,
                PropertyDescriptor {
                    value: Some(object),
                    writable: Some(true),
                    configurable: Some(true),
                    enumerable: Some(true),
                    ..Default::default()
                },
                gc.reborrow(),
            )
            .unwrap();
    });
    run(
        &mut agent,
        &parent,
        "var intrinsic = new WeakRef(probe); var control = new WeakRef({}); delete globalThis.probe; readShared({ shared: 1 })",
    );
    let seen = "[!!control.deref(), !!intrinsic.deref()].join()";
    // While the host holds the realm, its intrinsics stay alive.
    agent.gc();
    agent.gc();
    assert_eq!(run(&mut agent, &parent, seen), "false,true");
    agent.remove_realm(child);
    agent.gc();
    agent.gc();
    assert_eq!(run(&mut agent, &parent, seen), "false,false");
    // The surviving realm still works after the removed one is swept,
    // including through the shared lookup caches.
    assert_eq!(
        run(
            &mut agent,
            &parent,
            "[1, 2].map(x => ({ x })).length + Object.keys({ a: 1 }).length + readShared({ shared: 5 })"
        ),
        "9"
    );
}
