// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ### [27.2.1.1 PromiseCapability Records](https://tc39.es/ecma262/#sec-promisecapability-records)

use std::ops::ControlFlow;

use crate::ecmascript::InternalSlots;
use crate::{
    ecmascript::{
        Agent, ArgumentsList, Array, BUILTIN_STRING_MEMORY, Behaviour, BuiltinFunctionArgs,
        BuiltinPromiseResolvingFunction, ExceptionType, Function, JsResult, Object, Promise,
        PromiseHeapData, PromiseRejectionTrackerOperation, PromiseResolvingFunctionType,
        PromiseState, TryError, TryGetResult, TryResult, Value, active_builtin_capture,
        call_function, construct, create_builtin_function_with_captures, get, is_callable,
        is_constructor, try_get,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, CompactionLists, CreateHeapData, HeapMarkAndSweep, WorkQueues,
    },
};

use super::promise_jobs::new_promise_resolve_thenable_job;

/// A promise capability encapsulates a promise, adding methods that are capable
/// of resolving or rejecting that promise.
///
/// NOTE: In the spec, promise capability records contain an object that is
/// usable as a promise, together with its resolve and reject functions. This
/// is the capability of a promise that %Promise% itself made. It has no
/// functions, because nobody can tell whether they exist until script gets to
/// see them, and then [`PromiseCapability::create_resolving_functions`] makes
/// them. The capability of a promise that any other constructor made is a
/// `PromiseCapabilityRecord`.
///
/// In the spec, the two functions share an `AlreadyResolved` record. A promise
/// can get a second pair of functions with a record of its own: when the first
/// pair resolves the promise with a thenable, the job that calls the
/// thenable's "then" method makes the next pair. So the pairs of a promise are
/// used up one after the other, and `times_resolved` says which of them this
/// is: it has been used if the promise is settled, or if the promise has been
/// resolved with a thenable more often than it had been when the pair was
/// made.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PromiseCapability<'a> {
    pub(crate) promise: Promise<'a>,
    pub(crate) times_resolved: u32,
}

impl<'a> PromiseCapability<'a> {
    /// ### [27.2.1.5 NewPromiseCapability ( C )](https://tc39.es/ecma262/#sec-newpromisecapability)
    ///
    /// Create a new PromiseCapability for the current realm's %Promise%.
    ///
    /// NOTE: The operation for any constructor C is
    /// `PromiseCapabilityRecord::new`.
    pub fn new(agent: &mut Agent, gc: NoGcScope<'a, '_>) -> Self {
        Self::from_promise(
            {
                let created: Promise = agent.heap.create(PromiseHeapData::default());
                created.create_backing_object(agent);
                created
            },
            true,
        )
        .bind(gc)
    }

    /// Recreate a PromiseCapability from its associated [`Promise`].
    ///
    /// If `must_be_unresolved` is true, the capability has no effect once the
    /// promise has been resolved, even if it is still pending because it waits
    /// for a thenable. If it is false, the capability works until the promise
    /// is settled.
    ///
    /// [`Promise`]: crate::ecmascript::Promise
    pub fn from_promise(promise: Promise<'a>, must_be_unresolved: bool) -> Self {
        Self {
            promise,
            times_resolved: if must_be_unresolved { 0 } else { u32::MAX },
        }
    }

    /// The capability for the next pair of resolving functions of a promise
    /// that has been resolved with a thenable.
    pub(super) fn next_of_promise(agent: &Agent, promise: Promise<'a>) -> Self {
        let times_resolved = match promise.get(agent).promise_state {
            PromiseState::Pending { times_resolved, .. } => times_resolved,
            _ => u32::MAX,
        };
        Self {
            promise,
            times_resolved,
        }
    }

    /// Get the associated [`Promise`].
    ///
    /// [`Promise`]: crate::ecmascript::Promise
    pub fn promise(&self) -> Promise<'a> {
        self.promise
    }

    /// ### [27.2.1.3 CreateResolvingFunctions ( promise )](https://tc39.es/ecma262/#sec-createresolvingfunctions)
    pub(crate) fn create_resolving_functions(
        &self,
        agent: &mut Agent,
        gc: NoGcScope<'a, '_>,
    ) -> (
        BuiltinPromiseResolvingFunction<'a>,
        BuiltinPromiseResolvingFunction<'a>,
    ) {
        (
            BuiltinPromiseResolvingFunction::new(
                agent,
                PromiseResolvingFunctionType::Resolve(self.clone()),
                gc,
            ),
            BuiltinPromiseResolvingFunction::new(
                agent,
                PromiseResolvingFunctionType::Reject(self.clone()),
                gc,
            ),
        )
    }

    fn is_already_resolved(&self, agent: &Agent) -> bool {
        match self.promise.get(agent).promise_state {
            PromiseState::Pending { times_resolved, .. } => times_resolved > self.times_resolved,
            _ => true,
        }
    }

    /// ### [27.2.1.4 FulfillPromise ( promise, value )](https://tc39.es/ecma262/#sec-fulfillpromise)
    pub(crate) fn internal_fulfill(&self, agent: &mut Agent, value: Value, gc: NoGcScope) {
        // 1. Assert: The value of promise.[[PromiseState]] is pending.
        // 2. Let reactions be promise.[[PromiseFulfillReactions]].
        let promise_state = &mut self.promise.get_mut(agent).promise_state;
        let reactions = match promise_state {
            PromiseState::Pending {
                fulfill_reactions, ..
            } => fulfill_reactions.take(),
            _ => unreachable!(),
        };
        // 3. Set promise.[[PromiseResult]] to value.
        // 4. Set promise.[[PromiseFulfillReactions]] to undefined.
        // 5. Set promise.[[PromiseRejectReactions]] to undefined.
        // 6. Set promise.[[PromiseState]] to FULFILLED.
        *promise_state = PromiseState::Fulfilled {
            promise_result: value.unbind(),
        };
        // 7. Perform TriggerPromiseReactions(reactions, value)
        if let Some(reactions) = reactions {
            reactions.trigger(agent, value, gc);
        }
    }

    /// ### [27.2.1.7 RejectPromise ( promise, reason )](https://tc39.es/ecma262/#sec-rejectpromise)
    fn internal_reject(&self, agent: &mut Agent, reason: Value, gc: NoGcScope) {
        // 1. Assert: The value of promise.[[PromiseState]] is pending.
        // 2. Let reactions be promise.[[PromiseRejectReactions]].
        let promise_state = &mut self.promise.get_mut(agent).promise_state;
        let reactions = match promise_state {
            PromiseState::Pending {
                reject_reactions, ..
            } => reject_reactions.take(),
            _ => unreachable!(),
        };
        // 3. Set promise.[[PromiseResult]] to reason.
        // 4. Set promise.[[PromiseFulfillReactions]] to undefined.
        // 5. Set promise.[[PromiseRejectReactions]] to undefined.
        // 6. Set promise.[[PromiseState]] to REJECTED.
        // NOTE: [[PromiseIsHandled]] for pending promises corresponds to
        // whether [[PromiseRejectReactions]] is not empty.
        let is_handled = reactions.is_some();
        *promise_state = PromiseState::Rejected {
            promise_result: reason.unbind(),
            is_handled,
        };

        // 7. If promise.[[PromiseIsHandled]] is false, perform HostPromiseRejectionTracker(promise, "reject").
        if !is_handled {
            agent.host_hooks.promise_rejection_tracker(
                agent,
                self.promise,
                PromiseRejectionTrackerOperation::Reject,
                gc,
            );
        }

        // 8. Perform TriggerPromiseReactions(reactions, reason)
        if let Some(reactions) = reactions {
            reactions.trigger(agent, reason, gc);
        }
    }

    /// ### [27.2.1.3.2 Promise Resolve Functions](https://tc39.es/ecma262/#sec-promise-resolve-functions)
    ///
    /// Resolve the associated [`Promise`] with a given value. Ignored if the
    /// [`Promise`] is already resolved.
    ///
    /// [`Promise`]: crate::ecmascript::Promise
    pub fn resolve(self, agent: &mut Agent, resolution: Value, mut gc: GcScope) {
        let promise_capability = self.bind(gc.nogc());
        let resolution = resolution.bind(gc.nogc());
        // 1. Let F be the active function object.
        // 2. Assert: F has a [[Promise]] internal slot whose value is an Object.
        // 3. Let promise be F.[[Promise]].
        // 4. Let alreadyResolved be F.[[AlreadyResolved]].
        // 5. If alreadyResolved.[[Value]] is true, return undefined.
        if promise_capability.is_already_resolved(agent) {
            return;
        }
        let PromiseCapability {
            promise,
            times_resolved,
        } = promise_capability;
        let promise = promise.bind(gc.nogc());
        // 6. Set alreadyResolved.[[Value]] to true.
        promise.set_already_resolved(agent);

        // 7. If SameValue(resolution, promise) is true, then
        if resolution == promise.into() {
            // a. Let selfResolutionError be a newly created TypeError object.
            // b. Perform RejectPromise(promise, selfResolutionError).
            let exception = agent
                .create_exception_with_static_message(
                    ExceptionType::TypeError,
                    "Tried to resolve a promise with itself.",
                    gc.nogc(),
                )
                .unbind();
            promise_capability.internal_reject(agent, exception, gc.nogc());
            // c. Return undefined.
            return;
        }

        // 8. If resolution is not an Object, then
        let Ok(resolution) = Object::try_from(resolution) else {
            // a. Perform FulfillPromise(promise, resolution).
            promise_capability.internal_fulfill(agent, resolution, gc.nogc());
            // b. Return undefined.
            return;
        };

        let promise = promise.scope(agent, gc.nogc());
        let scoped_resolution = resolution.scope(agent, gc.nogc());
        // 9. Let then be Completion(Get(resolution, "then")).
        let then_action = match get(
            agent,
            resolution.unbind(),
            BUILTIN_STRING_MEMORY.then.into(),
            gc.reborrow(),
        ) {
            // 11. Let thenAction be then.[[Value]].
            Ok(then_action) => then_action.unbind().bind(gc.nogc()),
            // 10. If then is an abrupt completion, then
            Err(err) => {
                // a. Perform RejectPromise(promise, then.[[Value]]).
                PromiseCapability {
                    promise: promise.get(agent),
                    times_resolved,
                }
                .internal_reject(agent, err.value().unbind(), gc.nogc());
                // b. Return undefined.
                return;
            }
        };

        let resolution = scoped_resolution.get(agent).bind(gc.nogc());
        // 12. If IsCallable(thenAction) is false, then
        let Some(then_action) = is_callable(agent, then_action, gc.nogc()) else {
            // a. Perform FulfillPromise(promise, resolution).
            PromiseCapability {
                promise: promise.get(agent),
                times_resolved,
            }
            .internal_fulfill(agent, resolution.unbind().into(), gc.nogc());
            // b. Return undefined.
            return;
        };
        // SAFETY: Promise is not shared.
        let promise = unsafe { promise.take(agent) }.bind(gc.nogc());

        // 13. Let thenJobCallback be HostMakeJobCallback(thenAction).
        // TODO: Add the HostMakeJobCallback host hook. Leaving it for later, since in
        // implementations other than browsers, [[HostDefine]] must be EMPTY.
        // 14. Let job be NewPromiseResolveThenableJob(promise, resolution, thenJobCallback).
        let job = new_promise_resolve_thenable_job(
            agent,
            promise.unbind(),
            resolution.unbind(),
            then_action.unbind(),
            gc.into_nogc(),
        );
        // 15. Perform HostEnqueuePromiseJob(job.[[Job]], job.[[Realm]]).
        agent.host_hooks.enqueue_promise_job(job);
        // 16. Return undefined.
    }

    /// ### [27.2.1.3.2 Promise Resolve Functions](https://tc39.es/ecma262/#sec-promise-resolve-functions)
    ///
    /// Try resolve the associated [`Promise`] with a given value. Fails, and
    /// leaves the [`Promise`] unresolved, if resolving would require calling
    /// into user-code. Ignored if the [`Promise`] is already resolved.
    ///
    /// [`Promise`]: crate::ecmascript::Promise
    pub fn try_resolve<'gc>(
        &self,
        agent: &mut Agent,
        resolution: Value,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, ()> {
        // 1. Let F be the active function object.
        // 2. Assert: F has a [[Promise]] internal slot whose value is an Object.
        // 3. Let promise be F.[[Promise]].
        // 4. Let alreadyResolved be F.[[AlreadyResolved]].
        // 5. If alreadyResolved.[[Value]] is true, return undefined.
        if self.is_already_resolved(agent) {
            return TryResult::Continue(());
        }

        // 7. If SameValue(resolution, promise) is true, then
        if resolution == self.promise.into() {
            // a. Let selfResolutionError be a newly created TypeError object.
            // b. Perform RejectPromise(promise, selfResolutionError).
            let exception = agent
                .create_exception_with_static_message(
                    ExceptionType::TypeError,
                    "Tried to resolve a promise with itself.",
                    gc,
                )
                .unbind();
            self.internal_reject(agent, exception, gc);
            // c. Return undefined.
            return TryResult::Continue(());
        }

        // 8. If resolution is not an Object, then
        let Ok(resolution) = Object::try_from(resolution) else {
            // a. Perform FulfillPromise(promise, resolution).
            self.internal_fulfill(agent, resolution, gc);
            // b. Return undefined.
            return TryResult::Continue(());
        };

        // 9. Let then be Completion(Get(resolution, "then")).
        let then_action = match try_get(
            agent,
            resolution,
            BUILTIN_STRING_MEMORY.then.into(),
            None,
            gc,
        ) {
            // 11. Let thenAction be then.[[Value]].
            ControlFlow::Continue(TryGetResult::Unset) => Value::Undefined,
            ControlFlow::Continue(TryGetResult::Value(v)) => v,
            // 10. If then is an abrupt completion, then
            ControlFlow::Break(TryError::Err(err)) => {
                // a. Perform RejectPromise(promise, then.[[Value]]).
                self.internal_reject(agent, err.value(), gc);
                // b. Return undefined.
                return TryResult::Continue(());
            }
            // NOTE: The promise is still unresolved at this point, so the
            // caller can use resolve instead.
            _ => return TryError::GcError.into(),
        };

        // 6. Set alreadyResolved.[[Value]] to true.
        self.promise.set_already_resolved(agent);

        // 12. If IsCallable(thenAction) is false, then
        let Some(then_action) = is_callable(agent, then_action, gc) else {
            // a. Perform FulfillPromise(promise, resolution).
            self.internal_fulfill(agent, resolution.into(), gc);
            // b. Return undefined.
            return TryResult::Continue(());
        };

        // 13. Let thenJobCallback be HostMakeJobCallback(thenAction).
        // TODO: Add the HostMakeJobCallback host hook. Leaving it for later, since in
        // implementations other than browsers, [[HostDefine]] must be EMPTY.
        // 14. Let job be NewPromiseResolveThenableJob(promise, resolution, thenJobCallback).
        let job =
            new_promise_resolve_thenable_job(agent, self.promise, resolution, then_action, gc);
        // 15. Perform HostEnqueuePromiseJob(job.[[Job]], job.[[Realm]]).
        agent.host_hooks.enqueue_promise_job(job);
        // 16. Return undefined.
        TryResult::Continue(())
    }

    /// ### [27.2.1.3.1 Promise Reject Functions](https://tc39.es/ecma262/#sec-promise-reject-functions)
    ///
    /// Reject the associated [`Promise`] with a given value. Ignored if the
    /// [`Promise`] is already resolved.
    ///
    /// [`Promise`]: crate::ecmascript::Promise
    pub fn reject(&self, agent: &mut Agent, reason: Value, gc: NoGcScope) {
        // 1. Let F be the active function object.
        // 2. Assert: F has a [[Promise]] internal slot whose value is an Object.
        // 3. Let promise be F.[[Promise]].
        // 4. Let alreadyResolved be F.[[AlreadyResolved]].
        // 5. If alreadyResolved.[[Value]] is true, return undefined.
        if self.is_already_resolved(agent) {
            return;
        }

        let promise = self.promise();

        // 7. Perform RejectPromise(promise, reason).
        self.internal_reject(agent, reason, gc);

        // 6. Set alreadyResolved.[[Value]] to true.
        debug_assert!(matches!(
            promise.get(agent).promise_state,
            PromiseState::Rejected { .. }
        ));
    }
}

bindable_handle!(PromiseCapability);

impl HeapMarkAndSweep for PromiseCapability<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            promise,
            times_resolved: _,
        } = self;
        promise.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            promise,
            times_resolved: _,
        } = self;
        promise.sweep_values(compactions);
    }
}

/// Whether a constructor is the current realm's %Promise%. Calling that with an
/// executor function of ours runs no script and makes an ordinary promise.
pub(crate) fn is_intrinsic_promise_constructor(agent: &Agent, c: Object) -> bool {
    c == Object::from(agent.current_realm_record().intrinsics().promise())
}

/// The general form of a promise capability: any object that is usable as a
/// promise, together with the two functions that its constructor gave us to
/// resolve or reject it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PromiseCapabilityRecord<'a> {
    /// \[\[Promise\]\]
    pub(crate) promise: Object<'a>,
    /// \[\[Resolve\]\]
    pub(crate) resolve: Function<'a>,
    /// \[\[Reject\]\]
    pub(crate) reject: Function<'a>,
}
bindable_handle!(PromiseCapabilityRecord);

/// A [`PromiseCapabilityRecord`] that stays alive while script runs.
pub(crate) struct ScopedPromiseCapabilityRecord<'scope> {
    pub(crate) promise: Scoped<'scope, Object<'static>>,
    pub(crate) resolve: Scoped<'scope, Function<'static>>,
    pub(crate) reject: Scoped<'scope, Function<'static>>,
}

impl ScopedPromiseCapabilityRecord<'_> {
    pub(crate) fn get<'a>(
        &self,
        agent: &Agent,
        gc: NoGcScope<'a, '_>,
    ) -> PromiseCapabilityRecord<'a> {
        PromiseCapabilityRecord {
            promise: self.promise.get(agent).bind(gc),
            resolve: self.resolve.get(agent).bind(gc),
            reject: self.reject.get(agent).bind(gc),
        }
    }
}

impl<'a> PromiseCapabilityRecord<'a> {
    /// ### [27.2.1.5 NewPromiseCapability ( C )](https://tc39.es/ecma262/#sec-newpromisecapability)
    ///
    /// The abstract operation NewPromiseCapability takes argument C (an
    /// ECMAScript language value) and returns either a normal completion
    /// containing a PromiseCapability Record or a throw completion. It attempts
    /// to use C as a constructor in the fashion of the built-in Promise
    /// constructor to create a promise and extract its resolve and reject
    /// functions.
    pub(crate) fn new(agent: &mut Agent, c: Value, mut gc: GcScope<'a, '_>) -> JsResult<'a, Self> {
        // 1. If IsConstructor(C) is false, throw a TypeError exception.
        let Some(c) = is_constructor(agent, c.bind(gc.nogc())) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Promise constructor is not a constructor",
                gc.into_nogc(),
            ));
        };
        // 2. NOTE: C is assumed to be a constructor function that supports the
        //    parameter conventions of the Promise constructor.
        if is_intrinsic_promise_constructor(agent, c.into()) {
            let gc = gc.into_nogc();
            let promise_capability = PromiseCapability::new(agent, gc);
            let (resolve, reject) = promise_capability.create_resolving_functions(agent, gc);
            return Ok(Self {
                promise: promise_capability.promise.into(),
                resolve: resolve.into(),
                reject: reject.into(),
            });
        }
        // 3. Let resolvingFunctions be the Record {
        //    [[Resolve]]: undefined, [[Reject]]: undefined }.
        let resolving_functions =
            Array::from_slice(agent, &[Value::Undefined, Value::Undefined], gc.nogc());
        // 4. Let executorClosure be a new Abstract Closure with parameters
        //    (resolve, reject) that captures resolvingFunctions and performs
        //    the following steps when called: ...
        // 5. Let executor be CreateBuiltinFunction(executorClosure, 2, "", « »).
        let executor = create_builtin_function_with_captures(
            agent,
            Behaviour::Regular(promise_capability_executor),
            BuiltinFunctionArgs::new(2, ""),
            &[resolving_functions.unbind().into()],
            gc.nogc(),
        );
        let scoped_resolving_functions = resolving_functions.scope(agent, gc.nogc());
        // 6. Let promise be ? Construct(C, « executor »).
        let promise = construct(
            agent,
            c.unbind(),
            Some(ArgumentsList::from_mut_value(&mut executor.unbind().into())),
            None,
            gc.reborrow(),
        )
        .unbind()?;
        let gc = gc.into_nogc();
        let promise = promise.bind(gc);
        // SAFETY: not shared.
        let resolving_functions = unsafe { scoped_resolving_functions.take(agent) }.bind(gc);
        let [Some(resolve), Some(reject)] = *resolving_functions.as_slice(agent) else {
            unreachable!()
        };
        // 7. If IsCallable(resolvingFunctions.[[Resolve]]) is false, throw a
        //    TypeError exception.
        // 8. If IsCallable(resolvingFunctions.[[Reject]]) is false, throw a
        //    TypeError exception.
        let (Some(resolve), Some(reject)) = (
            is_callable(agent, resolve, gc),
            is_callable(agent, reject, gc),
        ) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Promise constructor did not call its executor with two functions",
                gc,
            ));
        };
        // 9. Return the PromiseCapability Record {
        //    [[Promise]]: promise, [[Resolve]]: resolvingFunctions.[[Resolve]],
        //    [[Reject]]: resolvingFunctions.[[Reject]] }.
        Ok(Self {
            promise,
            resolve,
            reject,
        })
    }

    pub(crate) fn scope<'scope>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'_, 'scope>,
    ) -> ScopedPromiseCapabilityRecord<'scope> {
        ScopedPromiseCapabilityRecord {
            promise: self.promise.scope(agent, gc),
            resolve: self.resolve.scope(agent, gc),
            reject: self.reject.scope(agent, gc),
        }
    }
}

/// The steps of the executor function of [`PromiseCapabilityRecord::new`].
fn promise_capability_executor<'gc>(
    agent: &mut Agent,
    _this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    let resolve = arguments.get(0).bind(gc);
    let reject = arguments.get(1).bind(gc);
    let Some(Value::Array(resolving_functions)) = active_builtin_capture(agent, 0, gc) else {
        unreachable!()
    };
    let resolving_functions = resolving_functions.as_mut_slice(agent);
    // a. If resolvingFunctions.[[Resolve]] is not undefined, throw a TypeError
    //    exception.
    // b. If resolvingFunctions.[[Reject]] is not undefined, throw a TypeError
    //    exception.
    if resolving_functions
        .iter()
        .any(|function| *function != Some(Value::Undefined))
    {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Promise executor has already been called",
            gc,
        ));
    }
    // c. Set resolvingFunctions.[[Resolve]] to resolve.
    // d. Set resolvingFunctions.[[Reject]] to reject.
    resolving_functions.copy_from_slice(&[Some(resolve.unbind()), Some(reject.unbind())]);
    // e. Return NormalCompletion(undefined).
    Ok(Value::Undefined)
}

impl HeapMarkAndSweep for PromiseCapabilityRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            promise,
            resolve,
            reject,
        } = self;
        promise.mark_values(queues);
        resolve.mark_values(queues);
        reject.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            promise,
            resolve,
            reject,
        } = self;
        promise.sweep_values(compactions);
        resolve.sweep_values(compactions);
        reject.sweep_values(compactions);
    }
}

/// The capability that a promise reaction settles with the result of its
/// handler.
#[derive(Debug, Clone)]
pub(crate) enum ResultCapability<'a> {
    /// The promise comes from %Promise%, and script has not seen its resolving
    /// functions.
    Promise(PromiseCapability<'a>),
    /// Any other constructor made it.
    Constructed(Box<PromiseCapabilityRecord<'a>>),
}
bindable_handle!(ResultCapability);

impl<'a> From<PromiseCapability<'a>> for ResultCapability<'a> {
    fn from(value: PromiseCapability<'a>) -> Self {
        Self::Promise(value)
    }
}

impl<'a> ResultCapability<'a> {
    /// ### [27.2.1.5 NewPromiseCapability ( C )](https://tc39.es/ecma262/#sec-newpromisecapability)
    pub(crate) fn new(agent: &mut Agent, c: Function, gc: GcScope<'a, '_>) -> JsResult<'a, Self> {
        if is_intrinsic_promise_constructor(agent, c.into()) {
            Ok(PromiseCapability::new(agent, gc.into_nogc()).into())
        } else {
            PromiseCapabilityRecord::new(agent, c.into(), gc)
                .map(|capability| Self::Constructed(Box::new(capability)))
        }
    }

    /// \[\[Promise\]\]
    pub(crate) fn promise(&self) -> Object<'a> {
        match self {
            Self::Promise(capability) => capability.promise.into(),
            Self::Constructed(capability) => capability.promise,
        }
    }

    /// ? Call(promiseCapability.\[\[Resolve\]\], undefined, « resolution »).
    pub(crate) fn resolve<'gc>(
        self,
        agent: &mut Agent,
        resolution: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, ()> {
        match self {
            Self::Promise(capability) => {
                capability.resolve(agent, resolution, gc);
                Ok(())
            }
            Self::Constructed(capability) => call_function(
                agent,
                capability.resolve,
                Value::Undefined,
                Some(ArgumentsList::from_mut_value(&mut resolution.unbind())),
                gc,
            )
            .map(|_| ()),
        }
    }

    /// ? Call(promiseCapability.\[\[Reject\]\], undefined, « reason »).
    pub(crate) fn reject<'gc>(
        self,
        agent: &mut Agent,
        reason: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, ()> {
        match self {
            Self::Promise(capability) => {
                capability.reject(agent, reason, gc.into_nogc());
                Ok(())
            }
            Self::Constructed(capability) => call_function(
                agent,
                capability.reject,
                Value::Undefined,
                Some(ArgumentsList::from_mut_value(&mut reason.unbind())),
                gc,
            )
            .map(|_| ()),
        }
    }
}

impl HeapMarkAndSweep for ResultCapability<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::Promise(capability) => capability.mark_values(queues),
            Self::Constructed(capability) => capability.mark_values(queues),
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::Promise(capability) => capability.sweep_values(compactions),
            Self::Constructed(capability) => capability.sweep_values(compactions),
        }
    }
}

/// ### [27.2.1.1.1 IfAbruptRejectPromise ( value, capability )](https://tc39.es/ecma262/#sec-ifabruptrejectpromise)
///
/// IfAbruptRejectPromise is a shorthand for a sequence of algorithm steps that
/// use a PromiseCapability Record. An algorithm step of the form:
///
/// ```text
/// 1. IfAbruptRejectPromise(value, capability).
/// ```
///
/// means the same thing as:
/// ```text
/// 1. Assert: value is a Completion Record.
/// 2. If value is an abrupt completion, then
///     a. Perform ? Call(capability.[[Reject]], undefined, « value.[[Value]] »).
///     b. Return capability.[[Promise]].
/// 3. Else,
///     a. Set value to ! value.
/// ```
#[inline(always)]
pub(crate) fn if_abrupt_reject_promise<'gc, T: 'gc>(
    agent: &mut Agent,
    value: JsResult<T>,
    capability: PromiseCapability,
    gc: NoGcScope<'gc, '_>,
) -> Result<T, Promise<'gc>> {
    value.map_err(|err| {
        let promise = capability.promise().bind(gc);
        capability.reject(agent, err.value(), gc);

        // Note: We return an error here so that caller gets to call this
        // function with the ? operator
        promise
    })
}

macro_rules! if_abrupt_reject_promise_m {
    ($agent:ident, $value:ident, $capability:ident, $gc:ident) => {
        // 1. Assert: value is a Completion Record.
        match $value.unbind().bind($gc.nogc()) {
            // 2. If value is an abrupt completion, then
            Err(err) => {
                // a. Perform ? Call(capability.[[Reject]], undefined, « value.[[Value]] »).
                $capability.reject($agent, err.value().unbind(), $gc.nogc());
                // b. Return capability.[[Promise]].
                return $capability.promise.unbind().bind($gc.into_nogc()).into();
            }
            // 3. Else,
            Ok(value) => {
                // a. Set value to ! value.
                value.unbind().bind($gc.nogc())
            }
        }
    };
}

pub(crate) use if_abrupt_reject_promise_m;
