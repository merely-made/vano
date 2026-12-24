// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use wtf8::Wtf8Buf;

use crate::{
    ecmascript::{
        Agent, ArgumentsList, Array, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinSetter, CountedFunction, ExceptionType, IteratorHelper, IteratorHelperClosure,
        IteratorRecord, JsError, JsResult, Limit, Number, Object, PropertyKey, Realm, SmallInteger,
        String, Value, builders::OrdinaryObjectBuilder, call, call_function, get_iterator_direct,
        get_method, if_abrupt_close_iterator, is_callable, is_integral_number,
        iterator_close_with_error, iterator_close_with_value, iterator_step_value, same_value_zero,
        setter_that_ignores_prototype_properties, throw_not_callable, to_boolean, to_number,
        to_string,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, ScopableCollection},
    heap::WellKnownSymbols,
};

pub(crate) struct IteratorPrototype;

struct IteratorPrototypeDispose;
impl Builtin for IteratorPrototypeDispose {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY._Symbol_dispose_;
    const KEY: Option<PropertyKey<'static>> = Some(WellKnownSymbols::Dispose.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::dispose);
}

struct IteratorPrototypeIterator;
impl Builtin for IteratorPrototypeIterator {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY._Symbol_iterator_;
    const KEY: Option<PropertyKey<'static>> = Some(WellKnownSymbols::Iterator.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::iterator);
}

struct IteratorPrototypeChunks;
impl Builtin for IteratorPrototypeChunks {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.chunks;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::chunks);
}

struct IteratorPrototypeConstructor;
impl Builtin for IteratorPrototypeConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.constructor;
    const KEY: Option<PropertyKey<'static>> =
        Some(BUILTIN_STRING_MEMORY.constructor.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::get_constructor);
}
impl BuiltinGetter for IteratorPrototypeConstructor {
    const GETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.get_constructor;
}
impl BuiltinSetter for IteratorPrototypeConstructor {
    const SETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.set_constructor;

    const SETTER_BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::set_constructor);
}

struct IteratorPrototypeDrop;
impl Builtin for IteratorPrototypeDrop {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.drop;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::drop);
}

struct IteratorPrototypeEvery;
impl Builtin for IteratorPrototypeEvery {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.every;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::every);
}

struct IteratorPrototypeFilter;
impl Builtin for IteratorPrototypeFilter {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.filter;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::filter);
}

struct IteratorPrototypeFind;
impl Builtin for IteratorPrototypeFind {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.find;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::find);
}

struct IteratorPrototypeFlatMap;
impl Builtin for IteratorPrototypeFlatMap {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.flatMap;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::flat_map);
}

struct IteratorPrototypeForEach;
impl Builtin for IteratorPrototypeForEach {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.forEach;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::for_each);
}

struct IteratorPrototypeIncludes;
impl Builtin for IteratorPrototypeIncludes {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.includes;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::includes);
}

struct IteratorPrototypeJoin;
impl Builtin for IteratorPrototypeJoin {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.join;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::join);
}

struct IteratorPrototypeMap;
impl Builtin for IteratorPrototypeMap {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.map;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::map);
}

struct IteratorPrototypeSome;
impl Builtin for IteratorPrototypeSome {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.some;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::some);
}

struct IteratorPrototypeReduce;
impl Builtin for IteratorPrototypeReduce {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.reduce;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::reduce);
}

struct IteratorPrototypeTake;
impl Builtin for IteratorPrototypeTake {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.take;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::take);
}

struct IteratorPrototypeToArray;
impl Builtin for IteratorPrototypeToArray {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toArray;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::to_array);
}

struct IteratorPrototypeWindows;
impl Builtin for IteratorPrototypeWindows {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.windows;
    const KEY: Option<PropertyKey<'static>> = None;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::windows);
}

struct IteratorPrototypeToStringTag;
impl Builtin for IteratorPrototypeToStringTag {
    const NAME: String<'static> = String::EMPTY_STRING;
    const KEY: Option<PropertyKey<'static>> = Some(WellKnownSymbols::ToStringTag.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::get_to_string_tag);
}
impl BuiltinGetter for IteratorPrototypeToStringTag {
    /// Accessor property's getter function's `name` property value.
    const GETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.get__Symbol_toStringTag_;
}
impl BuiltinSetter for IteratorPrototypeToStringTag {
    const SETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.set__Symbol_toStringTag_;

    const SETTER_BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorPrototype::set_to_string_tag);
}

impl IteratorPrototype {
    fn iterator<'gc>(
        _agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        _gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        Ok(this_value.unbind())
    }

    /// ### [Iterator.prototype.chunks ( chunkSize )](https://tc39.es/ecma262/#sec-iterator.prototype.chunks)
    fn chunks<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let obj be the this value.
        // 2. If obj is not an Object, throw a TypeError exception.
        let obj = require_object(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        // 3. Let iterated be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If chunkSize is not an integral Number, then
        // a. Let error be ThrowCompletion(a newly created TypeError object).
        // b. Return ? IteratorClose(iterated, error).
        // 5. If chunkSize is not in the inclusive interval from 1𝔽 to 𝔽(2**32 - 1), then
        // a. Let error be ThrowCompletion(a newly created RangeError object).
        // b. Return ? IteratorClose(iterated, error).
        let chunk_size = match to_size(agent, arguments.get(0)) {
            Ok(chunk_size) => chunk_size,
            Err(kind) => {
                let message = "'chunkSize' is not an integer between 1 and 2**32 - 1";
                return Err(close_with_new_error(agent, obj.unbind(), kind, message, gc));
            }
        };
        // 6. Set iterated to ? GetIteratorDirect(obj).
        let iterated = get_iterator_direct(agent, obj.unbind(), gc.reborrow()).unbind()?;
        // 7. Let closure be a new Abstract Closure with no parameters that captures iterated and chunkSize [...]
        // 8. Let result be CreateIteratorFromClosure(closure, "Iterator Helper", %IteratorHelperPrototype%, « [[UnderlyingIterators]] »).
        // 9. Set result.[[UnderlyingIterators]] to « iterated ».
        // 10. Return result.
        let closure = IteratorHelperClosure::Chunks {
            chunk_size,
            buffer: Vec::new(),
        };
        IteratorHelper::create(agent, Some(iterated), closure, gc.into_nogc())
            .map(|result| result.into())
    }

    /// ### [27.1.4.1.1 get Iterator.prototype.constructor](https://tc39.es/ecma262/#sec-get-iterator.prototype.constructor)
    fn get_constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        _arguments: ArgumentsList,
        _gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return %Iterator%.
        Ok(agent.current_realm_record().intrinsics().iterator().into())
    }

    /// ### [27.1.4.1.2 set Iterator.prototype.constructor](https://tc39.es/ecma262/#sec-set-iterator.prototype.constructor)
    fn set_constructor<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Perform ? SetterThatIgnoresPrototypeProperties(this value, %Iterator.prototype%, "constructor", v).
        setter_that_ignores_prototype_properties(
            agent,
            this_value,
            agent
                .current_realm_record()
                .intrinsics()
                .iterator_prototype()
                .into(),
            BUILTIN_STRING_MEMORY.constructor.into(),
            arguments.get(0),
            gc,
        )?;
        // 2. Return undefined.
        Ok(Value::Undefined)
    }

    /// ### [27.1.4.2 Iterator.prototype.drop ( limit )](https://tc39.es/ecma262/#sec-iterator.prototype.drop)
    fn drop<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        create_with_limit(
            agent,
            this_value,
            arguments.get(0),
            |remaining| IteratorHelperClosure::Drop { remaining },
            gc,
        )
    }

    /// ### [27.1.4.3 Iterator.prototype.every ( predicate )](https://tc39.es/ecma262/#sec-iterator.prototype.every)
    fn every<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);
        let predicate = arguments.get(0).bind(nogc);

        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };

        // 3. Let iterated be the Iterator Record { [[Iterator]]: O, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If IsCallable(predicate) is false, then
        let Some(predicate) = is_callable(agent, predicate, nogc).unbind().bind(nogc) else {
            // a. Let error be ThrowCompletion(a newly created TypeError object).
            let error = agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'predicate' is not callable",
                nogc,
            );
            // b. Return ? IteratorClose(iterated, error).
            return Err(iterator_close_with_error(
                agent,
                o.unbind(),
                error.unbind(),
                gc,
            ));
        };
        let scoped_predicate = Value::from(predicate).scope(agent, nogc);

        // 5. Set iterated to ? GetIteratorDirect(O).
        let iterated = get_iterator_direct(agent, o.unbind(), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let Some(IteratorRecord {
            iterator,
            next_method,
            ..
        }) = iterated.into_iterator_record()
        else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        let iterator = iterator.scope(agent, gc.nogc());
        let next_method = next_method.scope(agent, gc.nogc());

        // 6. Let counter be 0.
        let mut counter = 0;

        // 7. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let value = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());

            // b. If value is done, return true.
            let Some(value) = value else {
                return Ok(Value::from(true));
            };

            // c. Let result be Completion(Call(predicate, undefined, « value, 𝔽(counter) »)).
            let result = call(
                agent,
                scoped_predicate.get(agent),
                Value::Undefined,
                Some(ArgumentsList::from_mut_slice(&mut [
                    value.unbind(),
                    counter.into(),
                ])),
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());

            // d. IfAbruptCloseIterator(result, iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let result = if_abrupt_close_iterator!(agent, result, iterated, gc);

            // e. If ToBoolean(result) is false, return ? IteratorClose(iterated, NormalCompletion(false)).
            if !to_boolean(agent, result) {
                return iterator_close_with_value(agent, iterator.get(agent), false.into(), gc);
            }

            // f. Set counter to counter + 1.
            counter += 1;
        }
    }

    /// ### [27.1.4.4 Iterator.prototype.filter ( predicate )](https://tc39.es/ecma262/#sec-iterator.prototype.filter)
    fn filter<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        create_with_function(
            agent,
            this_value,
            arguments.get(0),
            |predicate| IteratorHelperClosure::Filter { predicate },
            gc,
        )
    }

    /// ### [27.1.4.5 Iterator.prototype.find ( predicate )](https://tc39.es/ecma262/#sec-iterator.prototype.find)
    fn find<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);
        let predicate = arguments.get(0).bind(nogc);

        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };

        // 3. Let iterated be the Iterator Record { [[Iterator]]: O, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If IsCallable(predicate) is false, then
        let Some(predicate) = is_callable(agent, predicate, nogc).unbind().bind(nogc) else {
            // a. Let error be ThrowCompletion(a newly created TypeError object).
            let error = agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'predicate' is not callable",
                nogc,
            );
            // b. Return ? IteratorClose(iterated, error).
            return Err(iterator_close_with_error(
                agent,
                o.unbind(),
                error.unbind(),
                gc,
            ));
        };
        let scoped_predicate = Value::from(predicate).scope(agent, nogc);

        // 5. Set iterated to ? GetIteratorDirect(O).
        let iterated = get_iterator_direct(agent, o.unbind(), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let Some(IteratorRecord {
            iterator,
            next_method,
            ..
        }) = iterated.into_iterator_record()
        else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        let iterator = iterator.scope(agent, gc.nogc());
        let next_method = next_method.scope(agent, gc.nogc());

        // 6. Let counter be 0.
        let mut counter = 0;

        let mut scoped_value = Value::Undefined.scope_static(gc.nogc());

        // 7. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let value = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());

            // b. If value is done, return undefined.
            let Some(value) = value else {
                return Ok(Value::Undefined);
            };
            // SAFETY: scoped_value is never shared.
            unsafe { scoped_value.replace(agent, value.unbind()) };

            // c. Let result be Completion(Call(predicate, undefined, « value, 𝔽(counter) »)).
            let result = call(
                agent,
                scoped_predicate.get(agent),
                Value::Undefined,
                Some(ArgumentsList::from_mut_slice(&mut [
                    value.unbind(),
                    counter.into(),
                ])),
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());

            // d. IfAbruptCloseIterator(result, iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let result = if_abrupt_close_iterator!(agent, result, iterated, gc);

            // e. If ToBoolean(result) is true, return ? IteratorClose(iterated, NormalCompletion(value)).
            if to_boolean(agent, result) {
                return iterator_close_with_value(
                    agent,
                    iterator.get(agent),
                    scoped_value.get(agent),
                    gc,
                );
            }

            // f. Set counter to counter + 1.
            counter += 1;
        }
    }

    /// ### [27.1.4.6 Iterator.prototype.flatMap ( mapper )](https://tc39.es/ecma262/#sec-iterator.prototype.flatmap)
    fn flat_map<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        create_with_function(
            agent,
            this_value,
            arguments.get(0),
            |mapper| IteratorHelperClosure::FlatMap {
                mapper,
                inner: None,
            },
            gc,
        )
    }

    /// ### [27.1.4.7 Iterator.prototype.forEach ( procedure )](https://tc39.es/ecma262/#sec-iterator.prototype.foreach)
    fn for_each<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);
        let procedure = arguments.get(0).bind(nogc);

        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };

        // 3. Let iterated be the Iterator Record { [[Iterator]]: O, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If IsCallable(procedure) is false, then
        let Some(procedure) = is_callable(agent, procedure, nogc).unbind().bind(nogc) else {
            // a. Let error be ThrowCompletion(a newly created TypeError object).
            let error = agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'procedure' is not callable",
                gc.nogc(),
            );
            // b. Return ? IteratorClose(iterated, error).
            return Err(iterator_close_with_error(
                agent,
                o.unbind(),
                error.unbind(),
                gc,
            ));
        };
        let scoped_procedure = Value::from(procedure).scope(agent, nogc);

        // 5. Set iterated to ? GetIteratorDirect(O).
        let iterated = get_iterator_direct(agent, o.unbind(), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let Some(IteratorRecord {
            iterator,
            next_method,
            ..
        }) = iterated.into_iterator_record()
        else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        let iterator = iterator.scope(agent, gc.nogc());
        let next_method = next_method.scope(agent, gc.nogc());

        // 6. Let counter be 0.
        let mut counter = 0;

        // 7. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let value = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());
            // b. If value is done, return undefined.
            let Some(value) = value else {
                return Ok(Value::Undefined);
            };

            // c. Let result be Completion(Call(procedure, undefined, « value, 𝔽(counter) »)).
            let result = call(
                agent,
                scoped_procedure.get(agent),
                Value::Undefined,
                Some(ArgumentsList::from_mut_slice(&mut [
                    value.unbind(),
                    counter.into(),
                ])),
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());

            // d. IfAbruptCloseIterator(result, iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            if_abrupt_close_iterator!(agent, result, iterated, gc);

            // e. Set counter to counter + 1.
            counter += 1;
        }
    }

    /// ### [Iterator.prototype.includes ( searchElement \[ , skippedElements \] )](https://tc39.es/ecma262/#sec-iterator.prototype.includes)
    fn includes<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let search_element = arguments.get(0).scope(agent, gc.nogc());
        let skipped_elements = arguments.get(1).bind(gc.nogc());
        // 1. Let obj be the this value.
        // 2. If obj is not an Object, throw a TypeError exception.
        let obj = require_object(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        // 3. Let iterated be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: undefined, [[Done]]: false }.
        let to_skip = if skipped_elements.is_undefined() {
            // 4. If skippedElements is undefined, then
            // a. Let toSkip be +0𝔽.
            Ok(Some(0))
        } else {
            // 5. Else,
            // a. If skippedElements is not one of +∞𝔽, -∞𝔽, or an integral Number, then
            // i. Let error be ThrowCompletion(a newly created TypeError object).
            // ii. Return ? IteratorClose(iterated, error).
            // b. Let toSkip be skippedElements.
            // 6. If toSkip < -0𝔽, then
            // a. Let error be ThrowCompletion(a newly created RangeError object).
            // b. Return ? IteratorClose(iterated, error).
            // 7. If toSkip is finite and toSkip > 𝔽(2**53 - 1), then
            // a. Let error be ThrowCompletion(a newly created RangeError object).
            // b. Return ? IteratorClose(iterated, error).
            match Number::try_from(skipped_elements).map(|number| number.into_f64(agent)) {
                Ok(number) if number.is_infinite() || number.fract() == 0.0 => {
                    to_limit(number).ok_or(ExceptionType::RangeError)
                }
                _ => Err(ExceptionType::TypeError),
            }
        };
        let mut to_skip = match to_skip {
            Ok(to_skip) => to_skip,
            Err(kind) => {
                let message = "'skippedElements' is not an integer between 0 and 2**53 - 1";
                return Err(close_with_new_error(agent, obj.unbind(), kind, message, gc));
            }
        };
        // 8. Let skipped be +0𝔽.
        // 9. Set iterated to ? GetIteratorDirect(obj).
        let iterated = get_iterator_direct(agent, obj.unbind(), gc.reborrow())
            .unbind()?
            .scope(agent, gc.nogc());
        // 10. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let Some(value) = iterated
                .get(agent)
                .step_value(agent, gc.reborrow())
                .unbind()?
                .bind(gc.nogc())
            else {
                // b. If value is done, return false.
                return Ok(false.into());
            };
            match &mut to_skip {
                // c. If skipped < toSkip, then
                // i. Set skipped to skipped + 1𝔽.
                None => {}
                Some(to_skip) if *to_skip > 0 => *to_skip -= 1,
                // d. Else if SameValueZero(value, searchElement) is true, then
                Some(_) if same_value_zero(agent, value, search_element.get(agent)) => {
                    // i. Return ? IteratorClose(iterated, NormalCompletion(true)).
                    let iterator = iterated.get(agent).iterator;
                    return iterator_close_with_value(agent, iterator, true.into(), gc);
                }
                Some(_) => {}
            }
        }
    }

    /// ### [Iterator.prototype.join ( separator )](https://tc39.es/ecma262/#sec-iterator.prototype.join)
    fn join<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let separator = arguments.get(0).bind(gc.nogc());
        // 1. Let obj be the this value.
        // 2. If obj is not an Object, throw a TypeError exception.
        let obj = require_object(agent, this_value, gc.nogc())
            .unbind()?
            .scope(agent, gc.nogc());
        // 3. Let iterated be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: undefined, [[Done]]: false }.
        let separator_string = if separator.is_undefined() {
            // 4. If separator is undefined, then
            // a. Let separatorString be ",".
            String::from_small_string(",").scope(agent, gc.nogc())
        } else {
            // 5. Else,
            // a. Let separatorString be Completion(ToString(separator)).
            let separator_string = to_string(agent, separator.unbind(), gc.reborrow())
                .unbind()
                .bind(gc.nogc());
            match separator_string {
                Ok(separator_string) => separator_string.scope(agent, gc.nogc()),
                // b. IfAbruptCloseIterator(separatorString, iterated).
                Err(error) => {
                    let iterator = obj.get(agent);
                    return Err(iterator_close_with_error(
                        agent,
                        iterator,
                        error.unbind(),
                        gc,
                    ));
                }
            }
        };
        // 6. Set iterated to ? GetIteratorDirect(obj).
        let iterated = get_iterator_direct(agent, obj.get(agent), gc.reborrow())
            .unbind()?
            .scope(agent, gc.nogc());
        // 7. Let result be the empty String.
        let mut result = Wtf8Buf::new();
        // 8. Let first be true.
        let mut first = true;
        // 9. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let Some(value) = iterated
                .get(agent)
                .step_value(agent, gc.reborrow())
                .unbind()?
                .bind(gc.nogc())
            else {
                // b. If value is done, return result.
                return Ok(String::from_wtf8_buf(agent, result, gc.into_nogc()).into());
            };
            if first {
                // c. If first is true, then
                // i. Set first to false.
                first = false;
            } else {
                // d. Else,
                // i. Set result to the string-concatenation of result and separatorString.
                result.push_wtf8(separator_string.get(agent).as_wtf8(agent));
            }
            // e. If value is neither undefined nor null, then
            if value.is_undefined() || value.is_null() {
                continue;
            }
            // i. Let valueString be Completion(ToString(value)).
            let value_string = to_string(agent, value.unbind(), gc.reborrow())
                .unbind()
                .bind(gc.nogc());
            match value_string {
                // iii. Set result to the string-concatenation of result and valueString.
                Ok(value_string) => result.push_wtf8(value_string.as_wtf8(agent)),
                // ii. IfAbruptCloseIterator(valueString, iterated).
                Err(error) => {
                    let iterator = iterated.get(agent).iterator;
                    return Err(iterator_close_with_error(
                        agent,
                        iterator,
                        error.unbind(),
                        gc,
                    ));
                }
            }
        }
    }

    /// ### [27.1.4.8 Iterator.prototype.map ( mapper )](https://tc39.es/ecma262/#sec-iterator.prototype.map)
    fn map<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        create_with_function(
            agent,
            this_value,
            arguments.get(0),
            |mapper| IteratorHelperClosure::Map { mapper },
            gc,
        )
    }

    /// ### [27.1.4.9 Iterator.prototype.reduce ( reducer \[ , initialValue \] )](https://tc39.es/ecma262/#sec-iterator.prototype.reduce)
    fn reduce<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);
        let reducer = arguments.get(0).bind(nogc);
        let has_initial_value = arguments.len() > 1;
        let initial_value = arguments.get(1).bind(nogc);
        let scoped_initial_value = initial_value.scope(agent, nogc);

        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };

        // 3. Let iterated be the Iterator Record { [[Iterator]]: O, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If IsCallable(reducer) is false, then
        let Some(reducer) = is_callable(agent, reducer, nogc).unbind().bind(nogc) else {
            // a. Let error be ThrowCompletion(a newly created TypeError object).
            let error = agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'reducer' is not callable",
                nogc,
            );
            // b. Return ? IteratorClose(iterated, error).
            return Err(iterator_close_with_error(
                agent,
                o.unbind(),
                error.unbind(),
                gc,
            ));
        };
        let scoped_reducer = Value::from(reducer).scope(agent, nogc);

        // 5. Set iterated to ? GetIteratorDirect(O).
        let iterated = get_iterator_direct(agent, o.unbind(), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let Some(IteratorRecord {
            iterator,
            next_method,
            ..
        }) = iterated.into_iterator_record()
        else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        let iterator = iterator.scope(agent, gc.nogc());
        let next_method = next_method.scope(agent, gc.nogc());

        let (mut accumulator, mut counter) = if !has_initial_value {
            // 6. If initialValue is not present, then
            // a. Let accumulator be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let accumulator = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());

            // b. If accumulator is done, throw a TypeError exception.
            let Some(accumulator) = accumulator else {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::TypeError,
                    "'this' was done",
                    gc.into_nogc(),
                ));
            };

            // c. Let counter be 1.
            (accumulator.scope(agent, gc.nogc()), 1)
        } else {
            // 7. Else,
            // a. Let accumulator be initialValue.
            // b. Let counter be 0.
            (scoped_initial_value, 0)
        };

        // 8. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let value = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());

            // b. If value is done, return accumulator.
            let Some(value) = value else {
                return Ok(accumulator.get(agent));
            };

            // c. Let result be Completion(Call(reducer, undefined, « accumulator, value, 𝔽(counter) »)).
            let result = call(
                agent,
                scoped_reducer.get(agent),
                Value::Undefined,
                Some(ArgumentsList::from_mut_slice(&mut [
                    accumulator.get(agent),
                    value.unbind(),
                    counter.into(),
                ])),
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());

            // d. IfAbruptCloseIterator(result, iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let result = if_abrupt_close_iterator!(agent, result, iterated, gc);

            // e. Set accumulator to result.
            // SAFETY: accumulator is never shared.
            unsafe { accumulator.replace(agent, result.unbind()) };

            // f. Set counter to counter + 1.
            counter += 1;
        }
    }

    /// ### [27.1.4.10 Iterator.prototype.some ( predicate )](https://tc39.es/ecma262/#sec-iterator.prototype.some)
    fn some<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);
        let predicate = arguments.get(0).bind(nogc);

        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };

        // 3. Let iterated be the Iterator Record { [[Iterator]]: O, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If IsCallable(predicate) is false, then
        let Some(predicate) = is_callable(agent, predicate, nogc).unbind().bind(nogc) else {
            // a. Let error be ThrowCompletion(a newly created TypeError object).
            let error = agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'predicate' is not callable",
                nogc,
            );
            // b. Return ? IteratorClose(iterated, error).
            return Err(iterator_close_with_error(
                agent,
                o.unbind(),
                error.unbind(),
                gc,
            ));
        };
        let scoped_predicate = Value::from(predicate).scope(agent, nogc);

        // 5. Set iterated to ? GetIteratorDirect(O).
        let iterated = get_iterator_direct(agent, o.unbind(), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let Some(IteratorRecord {
            iterator,
            next_method,
            ..
        }) = iterated.into_iterator_record()
        else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        let iterator = iterator.scope(agent, gc.nogc());
        let next_method = next_method.scope(agent, gc.nogc());

        // 6. Let counter be 0.
        let mut counter = 0;

        // 7. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let value = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());

            // b. If value is done, return false.
            let Some(value) = value else {
                return Ok(Value::from(false));
            };

            // c. Let result be Completion(Call(predicate, undefined, « value, 𝔽(counter) »)).
            let result = call(
                agent,
                scoped_predicate.get(agent),
                Value::Undefined,
                Some(ArgumentsList::from_mut_slice(&mut [
                    value.unbind(),
                    counter.into(),
                ])),
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());

            // d. IfAbruptCloseIterator(result, iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let result = if_abrupt_close_iterator!(agent, result, iterated, gc);

            // e. If ToBoolean(result) is true, return ? IteratorClose(iterated, NormalCompletion(true)).
            if to_boolean(agent, result) {
                return iterator_close_with_value(agent, iterator.get(agent), true.into(), gc);
            }

            // f. Set counter to counter + 1.
            counter += 1;
        }
    }

    /// ### [27.1.4.11 Iterator.prototype.take ( limit )](https://tc39.es/ecma262/#sec-iterator.prototype.take)
    fn take<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        create_with_limit(
            agent,
            this_value,
            arguments.get(0),
            |remaining| IteratorHelperClosure::Take { remaining },
            gc,
        )
    }

    /// 27.1.4.12 Iterator.prototype.toArray ( )
    fn to_array<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);

        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };

        // 3. Let iterated be ? GetIteratorDirect(O).
        let iterated = get_iterator_direct(agent, o.unbind(), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let Some(IteratorRecord {
            iterator,
            next_method,
            ..
        }) = iterated.into_iterator_record()
        else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        let iterator = iterator.scope(agent, gc.nogc());
        let next_method = next_method.scope(agent, gc.nogc());

        // 4. Let items be a new empty List.
        let mut items = Vec::<Value>::new().scope(agent, gc.nogc());

        // 5. Repeat,
        loop {
            // a. Let value be ? IteratorStepValue(iterated).
            let iterated = IteratorRecord {
                iterator: iterator.get(agent),
                next_method: next_method.get(agent),
            };
            let value = iterator_step_value(agent, iterated, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());

            // b. If value is done, return CreateArrayFromList(items).
            let Some(value) = value else {
                let gc = gc.into_nogc();
                let items = items.take(agent).bind(gc);
                return Ok(Array::from_slice(agent, &items, gc).into());
            };

            // c. Append value to items.
            items.push(agent, value);
        }
    }

    /// ### [Iterator.prototype.windows ( windowSize \[ , undersized \] )](https://tc39.es/ecma262/#sec-iterator.prototype.windows)
    fn windows<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let undersized = arguments.get(1).bind(gc.nogc());
        // 1. Let obj be the this value.
        // 2. If obj is not an Object, throw a TypeError exception.
        let obj = require_object(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        // 3. Let iterated be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: undefined, [[Done]]: false }.
        // 4. If windowSize is not an integral Number, then
        // a. Let error be ThrowCompletion(a newly created TypeError object).
        // b. Return ? IteratorClose(iterated, error).
        // 5. If windowSize is not in the inclusive interval from 1𝔽 to 𝔽(2**32 - 1), then
        // a. Let error be ThrowCompletion(a newly created RangeError object).
        // b. Return ? IteratorClose(iterated, error).
        let window_size = match to_size(agent, arguments.get(0)) {
            Ok(window_size) => window_size,
            Err(kind) => {
                let message = "'windowSize' is not an integer between 1 and 2**32 - 1";
                return Err(close_with_new_error(agent, obj.unbind(), kind, message, gc));
            }
        };
        // 6. If undersized is undefined, set undersized to "only-full".
        let undersized_string = String::try_from(undersized).ok();
        let allow_partial = match undersized_string.as_ref().map(|s| s.as_str(agent)) {
            None if undersized.is_undefined() => false,
            Some(Some("only-full")) => false,
            Some(Some("allow-partial")) => true,
            // 7. If undersized is neither "only-full" nor "allow-partial", then
            _ => {
                // a. Let error be ThrowCompletion(a newly created TypeError object).
                // b. Return ? IteratorClose(iterated, error).
                let message = "'undersized' is neither \"only-full\" nor \"allow-partial\"";
                let kind = ExceptionType::TypeError;
                return Err(close_with_new_error(agent, obj.unbind(), kind, message, gc));
            }
        };
        // 8. Set iterated to ? GetIteratorDirect(obj).
        let iterated = get_iterator_direct(agent, obj.unbind(), gc.reborrow()).unbind()?;
        // 9. Let closure be a new Abstract Closure with no parameters that captures iterated, windowSize, and undersized [...]
        // 10. Let result be CreateIteratorFromClosure(closure, "Iterator Helper", %IteratorHelperPrototype%, « [[UnderlyingIterators]] »).
        // 11. Set result.[[UnderlyingIterators]] to « iterated ».
        // 12. Return result.
        let closure = IteratorHelperClosure::Windows {
            window_size,
            allow_partial,
            buffer: Vec::new(),
        };
        IteratorHelper::create(agent, Some(iterated), closure, gc.into_nogc())
            .map(|result| result.into())
    }

    fn get_to_string_tag<'gc>(
        _agent: &mut Agent,
        _this_value: Value,
        _arguments: ArgumentsList,
        _gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return "Iterator".
        Ok(BUILTIN_STRING_MEMORY.Iterator.into())
    }

    fn set_to_string_tag<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let v = arguments.get(0);
        // 1. Perform ? SetterThatIgnoresPrototypeProperties(
        setter_that_ignores_prototype_properties(
            agent,
            // this value,
            this_value,
            // %Iterator.prototype%,
            agent
                .current_realm_record()
                .intrinsics()
                .iterator_prototype()
                .into(),
            // %Symbol.toStringTag%,
            WellKnownSymbols::ToStringTag.to_property_key(),
            // v
            v,
            gc,
        )?;
        // ).
        // 2. Return undefined.
        Ok(Value::Undefined)
    }

    /// ### [27.1.3.3.17 Iterator.prototype \[ %Symbol.dispose% \] ( )](https://tc39.es/ecma262/#sec-iterator.prototype-%symbol.dispose%)
    fn dispose<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let obj be the this value.
        let scoped_obj = this_value.scope(agent, gc.nogc());
        // 2. Let return be ? GetMethod(obj, "return").
        let r#return = get_method(
            agent,
            this_value,
            BUILTIN_STRING_MEMORY.r#return.into(),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        // 3. If return is not undefined, then
        if let Some(r#return) = r#return {
            // a. Perform ? Call(return, obj).
            // SAFETY: scoped_obj is not shared.
            let obj = unsafe { scoped_obj.take(agent) };
            call_function(agent, r#return.unbind(), obj, None, gc)?;
        }
        // 4. Return undefined.
        Ok(Value::Undefined)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.iterator_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(19)
            .with_prototype(object_prototype)
            .with_builtin_function_property::<IteratorPrototypeDispose>()
            .with_builtin_function_property::<IteratorPrototypeIterator>()
            .with_builtin_function_property::<IteratorPrototypeChunks>()
            .with_builtin_function_getter_setter_property::<IteratorPrototypeConstructor>()
            .with_builtin_function_property::<IteratorPrototypeDrop>()
            .with_builtin_function_property::<IteratorPrototypeEvery>()
            .with_builtin_function_property::<IteratorPrototypeFilter>()
            .with_builtin_function_property::<IteratorPrototypeFind>()
            .with_builtin_function_property::<IteratorPrototypeFlatMap>()
            .with_builtin_function_property::<IteratorPrototypeForEach>()
            .with_builtin_function_property::<IteratorPrototypeIncludes>()
            .with_builtin_function_property::<IteratorPrototypeJoin>()
            .with_builtin_function_property::<IteratorPrototypeMap>()
            .with_builtin_function_property::<IteratorPrototypeReduce>()
            .with_builtin_function_property::<IteratorPrototypeSome>()
            .with_builtin_function_property::<IteratorPrototypeTake>()
            .with_builtin_function_property::<IteratorPrototypeToArray>()
            .with_builtin_function_property::<IteratorPrototypeWindows>()
            .with_builtin_function_getter_setter_property::<IteratorPrototypeToStringTag>()
            .build();
    }
}

/// Performs the steps of the methods whose closure calls a function for each
/// value.
fn create_with_function<'gc>(
    agent: &mut Agent,
    this_value: Value,
    function: Value,
    create_closure: for<'a> fn(CountedFunction<'a>) -> IteratorHelperClosure<'a>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let function = function.bind(gc.nogc());
    // 1. Let obj be the this value.
    // 2. If obj is not an Object, throw a TypeError exception.
    let obj = require_object(agent, this_value, gc.nogc())
        .unbind()?
        .bind(gc.nogc());
    // 3. Let iterated be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: undefined, [[Done]]: false }.
    // 4. If IsCallable(function) is false, then
    let Some(function) = is_callable(agent, function, gc.nogc()) else {
        // a. Let error be ThrowCompletion(a newly created TypeError object).
        // b. Return ? IteratorClose(iterated, error).
        let message = "Argument is not callable";
        let kind = ExceptionType::TypeError;
        return Err(close_with_new_error(agent, obj.unbind(), kind, message, gc));
    };
    let function = function.scope(agent, gc.nogc());
    // 5. Set iterated to ? GetIteratorDirect(obj).
    let iterated = get_iterator_direct(agent, obj.unbind(), gc.reborrow()).unbind()?;
    // 6. Let closure be a new Abstract Closure with no parameters that captures iterated and function [...]
    // SAFETY: function is not shared.
    let closure = create_closure(unsafe { function.take(agent) }.into());
    // 7. Let result be CreateIteratorFromClosure(closure, "Iterator Helper", %IteratorHelperPrototype%, « [[UnderlyingIterators]] »).
    // 8. Set result.[[UnderlyingIterators]] to « iterated ».
    // 9. Return result.
    IteratorHelper::create(agent, Some(iterated), closure, gc.into_nogc())
        .map(|result| result.into())
}

/// Performs the steps of `Iterator.prototype.take` and
/// `Iterator.prototype.drop`.
fn create_with_limit<'gc>(
    agent: &mut Agent,
    this_value: Value,
    limit: Value,
    create_closure: fn(Limit) -> IteratorHelperClosure<'static>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let limit = limit.bind(gc.nogc());
    // 1. Let obj be the this value.
    // 2. If obj is not an Object, throw a TypeError exception.
    let obj = require_object(agent, this_value, gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    // 3. Let iterated be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: undefined, [[Done]]: false }.
    // 4. Let numberLimit be Completion(ToNumber(limit)).
    let number_limit = to_number(agent, limit.unbind(), gc.reborrow())
        .unbind()
        .bind(gc.nogc());
    // SAFETY: obj is not shared.
    let obj = unsafe { obj.take(agent) }.bind(gc.nogc());
    let limit = match number_limit {
        // 8. Let intLimit be ! ToIntegerOrInfinity(numberLimit).
        Ok(number_limit) => to_limit(number_limit.into_f64(agent)),
        // 5. IfAbruptCloseIterator(numberLimit, iterated).
        Err(error) => {
            return Err(iterator_close_with_error(
                agent,
                obj.unbind(),
                error.unbind(),
                gc,
            ));
        }
    };
    // 6. If numberLimit is NaN, then
    // 7. If numberLimit is finite and numberLimit > 𝔽(2**53 - 1), then
    // 9. If intLimit < 0, then
    let Some(limit) = limit else {
        // a. Let error be ThrowCompletion(a newly created RangeError object).
        // b. Return ? IteratorClose(iterated, error).
        let message = "'limit' is not a number between 0 and 2**53 - 1";
        let kind = ExceptionType::RangeError;
        return Err(close_with_new_error(agent, obj.unbind(), kind, message, gc));
    };
    // 10. Set iterated to ? GetIteratorDirect(obj).
    let iterated = get_iterator_direct(agent, obj.unbind(), gc.reborrow()).unbind()?;
    // 11. Let closure be a new Abstract Closure with no parameters that captures iterated and intLimit [...]
    // 12. Let result be CreateIteratorFromClosure(closure, "Iterator Helper", %IteratorHelperPrototype%, « [[UnderlyingIterators]] »).
    // 13. Set result.[[UnderlyingIterators]] to « iterated ».
    // 14. Return result.
    IteratorHelper::create(agent, Some(iterated), create_closure(limit), gc.into_nogc())
        .map(|result| result.into())
}

fn require_object<'a>(
    agent: &mut Agent,
    this_value: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, Object<'a>> {
    Object::try_from(this_value.unbind().bind(gc)).map_err(|_| {
        agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "'this' is not an object",
            gc,
        )
    })
}

/// Performs IteratorClose(iterated, ThrowCompletion(a newly created error)).
fn close_with_new_error<'gc>(
    agent: &mut Agent,
    iterator: Object,
    kind: ExceptionType,
    message: &'static str,
    gc: GcScope<'gc, '_>,
) -> JsError<'gc> {
    let error = agent
        .throw_exception_with_static_message(kind, message, gc.nogc())
        .unbind();
    iterator_close_with_error(agent, iterator, error, gc)
}

/// Returns the integer part of the number, or None if the number is not one of
/// those that can limit the number of values: NaN, negative, or finite and
/// greater than 2**53 - 1.
fn to_limit(number: f64) -> Option<Limit> {
    let integer = number.trunc();
    if integer == f64::INFINITY {
        Some(None)
    } else if (0.0..=SmallInteger::MAX as f64).contains(&integer) {
        Some(Some(integer as u64))
    } else {
        None
    }
}

/// Returns the number of elements that a chunk or window is to have, or else
/// the kind of error to throw.
fn to_size(agent: &mut Agent, size: Value) -> Result<u32, ExceptionType> {
    if !is_integral_number(agent, size) {
        return Err(ExceptionType::TypeError);
    }
    let size = Number::try_from(size).unwrap().into_f64(agent);
    if (1.0..=u32::MAX as f64).contains(&size) {
        Ok(size as u32)
    } else {
        Err(ExceptionType::RangeError)
    }
}
