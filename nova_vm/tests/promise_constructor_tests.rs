// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Promises of any constructor: classes that extend `Promise`, `Symbol.species`,
//! constructors that only take an executor, and thenables that call the
//! resolving functions in odd ways. The cases are in
//! `sources/promiseConstructor.test.js`.

use std::{cell::RefCell, collections::VecDeque, fmt};

use nova_vm::{
    ecmascript::{
        Agent, AgentOptions, ArgumentsList, Behaviour, BuiltinFunctionArgs, GcAgent, HostHooks,
        InternalMethods, Job, JsResult, PropertyDescriptor, PropertyKey, String as JsString, Value,
        create_builtin_function, unwrap_try,
    },
    engine::{Bindable, GcScope},
};

const CASES: &str = include_str!("sources/promiseConstructor.test.js");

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

/// Runs `script` after the cases, then every job, and gives the value of
/// `result`. With `collecting`, every line that a case writes and every job is
/// followed by a collection, and garbage in front of the objects that are in use
/// makes the collections move them.
fn run(script: &str, result: &str, collecting: bool) -> String {
    let host: &'static JobQueue = Box::leak(Box::new(JobQueue::default()));
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    let result = agent.run_in_realm(&realm, |agent, mut gc| {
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
        evaluate(agent, CASES, gc.reborrow());
        evaluate(
            agent,
            &format!(
                "const lines = [];
                 let garbage = [];
                 const log = (...values) => {{
                     lines.push(values.map(String).join(' '));
                     garbage = null;
                     if ({collecting}) collect();
                 }};
                 for (let i = 0; i < 20; i++)
                     garbage.push({{ i }}, [i], () => i, new Promise(() => {{}}), Promise.withResolvers());"
            ),
            gc.reborrow(),
        );
        evaluate(agent, script, gc.reborrow());
        loop {
            let Some(job) = host.jobs.borrow_mut().pop_front() else {
                break;
            };
            job.run(agent, gc.reborrow()).expect("job should run");
            if collecting {
                agent.gc(gc.reborrow());
            }
        }
        evaluate(agent, result, gc)
    });
    agent.remove_realm(realm);
    result
}

fn failures(collecting: bool) -> Vec<String> {
    let names = run("", "Object.keys(cases).join('\\n')", false);
    assert!(names.lines().count() > 40, "the cases are there");
    names
        .lines()
        .filter_map(|name| {
            let name = format!("{name:?}");
            let result = run(
                &format!(
                    "try {{ cases[{name}].run(log); }}
                     catch (error) {{ lines.push('threw ' + error); }}"
                ),
                &format!(
                    "lines.join('\\n') === cases[{name}].want.join('\\n')
                         ? 'as wanted' : lines.join(' | ')"
                ),
                collecting,
            );
            (result != "as wanted").then(|| format!("{name}: {result}"))
        })
        .collect()
}

#[test]
fn every_case_writes_the_lines_it_wants() {
    assert_eq!(failures(false), Vec::<String>::new());
}

#[test]
fn collections_change_nothing() {
    assert_eq!(failures(true), Vec::<String>::new());
}
