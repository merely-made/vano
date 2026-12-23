// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nova_vm::{
    ecmascript::{Agent, AgentOptions, DefaultHostHooks, GcAgent, String as JsString, Value},
    engine::{Bindable, GcScope},
};

fn run_script<'gc>(agent: &mut Agent, source: &str, gc: GcScope<'gc, '_>) -> Value<'gc> {
    let source = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
    agent
        .run_script(source, gc)
        .expect("script should complete")
}

fn eval_string(agent: &mut Agent, source: &str, gc: GcScope) -> String {
    let value = run_script(agent, source, gc);
    JsString::try_from(value)
        .expect("script should return a string")
        .to_string_lossy(agent)
        .into_owned()
}

fn with_agent(options: AgentOptions, f: impl FnOnce(&mut Agent, GcScope)) {
    let mut agent = GcAgent::new(options, &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, gc| f(agent, gc));
    agent.remove_realm(realm);
}

#[test]
fn stack_names_the_error_and_the_active_calls() {
    with_agent(AgentOptions::default(), |agent, mut gc| {
        for (source, expected) in [
            (
                "function inner() { return new TypeError('boom'); }
                 function outer() { return inner(); }
                 outer().stack",
                "TypeError: boom\n    at inner\n    at outer\n    at <main>",
            ),
            ("new Error().stack", "Error\n    at <main>"),
            (
                "RangeError('called').stack",
                "RangeError: called\n    at <main>",
            ),
            (
                "class Mine extends Error {}; new Mine('sub').stack",
                "Error: sub\n    at Mine\n    at <main>",
            ),
            (
                "(() => new Error('arrow'))().stack",
                "Error: arrow\n    at <anonymous>\n    at <main>",
            ),
            (
                "try { JSON.parse('{') } catch (e) { e.stack.replace(/: .*/, '') }",
                "SyntaxError\n    at parse\n    at <main>",
            ),
            (
                "{ const e = new Error('created'); e.message = 'changed'; e.stack }",
                "Error: created\n    at <main>",
            ),
        ] {
            assert_eq!(eval_string(agent, source, gc.reborrow()), expected);
        }
    });
}

#[test]
fn stack_is_an_accessor_on_the_error_prototype() {
    with_agent(AgentOptions::default(), |agent, gc| {
        let result = run_script(
            agent,
            r#"
            const { get, set, enumerable, configurable } =
                Object.getOwnPropertyDescriptor(Error.prototype, 'stack');
            const throws = (f) => { try { f(); } catch (e) { return e instanceof TypeError; } };
            const error = new Error('own');
            const plain = {};
            const own = !Object.hasOwn(error, 'stack');
            error.stack = 'replaced';
            set.call(plain, 'plain');
            get.name === 'get stack' && set.name === 'set stack' &&
                !enumerable && configurable && own &&
                error.stack === 'replaced' && Object.keys(error).includes('stack') &&
                plain.stack === 'plain' && get.call(plain) === undefined &&
                Error.prototype.stack === undefined &&
                throws(() => get.call(1)) && throws(() => set.call(1, '')) &&
                throws(() => { new Error().stack = 1; }) &&
                throws(() => { Error.prototype.stack = ''; })
        "#,
            gc,
        );
        assert_eq!(result, Value::Boolean(true));
    });
}

#[test]
fn stack_records_as_many_calls_as_the_host_asks_for() {
    const SOURCE: &str = "function deep(n) { return n ? deep(n - 1) : new Error('deep'); }
         deep(30).stack.split('\\n').length - 1 + ''";
    for (stack_trace_limit, expected) in [(None, "10"), (Some(0), "0"), (Some(100), "32")] {
        with_agent(
            AgentOptions {
                stack_trace_limit,
                ..Default::default()
            },
            |agent, gc| assert_eq!(eval_string(agent, SOURCE, gc), expected),
        );
    }
}

#[test]
fn stack_outlives_the_functions_it_names() {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, gc| {
        run_script(
            agent,
            "globalThis.error = (() => {
                 const filler = Array.from({ length: 100 }, (_, i) => 'a name to collect ' + i);
                 const holder = { aFunctionThatIsCollectedLater() { return new Error('a long message'); } };
                 return filler.length && holder.aFunctionThatIsCollectedLater();
             })();",
            gc,
        );
    });
    agent.gc();
    agent.run_in_realm(&realm, |agent, gc| {
        assert_eq!(
            eval_string(agent, "error.stack", gc),
            "Error: a long message\n    at aFunctionThatIsCollectedLater\n    at <anonymous>\n    at <main>"
        );
    });
    agent.remove_realm(realm);
}
