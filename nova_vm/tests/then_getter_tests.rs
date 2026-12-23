// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Resolving a promise with an object gets the "then" property of the object.
//! Script can put a getter there, on the object itself or on
//! `Object.prototype`, and it runs in the middle of the engine's own work.

use std::{cell::RefCell, collections::VecDeque, fmt};

use nova_vm::{
    ecmascript::{
        Agent, AgentOptions, ArgumentsList, Behaviour, BuiltinFunctionArgs, GcAgent, HostHooks,
        InternalMethods, Job, JsResult, PropertyDescriptor, PropertyKey, String as JsString, Value,
        create_builtin_function, unwrap_try,
    },
    engine::{Bindable, GcScope},
};

#[derive(Default)]
struct JobQueue {
    jobs: RefCell<VecDeque<Job>>,
}

impl fmt::Debug for JobQueue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobQueue").finish_non_exhaustive()
    }
}

impl HostHooks for JobQueue {
    fn enqueue_generic_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_promise_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_timeout_job(&self, job: Job, _milliseconds: u64) {
        self.jobs.borrow_mut().push_back(job);
    }
}

fn collect<'gc>(
    agent: &mut Agent,
    _this: Value,
    _arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    agent.gc(gc.reborrow());
    Ok(Value::Undefined)
}

fn evaluate(agent: &mut Agent, source: &str, mut gc: GcScope) -> String {
    let source = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
    let value = agent
        .run_script(source, gc.reborrow())
        .unbind()
        .expect("script should run");
    value
        .string_repr(agent, gc)
        .to_string_lossy(agent)
        .into_owned()
}

/// Puts a getter for "then" on `Object.prototype`, runs `script` and then every
/// job. The getter calls `onThen` with the object and returns what that gives.
/// Garbage in front of the objects that are in use makes every collection move
/// them.
fn run_with(script: &str, collect_in_getter: bool) -> String {
    let host: &'static JobQueue = Box::leak(Box::new(JobQueue::default()));
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    let log = agent.run_in_realm(&realm, |agent, mut gc| {
        let collect = create_builtin_function(
            agent,
            Behaviour::Regular(collect),
            BuiltinFunctionArgs::new(0, "collect"),
            gc.nogc(),
        );
        let global = agent.current_realm(gc.nogc()).global_object(agent);
        let key = PropertyKey::from_static_str(agent, "collect", gc.nogc());
        let descriptor = PropertyDescriptor::new_prototype_method_descriptor(collect);
        unwrap_try(global.try_define_own_property(agent, key, descriptor, None, gc.nogc()));
        let collect_in_getter = if collect_in_getter { "collect();" } else { "" };
        evaluate(
            agent,
            &format!(
                "globalThis.lines = [];
                 globalThis.log = line => {{ lines.push(String(line)); }};
                 globalThis.onThen = () => undefined;
                 globalThis.garbage = [];
                 for (let i = 0; i < 100; i++) garbage.push({{ i }}, [i], () => i);
                 globalThis.litter = () => {{ garbage = null; }};
                 Object.defineProperty(Object.prototype, 'then', {{
                     configurable: true,
                     get() {{ {collect_in_getter} return onThen(this); }},
                 }});"
            ),
            gc.reborrow(),
        );
        evaluate(agent, script, gc.reborrow());
        loop {
            let Some(job) = host.jobs.borrow_mut().pop_front() else {
                break;
            };
            job.run(agent, gc.reborrow()).expect("job should run");
        }
        evaluate(agent, "lines.join(' ')", gc)
    });
    agent.remove_realm(realm);
    log
}

fn run(script: &str) -> String {
    let log = run_with(script, false);
    assert_eq!(
        log,
        run_with(script, true),
        "a collection whenever the getter runs"
    );
    log
}

#[test]
fn an_async_function_gets_then_before_it_returns() {
    assert_eq!(
        run("onThen = object => { log(`then of ${object.name}`); };
             async function f() { return { name: 'result' }; }
             litter();
             const promise = f();
             log('called');
             promise.then(object => log(object.name));"),
        "then of result called result"
    );
    assert_eq!(
        run("onThen = object => { log(`then of ${object.name}`); };
             async function f() { await 0; return { name: 'result' }; }
             litter();
             const promise = f();
             log('called');
             promise.then(object => log(object.name));"),
        "called then of result result"
    );
}

#[test]
fn an_error_of_the_getter_rejects_the_promise() {
    assert_eq!(
        run("onThen = object => { throw 'from the getter'; };
             async function f() { return {}; }
             async function* g() { yield 1; }
             f().catch(log);
             g().next().catch(log);
             g().return().catch(log);"),
        "from the getter from the getter from the getter"
    );
}

#[test]
fn a_function_from_the_getter_is_called() {
    assert_eq!(
        run(
            "onThen = object => object.name && (resolve => resolve('replaced'));
             async function f() { return { name: 'result' }; }
             f().then(log);"
        ),
        "replaced"
    );
}

#[test]
fn an_async_generator_keeps_its_variables_while_the_getter_runs() {
    assert_eq!(
        run("onThen = object => { log(`then of ${object.value}`); };
             async function* g(argument) {
                 const kept = { name: 'kept' };
                 litter();
                 for (const item of [{ name: 'a' }, { name: 'b' }]) {
                     const sent = yield item.name + argument.name;
                     log(`${item.name} ${kept.name} ${argument.name} ${sent}`);
                 }
                 return kept.name;
             }
             (async () => {
                 const generator = g({ name: 'argument' });
                 await generator.next();
                 await generator.next(1);
                 await generator.next(2);
             })();"),
        "then of aargument a kept argument 1 \
         then of bargument b kept argument 2 \
         then of kept"
    );
}

#[test]
fn the_getter_can_ask_an_async_generator_for_more() {
    assert_eq!(
        run("let generator;
             let asked = 0;
             onThen = object => {
                 if (object.done !== undefined && asked < 3) {
                     asked++;
                     generator.next().then(({ value, done }) => log(`${value} ${done}`));
                 }
             };
             generator = (async function* () { yield 'a'; yield 'b'; })();
             litter();
             generator.next().then(({ value, done }) => log(`${value} ${done}`));"),
        "a false b false undefined true undefined true"
    );
}

#[test]
fn a_queue_of_requests_is_drained() {
    assert_eq!(
        run(
            "onThen = object => { if ('done' in object) log(`then of ${object.value}`); };
             const generator = (async function* () { yield 'a'; })();
             litter();
             for (const request of [
                 generator.next(), generator.next(), generator.next(), generator.return('last'),
                 generator.next(),
             ]) {
                 request.then(({ value, done }) => log(`${value} ${done}`));
             }"
        ),
        "then of a then of undefined then of undefined a false undefined true undefined true \
         then of last then of undefined last true undefined true"
    );
}

#[test]
fn leaving_a_loop_over_a_plain_iterator_gets_then() {
    assert_eq!(
        run(
            "onThen = object => { if ('done' in object) log(`then of ${object.done}`); };
             const iterable = {
                 [Symbol.iterator]: () => ({ next: () => ({ value: 'item', done: false }) }),
             };
             litter();
             (async () => {
                 for await (const item of iterable) { log(item); break; }
                 log('left');
             })();"
        ),
        "then of false item then of true left"
    );
}

#[test]
fn returning_from_a_delegated_plain_iterator_gets_then() {
    assert_eq!(
        run(
            "onThen = object => { if ('done' in object) log(`then of ${object.value}`); };
             const iterable = {
                 [Symbol.iterator]: () => ({ next: () => ({ value: 'item', done: false }) }),
             };
             litter();
             const generator = (async function* () { yield* iterable; })();
             (async () => {
                 await generator.next();
                 const { value, done } = await generator.return('stop');
                 log(`${value} ${done}`);
             })();"
        ),
        "then of item then of item then of stop then of stop stop true"
    );
}
