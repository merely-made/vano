// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `using` declarations, `DisposableStack`, and their asynchronous parts. The
//! cases are in `sources/usingDeclarations.test.js` and
//! `sources/disposableStacks.test.js`.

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

fn evaluate(agent: &mut Agent, source: &str, mut gc: GcScope) -> Result<String, String> {
    let source = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
    match agent.run_script(source, gc.reborrow()).unbind() {
        Ok(value) => Ok(value
            .string_repr(agent, gc)
            .to_string_lossy(agent)
            .into_owned()),
        Err(error) => Err(error
            .to_string(agent, gc)
            .to_string_lossy(agent)
            .into_owned()),
    }
}

/// Runs a test and then every job that it leaves, and gives the value of
/// `result`. With `collecting`, the test collects garbage in the middle of its
/// work, and every job is followed by a collection.
fn run(source: &str, result: &str, collecting: bool) -> Result<String, String> {
    let host: &'static JobQueue = Box::leak(Box::new(JobQueue::default()));
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    let result = agent.run_in_realm(&realm, |agent, mut gc| {
        if collecting {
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
        }
        evaluate(agent, source, gc.reborrow())?;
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

#[test]
fn using_declarations_dispose_of_their_values() {
    let source = include_str!("sources/usingDeclarations.test.js");
    for collecting in [false, true] {
        assert_eq!(run(source, "'done'", collecting).as_deref(), Ok("done"));
    }
}

#[test]
fn disposable_stacks_dispose_of_their_values() {
    let source = include_str!("sources/disposableStacks.test.js");
    for collecting in [false, true] {
        assert_eq!(run(source, "result", collecting).as_deref(), Ok("done"));
    }
}
