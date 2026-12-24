// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, JsResult, Promise,
        PromiseCapability, PromiseReactionHandler, PropertyKey, Realm, String, Value,
        builders::OrdinaryObjectBuilder, call_function, get_method, inner_promise_then,
    },
    engine::{Bindable, GcScope, Scopable},
    heap::WellKnownSymbols,
};

pub(crate) struct AsyncIteratorPrototype;

struct AsyncIteratorPrototypeAsyncDispose;
impl Builtin for AsyncIteratorPrototypeAsyncDispose {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY._Symbol_asyncDispose_;
    const KEY: Option<PropertyKey<'static>> =
        Some(WellKnownSymbols::AsyncDispose.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncIteratorPrototype::async_dispose);
}

struct AsyncIteratorPrototypeIterator;
impl Builtin for AsyncIteratorPrototypeIterator {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY._Symbol_asyncIterator_;
    const KEY: Option<PropertyKey<'static>> =
        Some(WellKnownSymbols::AsyncIterator.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncIteratorPrototype::iterator);
}

impl AsyncIteratorPrototype {
    /// ### [27.1.4.1 %AsyncIteratorPrototype% \[ %Symbol.asyncDispose% \] ( )](https://tc39.es/ecma262/#sec-%asynciteratorprototype%-%symbol.asyncdispose%)
    fn async_dispose<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 2. Let promiseCapability be ! NewPromiseCapability(%Promise%).
        let promise = PromiseCapability::new(agent, gc.nogc())
            .promise()
            .scope(agent, gc.nogc());
        // 3. Let return be Completion(GetMethod(obj, "return")).
        // 6.a. Let result be Completion(Call(return, obj, « »)).
        // 6.c. Let resultWrapper be Completion(PromiseResolve(%Promise%, result)).
        let result_wrapper = call_return(agent, this_value, gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        // SAFETY: promise is not shared.
        let promise = unsafe { promise.take(agent) }.bind(gc.nogc());
        let promise_capability = PromiseCapability::from_promise(promise, true);
        match result_wrapper {
            // 4. IfAbruptRejectPromise(return, promiseCapability).
            // 6.b. IfAbruptRejectPromise(result, promiseCapability).
            // 6.d. IfAbruptRejectPromise(resultWrapper, promiseCapability).
            Err(error) => promise_capability.reject(agent, error.value(), gc.nogc()),
            // 5. If return is undefined, then
            // a. Perform ! Call(promiseCapability.[[Resolve]], undefined, « undefined »).
            Ok(None) => {
                promise_capability.internal_fulfill(agent, Value::Undefined, gc.nogc());
            }
            // e. Let unwrap be a new Abstract Closure with no parameters that captures nothing and performs the following steps when called:
            // i. Return undefined.
            // f. Let onFulfilled be CreateBuiltinFunction(unwrap, 1, "", « »).
            // g. Perform PerformPromiseThen(resultWrapper, onFulfilled, undefined, promiseCapability).
            Ok(Some(result_wrapper)) => inner_promise_then(
                agent,
                result_wrapper,
                PromiseReactionHandler::ReturnUndefined,
                PromiseReactionHandler::Empty,
                Some(promise_capability.into()),
                gc.nogc(),
            ),
        }
        // 7. Return promiseCapability.[[Promise]].
        Ok(promise.unbind().bind(gc.into_nogc()).into())
    }

    fn iterator<'gc>(
        _agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        _gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        Ok(this_value.unbind())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.async_iterator_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(2)
            .with_prototype(object_prototype)
            .with_builtin_function_property::<AsyncIteratorPrototypeAsyncDispose>()
            .with_builtin_function_property::<AsyncIteratorPrototypeIterator>()
            .build();
    }
}

/// Steps 3 to 6.c of %AsyncIteratorPrototype% \[ %Symbol.asyncDispose% \].
fn call_return<'gc>(
    agent: &mut Agent,
    obj: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Promise<'gc>>> {
    let scoped_obj = obj.scope(agent, gc.nogc());
    // 3. Let return be Completion(GetMethod(obj, "return")).
    let r#return = get_method(
        agent,
        obj,
        BUILTIN_STRING_MEMORY.r#return.into(),
        gc.reborrow(),
    )
    .unbind()?
    .bind(gc.nogc());
    let Some(r#return) = r#return else {
        return Ok(None);
    };
    // 6.a. Let result be Completion(Call(return, obj, « »)).
    // SAFETY: scoped_obj is not shared.
    let obj = unsafe { scoped_obj.take(agent) };
    let result = call_function(agent, r#return.unbind(), obj, None, gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    // 6.c. Let resultWrapper be Completion(PromiseResolve(%Promise%, result)).
    Promise::resolve(agent, result.unbind(), gc).map(Some)
}
