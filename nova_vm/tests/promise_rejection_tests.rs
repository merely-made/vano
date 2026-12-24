// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a host learns about promises that are rejected without a handler.

use std::{cell::RefCell, collections::VecDeque, fmt, rc::Rc};

use nova_vm::{
    ecmascript::{
        Agent, AgentOptions, GcAgent, HostHooks, Job, Promise, PromiseRejectionTrackerOperation,
        String as JsString, Value, parse_script, script_evaluation,
    },
    engine::{Bindable, GcScope, Global, NoGcScope},
};

struct Note {
    promise: Global<Value<'static>>,
    rejected: bool,
    script: Option<&'static str>,
}

#[derive(Default)]
struct Host {
    jobs: RefCell<VecDeque<Job>>,
    notes: RefCell<Vec<Note>>,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

impl HostHooks for Host {
    fn enqueue_generic_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_promise_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_timeout_job(&self, job: Job, _milliseconds: u64) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn promise_rejection_tracker(
        &self,
        agent: &Agent,
        promise: Promise,
        operation: PromiseRejectionTrackerOperation,
        _gc: NoGcScope,
    ) {
        self.notes.borrow_mut().push(Note {
            promise: Global::new(agent, promise.unbind().into()),
            rejected: matches!(operation, PromiseRejectionTrackerOperation::Reject),
            script: agent
                .running_host_defined()
                .find_map(|name| name.downcast_ref::<&'static str>().copied()),
        });
    }
}

/// Runs a script and the jobs after it, and gives back what the host was told.
fn run(
    agent: &mut Agent,
    host: &Host,
    name: &'static str,
    source: &str,
    mut gc: GcScope,
) -> Vec<String> {
    let realm = agent.current_realm(gc.nogc());
    let source = JsString::from_string(agent, source.to_owned(), gc.nogc());
    let script = parse_script(agent, source, realm, false, Some(Rc::new(name)), gc.nogc()).unwrap();
    script_evaluation(agent, script.unbind(), gc.reborrow()).unwrap();
    loop {
        let Some(job) = host.jobs.borrow_mut().pop_front() else {
            break;
        };
        job.run(agent, gc.reborrow()).unwrap();
    }
    agent.gc(gc.reborrow());
    let notes = host.notes.take();
    notes
        .into_iter()
        .map(|note| {
            let promise = note.promise.take(agent).bind(gc.nogc());
            let Value::Promise(promise) = promise else {
                unreachable!()
            };
            let reason = promise.try_get_result(agent, gc.nogc()).unwrap();
            let reason = reason.unwrap_err().value().unbind();
            let reason = reason.string_repr(agent, gc.reborrow());
            format!(
                "{} {} in {}",
                if note.rejected { "rejected" } else { "handled" },
                reason.to_string_lossy(agent),
                note.script.unwrap_or("no script"),
            )
        })
        .collect()
}

#[test]
fn the_host_learns_about_rejected_promises() {
    let host: &'static Host = Box::leak(Box::default());
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        for (name, source, told) in [
            (
                "a",
                "var kept = Promise.reject(1);",
                &["rejected 1 in a"] as &[_],
            ),
            ("b", "kept.catch(() => {});", &["handled 1 in b"]),
            ("c", "kept.catch(() => {});", &[]),
            (
                "d",
                "new Promise((_, reject) => reject(2)).then(() => {}, () => {});",
                &["rejected 2 in d", "handled 2 in d"],
            ),
            (
                "e",
                "var give; new Promise((_, reject) => { give = reject; }).catch(() => {}); give(3);",
                &[],
            ),
            (
                "f",
                "(async () => { throw 4; })();",
                &["rejected 4 in f"],
            ),
            (
                "g",
                "Promise.resolve().then(() => { throw 5; });",
                &["rejected 5 in no script"],
            ),
            (
                "h",
                "(async () => { await (async () => { throw 6; })(); })();",
                &["rejected 6 in h", "handled 6 in h", "rejected 6 in no script"],
            ),
            (
                "i",
                "var called = (f) => f(); var fails = () => { Promise.reject(8); };",
                &[],
            ),
            (
                "j",
                "called(() => { Promise.reject(7); });",
                &["rejected 7 in j"],
            ),
            ("k", "fails();", &["rejected 8 in i"]),
        ] {
            assert_eq!(run(agent, host, name, source, gc.reborrow()), told, "{name}");
        }
    });
}
