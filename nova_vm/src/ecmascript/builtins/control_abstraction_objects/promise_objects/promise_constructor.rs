// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinIntrinsicConstructor, ExceptionType, Function, IteratorRecord, JsResult, Object,
        OrdinaryObject, Promise, PromiseCapability, PromiseCapabilityRecord, PromiseGroup,
        PromiseGroupType, PropertyKey, ProtoIntrinsics, Realm, RegularFn,
        ScopedPromiseCapabilityRecord, String, Value, builders::BuiltinFunctionBuilder, call,
        call_function, get, get_iterator, invoke, is_callable, is_intrinsic_promise_constructor,
        iterator_close_with_error, iterator_step_value, ordinary_create_from_constructor,
    },
    engine::{Bindable, GcScope, Scopable, Scoped},
    heap::{ArenaAccess, IntrinsicConstructorIndexes, ObjectEntry, WellKnownSymbols},
};

pub(crate) struct PromiseConstructor;
impl Builtin for PromiseConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.Promise;

    const LENGTH: u8 = 1;

    const BEHAVIOUR: Behaviour = Behaviour::Constructor(Self::constructor);
}
impl BuiltinIntrinsicConstructor for PromiseConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::Promise;
}
struct PromiseAll;
impl Builtin for PromiseAll {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::all);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.all;
}
struct PromiseAllSettled;
impl Builtin for PromiseAllSettled {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::all_settled);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.allSettled;
}
struct PromiseAny;
impl Builtin for PromiseAny {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::any);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.any;
}
struct PromiseRace;
impl Builtin for PromiseRace {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::race);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.race;
}
struct PromiseReject;
impl Builtin for PromiseReject {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::reject);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.reject;
}
struct PromiseResolve;
impl Builtin for PromiseResolve {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::resolve);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.resolve;
}
struct PromiseTry;
impl Builtin for PromiseTry {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::r#try);
    const LENGTH: u8 = 1;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#try;
}
struct PromiseWithResolvers;
impl Builtin for PromiseWithResolvers {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::with_resolvers);
    const LENGTH: u8 = 0;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.withResolvers;
}
struct PromiseGetSpecies;
impl Builtin for PromiseGetSpecies {
    const BEHAVIOUR: Behaviour = Behaviour::Regular(PromiseConstructor::get_species);
    const LENGTH: u8 = 0;
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.get__Symbol_species_;
    const KEY: Option<PropertyKey<'static>> = Some(WellKnownSymbols::Species.to_property_key());
}
impl BuiltinGetter for PromiseGetSpecies {}

impl PromiseConstructor {
    /// ### [27.2.3.1 Promise ( executor )](https://tc39.es/ecma262/#sec-promise-executor)
    fn constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        args: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let executor = args.get(0).bind(gc.nogc());

        // 1. If NewTarget is undefined, throw a TypeError exception.
        let Some(new_target) = new_target else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Promise Constructor requires 'new'",
                gc.into_nogc(),
            ));
        };
        let new_target = new_target.unbind().bind(gc.nogc());

        // 2. If IsCallable(executor) is false, throw a TypeError exception.
        let Some(executor) = is_callable(agent, executor, gc.nogc()) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Not a callable value",
                gc.into_nogc(),
            ));
        };
        let executor = executor.unbind().scope(agent, gc.nogc());

        // 3. Let promise be ? OrdinaryCreateFromConstructor(NewTarget, "%Promise.prototype%", « [[PromiseState]], [[PromiseResult]], [[PromiseFulfillReactions]], [[PromiseRejectReactions]], [[PromiseIsHandled]] »).
        // 4. Set promise.[[PromiseState]] to pending.
        // 5. Set promise.[[PromiseFulfillReactions]] to a new empty List.
        // 6. Set promise.[[PromiseRejectReactions]] to a new empty List.
        // 7. Set promise.[[PromiseIsHandled]] to false.
        let Object::Promise(promise) = ordinary_create_from_constructor(
            agent,
            Function::from_new_target(new_target.unbind()),
            ProtoIntrinsics::Promise,
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc()) else {
            unreachable!()
        };
        let promise = promise.unbind().bind(gc.nogc());
        let scoped_promise = promise.scope(agent, gc.nogc());

        // 8. Let resolvingFunctions be CreateResolvingFunctions(promise).
        let (resolve_function, reject_function) = PromiseCapability::from_promise(promise, true)
            .create_resolving_functions(agent, gc.nogc());

        // 9. Let completion be Completion(Call(executor, undefined, « resolvingFunctions.[[Resolve]], resolvingFunctions.[[Reject]] »)).
        // 10. If completion is an abrupt completion, then
        if let Err(err) = call_function(
            agent,
            executor.get(agent),
            Value::Undefined,
            Some(ArgumentsList::from_mut_slice(&mut [
                resolve_function.unbind().into(),
                reject_function.unbind().into(),
            ])),
            gc.reborrow(),
        ) {
            // a. Perform ? Call(resolvingFunctions.[[Reject]], undefined, « completion.[[Value]] »).
            let promise_capability =
                PromiseCapability::from_promise(scoped_promise.get(agent), true);
            promise_capability.reject(agent, err.value().unbind(), gc.nogc());
        }

        // 11. Return promise.
        Ok(scoped_promise.get(agent).into())
    }

    /// ### [27.2.4.1 Promise.all ( iterable )](https://tc39.es/ecma262/#sec-promise.all)
    ///
    /// > NOTE: This function requires its **this** value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor.
    fn all<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        promise_combinator(
            agent,
            this_value,
            arguments.get(0),
            Some(PromiseGroupType::All),
            gc,
        )
    }

    /// ### [27.2.4.2 Promise.allSettled ( iterable )](https://tc39.es/ecma262/#sec-promise.allsettled)
    ///
    /// > NOTE: This function requires its this value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor.
    fn all_settled<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        promise_combinator(
            agent,
            this_value,
            arguments.get(0),
            Some(PromiseGroupType::AllSettled),
            gc,
        )
    }

    /// ### [27.2.4.3 Promise.any ( iterable )](https://tc39.es/ecma262/#sec-promise.any)
    ///
    /// > NOTE: This function requires its this value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor.
    fn any<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        promise_combinator(
            agent,
            this_value,
            arguments.get(0),
            Some(PromiseGroupType::Any),
            gc,
        )
    }

    /// ### [27.2.4.5 Promise.race ( iterable )](https://tc39.es/ecma262/#sec-promise.race)
    ///
    /// > NOTE 1: If the iterable argument yields no values or if none of the
    /// > promises yielded by iterable ever settle, then the pending promise
    /// > returned by this method will never be settled.
    ///
    /// > NOTE 2: This function expects its this value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor. It also expects that its this value provides a resolve
    /// > method.
    fn race<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        promise_combinator(agent, this_value, arguments.get(0), None, gc)
    }

    /// ### [27.2.4.6 Promise.reject ( r )](https://tc39.es/ecma262/#sec-promise.reject)
    ///
    /// > NOTE: This function expects its this value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor.
    fn reject<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let C be the this value.
        promise_reject(agent, this_value, arguments.get(0), gc).map(Value::from)
    }

    /// ### [27.2.4.7 Promise.resolve ( x )](https://tc39.es/ecma262/#sec-promise.resolve)
    ///
    /// > NOTE: This function expects its this value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor.
    fn resolve<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let C be the this value.
        // 2. If C is not an Object, throw a TypeError exception.
        let Ok(c) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Expected the this value to be an object.",
                gc.into_nogc(),
            ));
        };
        // 3. Return ? PromiseResolve(C, x).
        promise_resolve(agent, c, arguments.get(0), gc).map(Value::from)
    }

    /// ### [27.2.4.8 Promise.try ( callback, ...args )](https://tc39.es/ecma262/#sec-promise.try)
    ///
    /// > NOTE: This function expects its this value to be a constructor
    /// > function that supports the parameter conventions of the Promise
    /// > constructor.
    fn r#try<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let callback = arguments.get(0).bind(gc.nogc());
        let args = arguments.slice_from(1).bind(gc.nogc());
        // 1. Let C be the this value.
        // 2. If C is not an Object, throw a TypeError exception.
        let Ok(c) = Object::try_from(this_value.bind(gc.nogc())) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Expected the this value to be an object.",
                gc.into_nogc(),
            ));
        };
        let c = c.scope(agent, gc.nogc());
        // 3. Let status be Completion(Call(callback, undefined, args)).
        let status = call(
            agent,
            callback.unbind(),
            Value::Undefined,
            Some(args.unbind()),
            gc.reborrow(),
        )
        .unbind()
        .bind(gc.nogc());
        match status {
            // 4. If status is an abrupt completion, then
            // a. Let promiseCapability be ? NewPromiseCapability(C).
            // b. Perform ? Call(promiseCapability.[[Reject]], undefined, « status.[[Value]] »).
            // c. Return promiseCapability.[[Promise]].
            Err(error) => promise_reject(agent, c.get(agent).into(), error.value().unbind(), gc),
            // 5. Else,
            // a. Return ? PromiseResolve(C, ! status).
            Ok(value) => promise_resolve(agent, c.get(agent), value.unbind(), gc),
        }
        .map(Value::from)
    }

    /// ### [27.2.4.9 Promise.withResolvers ( )](https://tc39.es/ecma262/#sec-promise.withResolvers)
    fn with_resolvers<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let C be the this value.
        // 2. Let promiseCapability be ? NewPromiseCapability(C).
        let promise_capability =
            PromiseCapabilityRecord::new(agent, this_value, gc.reborrow()).unbind()?;
        let gc = gc.into_nogc();
        let PromiseCapabilityRecord {
            promise,
            resolve,
            reject,
        } = promise_capability.bind(gc);

        // 3. Let obj be OrdinaryObjectCreate(%Object.prototype%).
        // 4. Perform ! CreateDataPropertyOrThrow(obj, "promise", promiseCapability.[[Promise]]).
        // 5. Perform ! CreateDataPropertyOrThrow(obj, "resolve", promiseCapability.[[Resolve]]).
        // 6. Perform ! CreateDataPropertyOrThrow(obj, "reject", promiseCapability.[[Reject]]).
        let obj = OrdinaryObject::create_object(
            agent,
            Some(
                agent
                    .current_realm_record()
                    .intrinsics()
                    .object_prototype()
                    .into(),
            ),
            &[
                ObjectEntry::new_data_entry(
                    BUILTIN_STRING_MEMORY.promise.into(),
                    promise.unbind().into(),
                ),
                ObjectEntry::new_data_entry(
                    BUILTIN_STRING_MEMORY.resolve.into(),
                    resolve.unbind().into(),
                ),
                ObjectEntry::new_data_entry(
                    BUILTIN_STRING_MEMORY.reject.into(),
                    reject.unbind().into(),
                ),
            ],
        )
        .expect("Should perform GC here");

        // 7. Return obj.
        Ok(obj.into())
    }

    /// ### [27.2.4.10 get Promise \[ %Symbol.species% \]](https://tc39.es/ecma262/#sec-get-promise-%symbol.species%)
    fn get_species<'gc>(
        _: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        _: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        Ok(this_value.unbind())
    }

    /// Whether a function is a built-in getter that only returns its this
    /// value.
    pub(super) fn is_species_getter(agent: &Agent, getter: Function) -> bool {
        let Function::BuiltinFunction(getter) = getter else {
            return false;
        };
        let Behaviour::Regular(behaviour) = getter.get(agent).behaviour else {
            return false;
        };
        // NOTE: The compiler may give functions with the same code one
        // address. They do the same, so it does not matter which one this is.
        core::ptr::fn_addr_eq(behaviour, Self::get_species as RegularFn)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let promise_prototype = intrinsics.promise_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<PromiseConstructor>(agent, realm)
            .with_property_capacity(10)
            .with_builtin_function_property::<PromiseAll>()
            .with_builtin_function_property::<PromiseAllSettled>()
            .with_builtin_function_property::<PromiseAny>()
            .with_prototype_property(promise_prototype.into())
            .with_builtin_function_property::<PromiseRace>()
            .with_builtin_function_property::<PromiseReject>()
            .with_builtin_function_property::<PromiseResolve>()
            .with_builtin_function_property::<PromiseTry>()
            .with_builtin_function_property::<PromiseWithResolvers>()
            .with_builtin_function_getter_property::<PromiseGetSpecies>()
            .build();
    }
}

/// ### [27.2.4.7.1 PromiseResolve ( C, x )](https://tc39.es/ecma262/#sec-promise-resolve)
///
/// The abstract operation PromiseResolve takes arguments C (an Object) and x
/// (an ECMAScript language value) and returns either a normal completion
/// containing an Object or a throw completion. It returns a new promise
/// resolved with x.
pub(crate) fn promise_resolve<'gc>(
    agent: &mut Agent,
    c: Object,
    x: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Object<'gc>> {
    if is_intrinsic_promise_constructor(agent, c) {
        return Promise::resolve(agent, x, gc).map(Object::from);
    }
    let mut c = c.bind(gc.nogc());
    let mut x = x.bind(gc.nogc());
    // 1. If IsPromise(x) is true, then
    if let Value::Promise(promise) = x {
        let scoped_c = c.scope(agent, gc.nogc());
        let scoped_x = promise.scope(agent, gc.nogc());
        // a. Let xConstructor be ? Get(x, "constructor").
        let x_constructor = get(
            agent,
            promise.unbind(),
            BUILTIN_STRING_MEMORY.constructor.into(),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        // SAFETY: not shared.
        let promise = unsafe { scoped_x.take(agent) }.bind(gc.nogc());
        c = unsafe { scoped_c.take(agent) }.bind(gc.nogc());
        // b. If SameValue(xConstructor, C) is true, return x.
        if x_constructor == c.into() {
            return Ok(promise.unbind().into());
        }
        x = promise.into();
    }
    let x = x.scope(agent, gc.nogc());
    // 2. Let promiseCapability be ? NewPromiseCapability(C).
    let promise_capability = PromiseCapabilityRecord::new(agent, c.unbind().into(), gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    let promise = promise_capability.promise.scope(agent, gc.nogc());
    // SAFETY: not shared.
    let x = unsafe { x.take(agent) }.bind(gc.nogc());
    // 3. Perform ? Call(promiseCapability.[[Resolve]], undefined, « x »).
    call_function(
        agent,
        promise_capability.resolve.unbind(),
        Value::Undefined,
        Some(ArgumentsList::from_mut_value(&mut x.unbind())),
        gc.reborrow(),
    )
    .unbind()?;
    // 4. Return promiseCapability.[[Promise]].
    Ok(promise.get(agent))
}

/// A new promise of constructor C, rejected with a reason.
fn promise_reject<'gc>(
    agent: &mut Agent,
    c: Value,
    reason: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Object<'gc>> {
    if Object::try_from(c).is_ok_and(|c| is_intrinsic_promise_constructor(agent, c)) {
        // NOTE: Nobody sees the functions of this capability, so this is the
        // same as creating an already-rejected promise.
        return Ok(Promise::new_rejected(agent, reason, gc.into_nogc()).into());
    }
    let reason = reason.scope(agent, gc.nogc());
    // Let promiseCapability be ? NewPromiseCapability(C).
    let promise_capability = PromiseCapabilityRecord::new(agent, c, gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    let promise = promise_capability.promise.scope(agent, gc.nogc());
    // SAFETY: not shared.
    let reason = unsafe { reason.take(agent) }.bind(gc.nogc());
    // Perform ? Call(promiseCapability.[[Reject]], undefined, « reason »).
    call_function(
        agent,
        promise_capability.reject.unbind(),
        Value::Undefined,
        Some(ArgumentsList::from_mut_value(&mut reason.unbind())),
        gc.reborrow(),
    )
    .unbind()?;
    // Return promiseCapability.[[Promise]].
    Ok(promise.get(agent))
}

/// ### [27.2.4.1.1 GetPromiseResolve ( promiseConstructor )](https://tc39.es/ecma262/#sec-getpromiseresolve)
/// The abstract operation GetPromiseResolve takes argument promiseConstructor
/// (a constructor) and returns either a normal completion containing a function
/// object or a throw completion.
fn get_promise_resolve<'gc>(
    agent: &mut Agent,
    promise_constructor: Object,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Function<'gc>> {
    // 1. Let promiseResolve be ? Get(promiseConstructor, "resolve").
    let promise_resolve = get(
        agent,
        promise_constructor,
        BUILTIN_STRING_MEMORY.resolve.into(),
        gc.reborrow(),
    )
    .unbind()?;
    let gc = gc.into_nogc();
    // 2. If IsCallable(promiseResolve) is false, throw a TypeError exception.
    // 3. Return promiseResolve.
    is_callable(agent, promise_resolve.bind(gc), gc).ok_or_else(|| {
        agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Resolve function is not callable",
            gc,
        )
    })
}

/// The steps that Promise.all, Promise.allSettled, Promise.any and Promise.race
/// have in common. Promise.race has no group, because it keeps nothing about
/// its elements.
fn promise_combinator<'gc>(
    agent: &mut Agent,
    c: Value,
    iterable: Value,
    promise_group_type: Option<PromiseGroupType>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let iterable = iterable.scope(agent, gc.nogc());
    // 1. Let C be the this value.
    let scoped_c = c.scope(agent, gc.nogc());
    // 2. Let promiseCapability be ? NewPromiseCapability(C).
    let promise_capability = PromiseCapabilityRecord::new(agent, c, gc.reborrow())
        .unbind()?
        .bind(gc.nogc())
        .scope(agent, gc.nogc());
    // NOTE: The first step of NewPromiseCapability is to check that C is a
    // constructor.
    let Ok(c) = Object::try_from(scoped_c.get(agent)) else {
        unreachable!()
    };
    let c = c.scope(agent, gc.nogc());
    // 3. Let promiseResolve be Completion(GetPromiseResolve(C)).
    // 5. Let iteratorRecord be Completion(GetIterator(iterable, sync)).
    // 7. Let result be Completion(PerformPromiseAll(iteratorRecord, C, promiseCapability, promiseResolve)).
    // 8. If result is an abrupt completion, then
    // a. If iteratorRecord.[[Done]] is false, set result to Completion(IteratorClose(iteratorRecord, result)).
    let result = perform_promise_combinator(
        agent,
        iterable,
        c,
        &promise_capability,
        promise_group_type,
        gc.reborrow(),
    )
    .unbind()
    .bind(gc.nogc());
    // 4. IfAbruptRejectPromise(promiseResolve, promiseCapability).
    // 6. IfAbruptRejectPromise(iteratorRecord, promiseCapability).
    // 8. b. IfAbruptRejectPromise(result, promiseCapability).
    if let Err(error) = result {
        call_function(
            agent,
            promise_capability.reject.get(agent),
            Value::Undefined,
            Some(ArgumentsList::from_mut_value(&mut error.value().unbind())),
            gc.reborrow(),
        )
        .unbind()?;
    }
    // 9. Return ! result.
    Ok(promise_capability.promise.get(agent).into())
}

/// ### [27.2.4.1.2 PerformPromiseAll ( iteratorRecord, constructor, resultCapability, promiseResolve )](https://tc39.es/ecma262/#sec-performpromiseall)
/// ### [27.2.4.2.1 PerformPromiseAllSettled ( iteratorRecord, constructor, resultCapability, promiseResolve )](https://tc39.es/ecma262/#sec-performpromiseallsettled)
/// ### [27.2.4.3.1 PerformPromiseAny ( iteratorRecord, constructor, resultCapability, promiseResolve )](https://tc39.es/ecma262/#sec-performpromiseany)
/// ### [27.2.4.5.1 PerformPromiseRace ( iteratorRecord, constructor, resultCapability, promiseResolve )](https://tc39.es/ecma262/#sec-performpromiserace)
///
/// This also gets `promiseResolve` and the iterator, and closes the iterator
/// after an error.
fn perform_promise_combinator<'gc>(
    agent: &mut Agent,
    iterable: Scoped<Value>,
    c: Scoped<Object>,
    result_capability: &ScopedPromiseCapabilityRecord,
    promise_group_type: Option<PromiseGroupType>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    let promise_resolve = get_promise_resolve(agent, c.get(agent), gc.reborrow())
        .unbind()?
        .scope(agent, gc.nogc());
    let iterator_record = get_iterator(agent, iterable.get(agent), false, gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    let Some(IteratorRecord {
        iterator,
        next_method,
    }) = iterator_record.into_iterator_record()
    else {
        // NOTE: This is the error of the first IteratorStepValue, which does
        // not close the iterator.
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The iterator's next method is not callable",
            gc.into_nogc(),
        ));
    };
    let iterator = iterator.scope(agent, gc.nogc());
    let next_method = next_method.scope(agent, gc.nogc());

    // 1. Let values be a new empty List.
    // 2. Let remainingElementsCount be the Record { [[Value]]: 1 }.
    // 3. Let index be 0.
    let promise_group = match promise_group_type {
        Some(promise_group_type) => {
            let capability = result_capability.get(agent, gc.nogc());
            Some(
                PromiseGroup::new(agent, promise_group_type, capability, gc.nogc())
                    .unbind()?
                    .scope(agent, gc.nogc()),
            )
        }
        None => None,
    };

    // 4. Repeat,
    loop {
        // a. Let next be ? IteratorStepValue(iteratorRecord).
        let next = iterator_step_value(
            agent,
            IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            },
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());

        // b. If next is done, then
        let Some(next) = next else {
            // i. Set remainingElementsCount.[[Value]] to remainingElementsCount.[[Value]] - 1.
            // ii. If remainingElementsCount.[[Value]] = 0, then ...
            if let Some(promise_group) = promise_group {
                promise_group.get(agent).finish_element(agent, gc)?;
            }
            // iii. Return resultCapability.[[Promise]].
            return Ok(());
        };

        let result = perform_promise_combinator_element(
            agent,
            next.unbind(),
            &c,
            &promise_resolve,
            result_capability,
            promise_group.as_ref(),
            gc.reborrow(),
        )
        .unbind()
        .bind(gc.nogc());
        if let Err(error) = result {
            return Err(iterator_close_with_error(
                agent,
                iterator.get(agent),
                error.unbind(),
                gc,
            ));
        }
    }
}

/// The steps for one value of the iterator.
fn perform_promise_combinator_element<'gc>(
    agent: &mut Agent,
    next: Value,
    c: &Scoped<Object>,
    promise_resolve: &Scoped<Function>,
    result_capability: &ScopedPromiseCapabilityRecord,
    promise_group: Option<&Scoped<PromiseGroup>>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    let next = next.bind(gc.nogc());
    // c. Append undefined to values.
    let element = match promise_group {
        Some(promise_group) => {
            let index = promise_group
                .get(agent)
                .append_element(agent, gc.nogc())
                .unbind()?;
            Some((promise_group, index))
        }
        None => None,
    };
    // d. Let nextPromise be ? Call(promiseResolve, constructor, « next »).
    let next_promise = call_function(
        agent,
        promise_resolve.get(agent),
        c.get(agent).into(),
        Some(ArgumentsList::from_mut_value(&mut next.unbind())),
        gc.reborrow(),
    )
    .unbind()?
    .bind(gc.nogc());
    // e. Let onFulfilled and onRejected be the functions for this element.
    let (on_fulfilled, on_rejected) = match element {
        Some((promise_group, index)) => {
            promise_group
                .get(agent)
                .create_element_functions(agent, index, gc.nogc())
        }
        None => {
            let result_capability = result_capability.get(agent, gc.nogc());
            (
                result_capability.resolve.into(),
                result_capability.reject.into(),
            )
        }
    };
    // f. Perform ? Invoke(nextPromise, "then", « onFulfilled, onRejected »).
    invoke(
        agent,
        next_promise.unbind(),
        BUILTIN_STRING_MEMORY.then.into(),
        Some(ArgumentsList::from_mut_slice(&mut [
            on_fulfilled.unbind(),
            on_rejected.unbind(),
        ])),
        gc,
    )?;
    Ok(())
}
