// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin,
        BuiltinIntrinsicConstructor, ExceptionType, Function, IteratorHelper,
        IteratorHelperClosure, JsResult, Object, PrimitiveHandling, ProtoIntrinsics, Realm, String,
        Value, builders::BuiltinFunctionBuilder, get_iterator_flattenable, get_object_method,
        is_callable, iterator_zip, iterator_zip_keyed, ordinary_create_from_constructor,
        ordinary_has_instance,
    },
    engine::{Bindable, GcScope, ScopableCollection},
    heap::{IntrinsicConstructorIndexes, WellKnownSymbols},
};

pub(crate) struct IteratorConstructor;
impl Builtin for IteratorConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.Iterator;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Constructor(IteratorConstructor::constructor);
}
impl BuiltinIntrinsicConstructor for IteratorConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::Iterator;
}

struct IteratorConcat;
impl Builtin for IteratorConcat {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.concat;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorConstructor::concat);
}

struct IteratorFrom;
impl Builtin for IteratorFrom {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.from;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorConstructor::from);
}

struct IteratorZipFunction;
impl Builtin for IteratorZipFunction {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.zip;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(iterator_zip);
}

struct IteratorZipKeyedFunction;
impl Builtin for IteratorZipKeyedFunction {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.zipKeyed;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(iterator_zip_keyed);
}

impl IteratorConstructor {
    fn constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        _args: ArgumentsList,
        new_target: Option<Object>,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is either undefined or the active function object, throw a TypeError exception.
        let Some(new_target) = new_target else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Iterator Constructor requires 'new'",
                gc.into_nogc(),
            ));
        };
        if new_target == agent.running_execution_context().function.unwrap().into() {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Iterator constructor can't be used directly",
                gc.into_nogc(),
            ));
        }

        // 2. Return ? OrdinaryCreateFromConstructor(NewTarget, "%Iterator.prototype%").
        ordinary_create_from_constructor(
            agent,
            Function::from_new_target(new_target.unbind()),
            ProtoIntrinsics::Iterator,
            gc,
        )
        .map(Into::into)
    }

    /// ### [Iterator.concat ( ...items )](https://tc39.es/ecma262/#sec-iterator.concat)
    fn concat<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let items = arguments.to_vec().scope(agent, gc.nogc());
        // 1. Let iterables be a new empty List.
        let mut open_methods = Vec::<Value>::with_capacity(arguments.len()).scope(agent, gc.nogc());
        // 2. For each element item of items, do
        for item in items.iter(agent) {
            // a. If item is not an Object, throw a TypeError exception.
            let Ok(item) = Object::try_from(item.get(gc.nogc())) else {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::TypeError,
                    "Value is not an object that can be iterated over",
                    gc.into_nogc(),
                ));
            };
            // b. Let method be ? GetMethod(item, %Symbol.iterator%).
            let method = get_object_method(
                agent,
                item.unbind(),
                WellKnownSymbols::Iterator.into(),
                gc.reborrow(),
            )
            .unbind()?
            .bind(gc.nogc());
            // c. If method is undefined, throw a TypeError exception.
            let Some(method) = method else {
                return Err(agent.throw_exception_with_static_message(
                    ExceptionType::TypeError,
                    "Iterator method cannot be undefined",
                    gc.into_nogc(),
                ));
            };
            // d. Append the Record { [[OpenMethod]]: method, [[Iterable]]: item } to iterables.
            open_methods.push(agent, method.into());
        }
        let gc = gc.into_nogc();
        let open_methods = open_methods.take(agent).bind(gc);
        let items = items.take(agent).bind(gc);
        let iterables = open_methods
            .into_iter()
            .zip(items)
            .rev()
            .map(|(open_method, iterable)| {
                (
                    is_callable(agent, open_method, gc).unwrap(),
                    Object::try_from(iterable).unwrap(),
                )
            })
            .collect();
        // 3. Let closure be a new Abstract Closure with no parameters that captures iterables [...]
        // 4. Let gen be CreateIteratorFromClosure(closure, "Iterator Helper", %IteratorHelperPrototype%, « [[UnderlyingIterators]] »).
        // 5. Set gen.[[UnderlyingIterators]] to a new empty List.
        // 6. Return gen.
        IteratorHelper::create(
            agent,
            None,
            IteratorHelperClosure::Concat {
                iterables,
                inner: None,
            },
            gc,
        )
        .map(|helper| helper.into())
    }

    /// ### [27.1.3.2.1 Iterator.from ( O )](https://tc39.es/ecma262/#sec-iterator.from)
    fn from<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let iteratorRecord be ? GetIteratorFlattenable(obj, iterate-string-primitives).
        let iterator_record = get_iterator_flattenable(
            agent,
            arguments.get(0),
            PrimitiveHandling::IterateStringPrimitives,
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        let iterator = iterator_record.iterator;
        let scoped_iterator_record = iterator_record.scope(agent, gc.nogc());
        // 2. Let hasInstance be ? OrdinaryHasInstance(%Iterator%, iteratorRecord.[[Iterator]]).
        let constructor = agent.current_realm_record().intrinsics().iterator();
        let has_instance =
            ordinary_has_instance(agent, constructor, iterator.unbind(), gc.reborrow()).unbind()?;
        let gc = gc.into_nogc();
        let iterator_record = scoped_iterator_record.get(agent).bind(gc);
        // 3. If hasInstance is true, then
        if has_instance {
            // a. Return iteratorRecord.[[Iterator]].
            return Ok(iterator_record.iterator.into());
        }
        // 4. Let wrapper be OrdinaryObjectCreate(%WrapForValidIteratorPrototype%, « [[Iterated]] »).
        // 5. Set wrapper.[[Iterated]] to iteratorRecord.
        // 6. Return wrapper.
        IteratorHelper::create(
            agent,
            Some(iterator_record),
            IteratorHelperClosure::Wrapper,
            gc,
        )
        .map(|wrapper| wrapper.into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let iterator_prototype = intrinsics.iterator_prototype();
        let function_prototype = intrinsics.function_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<IteratorConstructor>(agent, realm)
            .with_property_capacity(5)
            .with_prototype(function_prototype)
            .with_prototype_property(iterator_prototype.into())
            .with_builtin_function_property::<IteratorConcat>()
            .with_builtin_function_property::<IteratorFrom>()
            .with_builtin_function_property::<IteratorZipFunction>()
            .with_builtin_function_property::<IteratorZipKeyedFunction>()
            .build();
    }
}
