// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [23.1.2.1 Array.fromAsync ( items \[ , mapper \[ , thisArg \] \] )](https://tc39.es/ecma262/#sec-array.fromasync)
//!
//! The standard describes an async function. Here each of its Awaits ends a
//! step, and the reaction to the awaited promise starts the next one. The
//! variables of the function live in an Array that script never sees.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, Array, AsyncFromSyncIteratorPrototype, BUILTIN_STRING_MEMORY,
        ExceptionType, IteratorRecord, JsError, JsResult, Number, Object, Promise,
        PromiseCapability, PromiseReactionHandler, PropertyKey, Value, array_create, call,
        call_function, construct, create_data_property_or_throw, get, get_iterator_from_method,
        get_method, inner_promise_then, is_callable, is_constructor, iterator_complete,
        iterator_value, length_of_array_like, set, throw_not_callable, to_object,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped, bindable_handle},
    heap::WellKnownSymbols,
};

/// The variables of a call of Array.fromAsync, by their place in its Array.
#[derive(Debug, Clone, Copy)]
enum Variable {
    /// The iterator, or the array-like object.
    Source,
    /// The iterator's `next` method. It's undefined for an array-like object.
    NextMethod,
    /// True for an iterator that isn't async. Its methods are called as those
    /// of an async-from-sync iterator.
    IsSync,
    Mapper,
    ThisArg,
    Array,
    /// k
    Index,
    /// The length of the array-like object.
    Length,
    /// The error that closes the iterator.
    Error,
    Promise,
}
const VARIABLES: usize = Variable::Promise as usize + 1;

/// What a call of Array.fromAsync is waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrayFromAsyncStep {
    /// The result of the iterator's `next` method.
    NextResult,
    /// An element of the array-like object.
    Element,
    /// The result of the mapper.
    MappedValue,
    /// The result of the iterator's `return` method.
    Close,
}

/// How a step ends when it doesn't throw.
enum StepEnd<'a> {
    Await(Value<'a>, ArrayFromAsyncStep),
    Return(Value<'a>),
}
bindable_handle!(StepEnd);

fn read<'gc>(
    agent: &Agent,
    variables: &Scoped<Array>,
    variable: Variable,
    gc: NoGcScope<'gc, '_>,
) -> Value<'gc> {
    variables.get(agent).as_slice(agent)[variable as usize]
        .unwrap_or(Value::Undefined)
        .bind(gc)
}

fn write(agent: &mut Agent, variables: &Scoped<Array>, variable: Variable, value: Value) {
    variables.get(agent).as_mut_slice(agent)[variable as usize] = Some(value.unbind());
}

fn read_object<'gc>(
    agent: &Agent,
    variables: &Scoped<Array>,
    variable: Variable,
    gc: NoGcScope<'gc, '_>,
) -> Object<'gc> {
    Object::try_from(read(agent, variables, variable, gc)).unwrap()
}

/// ### [23.1.2.1 Array.fromAsync ( items \[ , mapper \[ , thisArg \] \] )](https://tc39.es/ecma262/#sec-array.fromasync)
pub(super) fn array_from_async<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let promise = PromiseCapability::new(agent, gc.nogc()).promise();
    let mut variables = [Value::Undefined; VARIABLES];
    variables[Variable::Source as usize] = arguments.get(0);
    variables[Variable::Mapper as usize] = arguments.get(1);
    variables[Variable::ThisArg as usize] = arguments.get(2);
    variables[Variable::Promise as usize] = promise.unbind().into();
    // 1. Let ctor be the this value.
    let ctor = this_value.scope(agent, gc.nogc());
    let promise = promise.scope(agent, gc.nogc());
    let variables = Array::from_slice(agent, &variables, gc.nogc()).scope(agent, gc.nogc());
    let end = match prepare(agent, ctor, &variables, gc.reborrow()) {
        Ok(()) => next_round(agent, &variables, gc.reborrow()),
        Err(error) => Err(error),
    };
    end_step(agent, &variables, end.unbind(), gc);
    Ok(promise.get(agent).into())
}

/// Continues a call of Array.fromAsync after one of its Awaits.
pub(crate) fn continue_array_from_async(
    agent: &mut Agent,
    variables: Array,
    step: ArrayFromAsyncStep,
    result: JsResult<Value>,
    mut gc: GcScope,
) {
    let variables = variables.scope(agent, gc.nogc());
    let end = after_await(agent, &variables, step, result, gc.reborrow());
    end_step(agent, &variables, end.unbind(), gc);
}

/// Waits for the value at the end of a step, or settles the promise.
fn end_step(agent: &mut Agent, variables: &Scoped<Array>, end: JsResult<StepEnd>, mut gc: GcScope) {
    let mut end = end.unbind();
    loop {
        match end {
            Ok(StepEnd::Await(value, step)) => {
                // Await ( value ):
                // 2. Let promise be ? PromiseResolve(%Promise%, value).
                let promise = Promise::resolve(agent, value, gc.reborrow())
                    .unbind()
                    .bind(gc.nogc());
                match promise {
                    Ok(promise) => {
                        let handler = PromiseReactionHandler::ArrayFromAsync {
                            variables: variables.get(agent),
                            step,
                        };
                        inner_promise_then(agent, promise, handler, handler, None, gc.nogc());
                        return;
                    }
                    Err(error) => {
                        let error = Err(error.unbind());
                        end = after_await(agent, variables, step, error, gc.reborrow()).unbind();
                    }
                }
            }
            Ok(StepEnd::Return(value)) => {
                return capability(agent, variables, gc.nogc())
                    .unbind()
                    .resolve(agent, value, gc);
            }
            Err(error) => {
                return capability(agent, variables, gc.nogc()).reject(
                    agent,
                    error.value(),
                    gc.nogc(),
                );
            }
        }
    }
}

fn capability<'gc>(
    agent: &Agent,
    variables: &Scoped<Array>,
    gc: NoGcScope<'gc, '_>,
) -> PromiseCapability<'gc> {
    let Value::Promise(promise) = read(agent, variables, Variable::Promise, gc) else {
        unreachable!()
    };
    PromiseCapability::from_promise(promise, true)
}

/// Steps 2 to 9: finds out how to read the items, and creates the array.
fn prepare<'gc>(
    agent: &mut Agent,
    ctor: Scoped<Value>,
    variables: &Scoped<Array>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    // 2. Let mapping be false.
    // 3. If mapper is not undefined, then
    let mapper = read(agent, variables, Variable::Mapper, gc.nogc());
    if !mapper.is_undefined() && is_callable(agent, mapper, gc.nogc()).is_none() {
        // a. If IsCallable(mapper) is false, throw a TypeError exception.
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The map function of Array.fromAsync is not callable",
            gc.into_nogc(),
        ));
    }
    // 4. Let iteratorRecord be undefined.
    // 5. Let usingAsyncIterator be ? GetMethod(items, %Symbol.asyncIterator%).
    let items = read(agent, variables, Variable::Source, gc.nogc()).unbind();
    let mut method = get_method(
        agent,
        items,
        WellKnownSymbols::AsyncIterator.into(),
        gc.reborrow(),
    )
    .unbind()?
    .bind(gc.nogc());
    let is_sync = method.is_none();
    if is_sync {
        // 6. If usingAsyncIterator is undefined, then
        // a. Let usingSyncIterator be ? GetMethod(items, %Symbol.iterator%).
        let items = read(agent, variables, Variable::Source, gc.nogc()).unbind();
        method = get_method(
            agent,
            items,
            WellKnownSymbols::Iterator.into(),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
    }
    let items = read(agent, variables, Variable::Source, gc.nogc());
    let length = if let Some(method) = method {
        // b. If usingSyncIterator is not undefined, then
        // i. Set iteratorRecord to CreateAsyncFromSyncIterator(? GetIteratorFromMethod(items, usingSyncIterator)).
        // 7. Else,
        // a. Set iteratorRecord to ? GetIteratorFromMethod(items, usingAsyncIterator).
        let record =
            get_iterator_from_method(agent, items.unbind(), method.unbind(), gc.reborrow())
                .unbind()?
                .bind(gc.nogc());
        let iterator = record.iterator.into();
        // NOTE: An iterator with a `next` that can't be called is an error only
        // when it's asked for its first result.
        let next_method = record
            .into_iterator_record()
            .map_or(Value::Null, |record| record.next_method.into());
        write(agent, variables, Variable::Source, iterator);
        write(agent, variables, Variable::NextMethod, next_method);
        write(agent, variables, Variable::IsSync, is_sync.into());
        None
    } else {
        // 9. Else,
        // a. NOTE: items is neither async iterable nor iterable so assume it is
        //    an array-like object.
        // b. Let arrayLike be ! ToObject(items).
        let array_like = to_object(agent, items, gc.nogc()).unwrap();
        write(agent, variables, Variable::Source, array_like.into());
        // c. Let length be ? LengthOfArrayLike(arrayLike).
        let length = length_of_array_like(agent, array_like.unbind(), gc.reborrow()).unbind()?;
        write(agent, variables, Variable::Length, integer(length).into());
        Some(length)
    };
    // 8. a. If IsConstructor(ctor) is true, then
    // 9. d. If IsConstructor(ctor) is true, then
    let array = if let Some(ctor) = is_constructor(agent, ctor.get(agent)) {
        // i. Let array be ? Construct(ctor).
        // i. Let array be ? Construct(ctor, « 𝔽(length) »).
        let mut length = length.map(|length| integer(length).into());
        let arguments = length.as_mut().map(ArgumentsList::from_mut_value);
        construct(agent, ctor, arguments, None, gc.reborrow())
            .unbind()?
            .bind(gc.nogc())
    } else {
        // i. Let array be ! ArrayCreate(0).
        // i. Let array be ? ArrayCreate(length).
        let length = usize::try_from(length.unwrap_or(0)).unwrap_or(usize::MAX);
        array_create(agent, length, length, None, gc.nogc())
            .unbind()?
            .bind(gc.nogc())
            .into()
    };
    write(agent, variables, Variable::Array, array.into());
    // 8. c. Let k be 0.
    // 9. f. Let k be 0.
    write(agent, variables, Variable::Index, integer(0).into());
    Ok(())
}

/// The start of steps 8.d and 9.g, up to the Await.
fn next_round<'gc>(
    agent: &mut Agent,
    variables: &Scoped<Array>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, StepEnd<'gc>> {
    let next_method = read(agent, variables, Variable::NextMethod, gc.nogc());
    let source = read_object(agent, variables, Variable::Source, gc.nogc());
    if next_method.is_undefined() {
        // 9. g. Repeat, while k < length,
        let index = read(agent, variables, Variable::Index, gc.nogc());
        if index == read(agent, variables, Variable::Length, gc.nogc()) {
            return return_array(agent, variables, gc);
        }
        // i. Let propertyKey be ! ToString(𝔽(k)).
        let key = property_key(agent, variables);
        // ii. Let kValue be ? Get(arrayLike, propertyKey).
        let value = get(agent, source.unbind(), key, gc)?;
        // iii. Set kValue to ? Await(kValue).
        return Ok(StepEnd::Await(value, ArrayFromAsyncStep::Element));
    }
    // 8. d. Repeat,
    // iii. Let nextResult be ? Call(iteratorRecord.[[NextMethod]], iteratorRecord.[[Iterator]]).
    let is_sync = read(agent, variables, Variable::IsSync, gc.nogc()).is_true();
    let Some(next_method) = is_callable(agent, next_method, gc.nogc()) else {
        let gc = gc.into_nogc();
        let error = throw_not_callable(agent, gc);
        if is_sync {
            // The methods of an async-from-sync iterator don't throw: they
            // return a rejected promise.
            let result = Promise::new_rejected(agent, error.value(), gc).into();
            return Ok(StepEnd::Await(result, ArrayFromAsyncStep::NextResult));
        }
        return Err(error);
    };
    let result = if is_sync {
        let record = IteratorRecord {
            iterator: source,
            next_method,
        };
        AsyncFromSyncIteratorPrototype::next(agent, record.unbind(), None, gc).into()
    } else {
        let source = source.unbind().into();
        call_function(agent, next_method.unbind(), source, None, gc)?
    };
    // iv. Set nextResult to ? Await(nextResult).
    Ok(StepEnd::Await(result, ArrayFromAsyncStep::NextResult))
}

fn after_await<'gc>(
    agent: &mut Agent,
    variables: &Scoped<Array>,
    step: ArrayFromAsyncStep,
    result: JsResult<Value>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, StepEnd<'gc>> {
    let result = result.bind(gc.nogc());
    let value = match step {
        ArrayFromAsyncStep::NextResult => {
            // 8. d. iv. Set nextResult to ? Await(nextResult).
            // v. If nextResult is not an Object, throw a TypeError exception.
            let Ok(next_result) = Object::try_from(result.unbind()?) else {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::TypeError,
                    "Iterator result is not an object",
                    gc.into_nogc(),
                ));
            };
            let next_result = next_result.scope(agent, gc.nogc());
            // vi. Let done be ? IteratorComplete(nextResult).
            let done = iterator_complete(agent, next_result.get(agent), gc.reborrow()).unbind()?;
            // vii. If done is true, then
            if done {
                return return_array(agent, variables, gc);
            }
            // viii. Let nextValue be ? IteratorValue(nextResult).
            iterator_value(agent, next_result.get(agent), gc.reborrow())
                .unbind()?
                .bind(gc.nogc())
        }
        // 9. g. iii. Set kValue to ? Await(kValue).
        ArrayFromAsyncStep::Element => result.unbind()?.bind(gc.nogc()),
        ArrayFromAsyncStep::MappedValue => {
            return match result {
                Ok(value) => define_element(agent, variables, value.unbind(), gc),
                // 8. d. ix. 4. IfAbruptCloseAsyncIterator(mappedValue, iteratorRecord).
                Err(error) => close(agent, variables, error.unbind(), gc),
            };
        }
        ArrayFromAsyncStep::Close => {
            let error = read(agent, variables, Variable::Error, gc.into_nogc());
            return Err(JsError::new(error));
        }
    };
    let mapper = read(agent, variables, Variable::Mapper, gc.nogc());
    if mapper.is_undefined() {
        return define_element(agent, variables, value.unbind(), gc);
    }
    // Let mappedValue be Completion(Call(mapper, thisArg, « nextValue, 𝔽(k) »)).
    let this_arg = read(agent, variables, Variable::ThisArg, gc.nogc());
    let index = read(agent, variables, Variable::Index, gc.nogc());
    let mapped_value = call(
        agent,
        mapper.unbind(),
        this_arg.unbind(),
        Some(ArgumentsList::from_mut_slice(&mut [
            value.unbind(),
            index.unbind(),
        ])),
        gc.reborrow(),
    )
    .unbind()
    .bind(gc.nogc());
    match mapped_value {
        // Set mappedValue to Completion(Await(mappedValue)).
        Ok(value) => Ok(StepEnd::Await(
            value.unbind(),
            ArrayFromAsyncStep::MappedValue,
        )),
        // IfAbruptCloseAsyncIterator(mappedValue, iteratorRecord).
        Err(error) => close(agent, variables, error.unbind(), gc),
    }
}

/// The end of a round: stores the value, and starts the next one.
fn define_element<'gc>(
    agent: &mut Agent,
    variables: &Scoped<Array>,
    value: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, StepEnd<'gc>> {
    let array = read_object(agent, variables, Variable::Array, gc.nogc());
    let key = property_key(agent, variables);
    // Let defineStatus be Completion(CreateDataPropertyOrThrow(array, propertyKey, mappedValue)).
    let define_status =
        create_data_property_or_throw(agent, array.unbind(), key, value, gc.reborrow())
            .unbind()
            .bind(gc.nogc());
    if let Err(error) = define_status {
        // IfAbruptCloseAsyncIterator(defineStatus, iteratorRecord).
        return close(agent, variables, error.unbind(), gc);
    }
    // Set k to k + 1.
    let index = index(agent, variables) + 1;
    write(agent, variables, Variable::Index, integer(index).into());
    next_round(agent, variables, gc)
}

/// Sets the length of the array and returns it.
fn return_array<'gc>(
    agent: &mut Agent,
    variables: &Scoped<Array>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, StepEnd<'gc>> {
    let array = read_object(agent, variables, Variable::Array, gc.nogc());
    let index = read(agent, variables, Variable::Index, gc.nogc());
    // Perform ? Set(array, "length", 𝔽(k), true).
    set(
        agent,
        array.unbind(),
        BUILTIN_STRING_MEMORY.length.to_property_key(),
        index.unbind(),
        true,
        gc.reborrow(),
    )
    .unbind()?;
    // Return array.
    Ok(StepEnd::Return(read(
        agent,
        variables,
        Variable::Array,
        gc.into_nogc(),
    )))
}

/// ### [7.4.13 AsyncIteratorClose ( iteratorRecord, completion )](https://tc39.es/ecma262/#sec-asynciteratorclose)
///
/// Closes the iterator because of an error, if there is one to close.
fn close<'gc>(
    agent: &mut Agent,
    variables: &Scoped<Array>,
    error: JsError,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, StepEnd<'gc>> {
    write(agent, variables, Variable::Error, error.value());
    let is_array_like = read(agent, variables, Variable::NextMethod, gc.nogc()).is_undefined();
    let iterator = read_object(agent, variables, Variable::Source, gc.nogc());
    if !is_array_like {
        if read(agent, variables, Variable::IsSync, gc.nogc()).is_true() {
            let result =
                AsyncFromSyncIteratorPrototype::r#return(agent, iterator.unbind(), None, gc);
            return Ok(StepEnd::Await(result.into(), ArrayFromAsyncStep::Close));
        }
        // 3. Let innerResult be Completion(GetMethod(iterator, "return")).
        let method = get_method(
            agent,
            iterator.unbind().into(),
            BUILTIN_STRING_MEMORY.r#return.to_property_key(),
            gc.reborrow(),
        )
        .unbind()
        .bind(gc.nogc());
        // 4. If innerResult is a normal completion, then
        // b. If return is undefined, return ? completion.
        if let Ok(Some(method)) = method {
            let iterator = read(agent, variables, Variable::Source, gc.nogc());
            // c. Set innerResult to Completion(Call(return, iterator)).
            let result = call_function(
                agent,
                method.unbind(),
                iterator.unbind(),
                None,
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());
            // d. If innerResult is a normal completion, set innerResult to Completion(Await(innerResult.[[Value]])).
            if let Ok(result) = result {
                return Ok(StepEnd::Await(result.unbind(), ArrayFromAsyncStep::Close));
            }
        }
    }
    // 5. If completion is a throw completion, return ? completion.
    let error = read(agent, variables, Variable::Error, gc.into_nogc());
    Err(JsError::new(error))
}

fn index(agent: &Agent, variables: &Scoped<Array>) -> i64 {
    let Some(Value::Integer(index)) =
        variables.get(agent).as_slice(agent)[Variable::Index as usize]
    else {
        unreachable!()
    };
    index.into_i64()
}

fn property_key(agent: &Agent, variables: &Scoped<Array>) -> PropertyKey<'static> {
    PropertyKey::try_from(index(agent, variables)).unwrap()
}

/// Converts an index or a length, which are at most 2**53 - 1.
fn integer(value: i64) -> Number<'static> {
    Number::try_from(value).unwrap()
}
