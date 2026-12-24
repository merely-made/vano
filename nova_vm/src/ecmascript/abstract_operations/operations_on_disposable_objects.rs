// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [7.5 Operations on Disposable Objects](https://tc39.es/ecma262/#sec-operations-on-disposable-objects)

use crate::{
    ecmascript::{
        Agent, ArgumentsList, DisposableStack, ExceptionType, Function, JsError, JsResult, Object,
        Promise, PromiseReactionHandler, Value, call_function, get_object_method,
        inner_promise_then,
    },
    engine::{Bindable, GcScope, Scopable, Scoped, bindable_handle},
    heap::{CompactionLists, HeapMarkAndSweep, WellKnownSymbols, WorkQueues},
};

/// ### [7.5.1 DisposableResource Records](https://tc39.es/ecma262/#sec-disposableresource-records)
///
/// A DisposableResource Record is a Record value used to encapsulate a
/// disposable object along with the method used to dispose the object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DisposableResource<'a> {
    /// ### \[\[ResourceValue]]
    value: Value<'a>,
    /// ### \[\[Kind]]
    kind: DisposeKind,
    /// ### \[\[DisposeMethod]]
    method: DisposeMethod<'a>,
}
bindable_handle!(DisposableResource);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisposeKind {
    Sync,
    Async,
}

#[derive(Debug, Clone, Copy)]
enum DisposeMethod<'a> {
    /// The value of an `await using` declaration was undefined or null.
    None,
    Method(Function<'a>),
    /// The `%Symbol.dispose%` method of an object that has no
    /// `%Symbol.asyncDispose%` method.
    SyncForAsync(Function<'a>),
    /// A function that was given to `adopt` together with the value.
    Adopted(Function<'a>),
}
bindable_handle!(DisposeMethod);

impl<'a> DisposableResource<'a> {
    /// Resource of the `defer` methods.
    pub(crate) fn deferred(on_dispose: Function<'a>, kind: DisposeKind) -> Self {
        Self {
            value: Value::Undefined,
            kind,
            method: DisposeMethod::Method(on_dispose),
        }
    }

    /// Resource of the `adopt` methods.
    pub(crate) fn adopted(value: Value<'a>, on_dispose: Function<'a>, kind: DisposeKind) -> Self {
        Self {
            value,
            kind,
            method: DisposeMethod::Adopted(on_dispose),
        }
    }
}

/// ### [7.5.2 AddDisposableResource ( disposableResourceStack, value, kind \[ , method \] )](https://tc39.es/ecma262/#sec-adddisposableresource)
///
/// NOTE: This is the operation without a method. See
/// [`DisposableResource::deferred`] and [`DisposableResource::adopted`] for
/// the callers that have one.
pub(crate) fn add_disposable_resource<'gc>(
    agent: &mut Agent,
    stack: DisposableStack,
    value: Value,
    kind: DisposeKind,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    let stack = stack.bind(gc.nogc());
    let value = value.bind(gc.nogc());
    // 2. Else if value is either undefined or null, then
    if value.is_undefined() || value.is_null() {
        // a. If kind is sync-dispose, return unused.
        // b. NOTE: When value is either undefined or null and kind is
        //    async-dispose, we record that the resource was evaluated to
        //    ensure we will still perform an Await when resources are later
        //    disposed.
        if kind == DisposeKind::Async {
            // c. Let resource be the DisposableResource Record { [[ResourceValue]]: undefined, [[Kind]]: async-dispose, [[DisposeMethod]]: undefined }.
            stack.push(
                agent,
                DisposableResource {
                    value: Value::Undefined,
                    kind,
                    method: DisposeMethod::None,
                },
            );
        }
        return Ok(());
    }
    // 3. Else,
    let stack = stack.scope(agent, gc.nogc());
    let scoped_value = value.scope(agent, gc.nogc());
    // a. Set method to ? GetDisposeMethod(value, kind).
    let method = get_dispose_method(agent, value.unbind(), kind, gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    // SAFETY: neither is shared.
    let (stack, value) = unsafe {
        (
            stack.take(agent).bind(gc.nogc()),
            scoped_value.take(agent).bind(gc.nogc()),
        )
    };
    // b. If method is undefined, throw a TypeError exception.
    if matches!(method, DisposeMethod::None) {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            match kind {
                DisposeKind::Sync => "Resource has no [Symbol.dispose] method",
                DisposeKind::Async => {
                    "Resource has neither an [Symbol.asyncDispose] nor a [Symbol.dispose] method"
                }
            },
            gc.into_nogc(),
        ));
    }
    // c. Let resource be the DisposableResource Record { [[ResourceValue]]: value, [[Kind]]: kind, [[DisposeMethod]]: method }.
    // 4. Append resource to disposableResourceStack.
    stack.push(
        agent,
        DisposableResource {
            value,
            kind,
            method,
        },
    );
    // 5. Return unused.
    Ok(())
}

/// ### [7.5.3 GetDisposeMethod ( value, kind )](https://tc39.es/ecma262/#sec-getdisposemethod)
fn get_dispose_method<'gc>(
    agent: &mut Agent,
    value: Value,
    kind: DisposeKind,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, DisposeMethod<'gc>> {
    // 1. If value is not an Object, throw a TypeError exception.
    let Ok(value) = Object::try_from(value.bind(gc.nogc())) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Resource must be an object, null or undefined",
            gc.into_nogc(),
        ));
    };
    // 2. If kind is sync-dispose, return ? GetMethod(value, %Symbol.dispose%).
    if kind == DisposeKind::Sync {
        return Ok(
            match get_object_method(agent, value.unbind(), WellKnownSymbols::Dispose.into(), gc)? {
                Some(method) => DisposeMethod::Method(method),
                None => DisposeMethod::None,
            },
        );
    }
    let scoped_value = value.scope(agent, gc.nogc());
    // 4. Let asyncMethod be ? GetMethod(value, %Symbol.asyncDispose%).
    let async_method = get_object_method(
        agent,
        value.unbind(),
        WellKnownSymbols::AsyncDispose.into(),
        gc.reborrow(),
    )
    .unbind()?
    .bind(gc.nogc());
    // 5. If asyncMethod is not undefined, return asyncMethod.
    if let Some(async_method) = async_method {
        return Ok(DisposeMethod::Method(
            async_method.unbind().bind(gc.into_nogc()),
        ));
    }
    // 6. Let syncMethod be ? GetMethod(value, %Symbol.dispose%).
    // SAFETY: scoped_value is not shared.
    let value = unsafe { scoped_value.take(agent) };
    // 7. If syncMethod is undefined, return undefined.
    // 8. Let closure be a new Abstract Closure with no parameters that captures syncMethod and performs the following steps when called:
    // 10. Return CreateBuiltinFunction(closure, 0, "", « »).
    Ok(
        match get_object_method(agent, value, WellKnownSymbols::Dispose.into(), gc)? {
            Some(method) => DisposeMethod::SyncForAsync(method),
            None => DisposeMethod::None,
        },
    )
}

/// ### [7.5.4 DisposeResources ( disposableResourceStack, completion )](https://tc39.es/ecma262/#sec-disposeresources)
///
/// Runs the operation up to its next Await and returns the value that it waits
/// for. The caller reports a rejection with [`DisposableStack::add_error`] and
/// calls this function again. Returns None once all resources are disposed.
pub(crate) fn dispose_resources<'gc>(
    agent: &mut Agent,
    stack: &Scoped<DisposableStack<'static>>,
    mut gc: GcScope<'gc, '_>,
) -> Option<Value<'gc>> {
    // 4. For each element resource of disposableResourceStack, in reverse List order, do
    while let Some(resource) = stack.get(agent).last(agent) {
        // d. If kind is sync-dispose, needsAwait is true, and hasAwaited is false, then
        if resource.kind == DisposeKind::Sync && stack.get(agent).take_needed_await(agent) {
            // i. Perform ! Await(undefined).
            // ii. Set needsAwait to false.
            return Some(Value::Undefined);
        }
        // a. Let value be resource.[[ResourceValue]].
        // b. Let kind be resource.[[Kind]].
        // c. Let method be resource.[[DisposeMethod]].
        let DisposableResource {
            value,
            kind,
            method,
        } = resource;
        stack.get(agent).pop(agent);
        let result = match method {
            // e. If method is not undefined, then
            // i. Let result be Completion(Call(method, value)).
            DisposeMethod::Method(method) => {
                call_function(agent, method, value, None, gc.reborrow())
            }
            DisposeMethod::Adopted(on_dispose) => call_function(
                agent,
                on_dispose,
                Value::Undefined,
                Some(ArgumentsList::from_mut_slice(&mut [value])),
                gc.reborrow(),
            ),
            DisposeMethod::SyncForAsync(sync_method) => {
                call_sync_for_async(agent, sync_method, value, gc.reborrow())
            }
            // f. Else,
            DisposeMethod::None => {
                // ii. Set needsAwait to true.
                stack.get(agent).set_needs_await(agent);
                continue;
            }
        }
        .unbind()
        .bind(gc.nogc());
        match result {
            // ii. If result is a normal completion and kind is async-dispose, then
            Ok(result) if kind == DisposeKind::Async => {
                // 1. Set result to Completion(Await(result.[[Value]])).
                // 2. Set hasAwaited to true.
                stack.get(agent).set_has_awaited(agent);
                return Some(result.unbind());
            }
            Ok(_) => {}
            // iii. If result is a throw completion, then
            Err(error) => stack.get(agent).add_error(agent, error, gc.nogc()),
        }
    }
    // 5. If needsAwait is true and hasAwaited is false, then
    // a. Perform ! Await(undefined).
    stack
        .get(agent)
        .take_needed_await(agent)
        .then_some(Value::Undefined)
}

/// Closure of step 8 of GetDisposeMethod. It ensures that a Promise returned
/// from a synchronous `%Symbol.dispose%` method will not be awaited and that a
/// synchronous exception will be translated to a rejected Promise.
fn call_sync_for_async<'gc>(
    agent: &mut Agent,
    sync_method: Function,
    obj: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    // c. Let result be Completion(Call(syncMethod, obj)).
    let result = call_function(agent, sync_method, obj, None, gc.reborrow())
        .unbind()
        .bind(gc.nogc());
    Ok(match result {
        // d. IfAbruptRejectPromise(result, promiseCapability).
        Err(error) => {
            let error = error.value().unbind();
            Promise::new_rejected(agent, error, gc.into_nogc()).into()
        }
        // e. Perform ! Call(promiseCapability.[[Resolve]], undefined, « undefined »).
        // NOTE: An Await of undefined takes as long as one of a promise that
        // is fulfilled with undefined.
        Ok(_) => Value::Undefined,
    })
}

/// Runs the steps of AsyncDisposableStack.prototype.disposeAsync up to its next
/// Await, or settles its promise.
pub(crate) fn continue_async_disposal(agent: &mut Agent, stack: DisposableStack, mut gc: GcScope) {
    let stack = stack.scope(agent, gc.nogc());
    while let Some(value) = dispose_resources(agent, &stack, gc.reborrow())
        .unbind()
        .bind(gc.nogc())
    {
        // Await ( value ):
        // 2. Let promise be ? PromiseResolve(%Promise%, value).
        match Promise::resolve(agent, value.unbind(), gc.reborrow())
            .unbind()
            .bind(gc.nogc())
        {
            Ok(promise) => {
                let handler = PromiseReactionHandler::AsyncDisposal(stack.get(agent));
                inner_promise_then(agent, promise, handler, handler, None, gc.nogc());
                return;
            }
            Err(error) => stack.get(agent).add_error(agent, error, gc.nogc()),
        }
    }
    let stack = stack.get(agent).bind(gc.nogc());
    let capability = stack.take_capability(agent, gc.nogc());
    match stack.end_disposal(agent, gc.nogc()) {
        Ok(value) => {
            let value = value.unwrap_or(Value::Undefined).unbind();
            capability.unbind().resolve(agent, value, gc);
        }
        Err(error) => capability.reject(agent, error.value(), gc.nogc()),
    }
}

/// Continues disposeAsync after an Await has been rejected.
pub(crate) fn async_disposal_rejected(
    agent: &mut Agent,
    stack: DisposableStack,
    error: JsError,
    gc: GcScope,
) {
    stack.add_error(agent, error, gc.nogc());
    continue_async_disposal(agent, stack.unbind(), gc);
}

impl HeapMarkAndSweep for DisposableResource<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            value,
            kind: _,
            method,
        } = self;
        value.mark_values(queues);
        method.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            value,
            kind: _,
            method,
        } = self;
        value.sweep_values(compactions);
        method.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for DisposeMethod<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::None => {}
            Self::Method(function) | Self::SyncForAsync(function) | Self::Adopted(function) => {
                function.mark_values(queues)
            }
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::None => {}
            Self::Method(function) | Self::SyncForAsync(function) | Self::Adopted(function) => {
                function.sweep_values(compactions)
            }
        }
    }
}
