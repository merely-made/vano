// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::disposable_stack::{adopt, defer, r#use};
use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinIntrinsic, BuiltinIntrinsicConstructor, DisposableStackKind, DisposeKind,
        ExceptionType, Function, JsResult, Object, PromiseCapability, PropertyKey, ProtoIntrinsics,
        Realm, String, Value,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        continue_async_disposal, ordinary_create_from_constructor, require_disposable_stack,
        require_pending_stack,
    },
    engine::{Bindable, GcScope, Scopable},
    heap::{IntrinsicConstructorIndexes, IntrinsicFunctionIndexes, WellKnownSymbols},
};

pub(crate) struct AsyncDisposableStackConstructor;
impl Builtin for AsyncDisposableStackConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.AsyncDisposableStack;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour =
        Behaviour::Constructor(AsyncDisposableStackConstructor::constructor);
}
impl BuiltinIntrinsicConstructor for AsyncDisposableStackConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::AsyncDisposableStack;
}

impl AsyncDisposableStackConstructor {
    /// ### [27.4.1.1 AsyncDisposableStack ( )](https://tc39.es/ecma262/#sec-asyncdisposablestack)
    fn constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        _arguments: ArgumentsList,
        new_target: Option<Object>,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        let Some(new_target) = new_target else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "AsyncDisposableStack constructor requires 'new'",
                gc.into_nogc(),
            ));
        };
        // 2. Let asyncDisposableStack be ? OrdinaryCreateFromConstructor(NewTarget, "%AsyncDisposableStack.prototype%", « [[AsyncDisposableState]], [[DisposableResourceStack]] »).
        // 3. Set asyncDisposableStack.[[AsyncDisposableState]] to pending.
        // 4. Set asyncDisposableStack.[[DisposableResourceStack]] to a new empty List.
        // 5. Return asyncDisposableStack.
        ordinary_create_from_constructor(
            agent,
            Function::from_new_target(new_target.unbind()),
            ProtoIntrinsics::AsyncDisposableStack,
            gc,
        )
        .map(Into::into)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let async_disposable_stack_prototype = intrinsics.async_disposable_stack_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<AsyncDisposableStackConstructor>(
            agent, realm,
        )
        .with_property_capacity(1)
        .with_prototype_property(async_disposable_stack_prototype.into())
        .build();
    }
}

/// ### [27.4.3 Properties of the AsyncDisposableStack Prototype Object](https://tc39.es/ecma262/#sec-properties-of-the-asyncdisposablestack-prototype-object)
pub(crate) struct AsyncDisposableStackPrototype;

struct AsyncDisposableStackPrototypeAdopt;
impl Builtin for AsyncDisposableStackPrototypeAdopt {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.adopt;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncDisposableStackPrototype::adopt);
}
struct AsyncDisposableStackPrototypeDefer;
impl Builtin for AsyncDisposableStackPrototypeDefer {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.defer;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncDisposableStackPrototype::defer);
}
struct AsyncDisposableStackPrototypeDisposeAsync;
impl Builtin for AsyncDisposableStackPrototypeDisposeAsync {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.disposeAsync;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncDisposableStackPrototype::dispose_async);
}
impl BuiltinIntrinsic for AsyncDisposableStackPrototypeDisposeAsync {
    const INDEX: IntrinsicFunctionIndexes =
        IntrinsicFunctionIndexes::AsyncDisposableStackPrototypeDisposeAsync;
}
struct AsyncDisposableStackPrototypeGetDisposed;
impl Builtin for AsyncDisposableStackPrototypeGetDisposed {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.get_disposed;
    const KEY: Option<PropertyKey<'static>> =
        Some(BUILTIN_STRING_MEMORY.disposed.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncDisposableStackPrototype::get_disposed);
}
impl BuiltinGetter for AsyncDisposableStackPrototypeGetDisposed {}
struct AsyncDisposableStackPrototypeMove;
impl Builtin for AsyncDisposableStackPrototypeMove {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#move;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncDisposableStackPrototype::r#move);
}
struct AsyncDisposableStackPrototypeUse;
impl Builtin for AsyncDisposableStackPrototypeUse {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#use;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(AsyncDisposableStackPrototype::r#use);
}

impl AsyncDisposableStackPrototype {
    /// ### [27.4.3.1 AsyncDisposableStack.prototype.adopt ( value, onDisposeAsync )](https://tc39.es/ecma262/#sec-asyncdisposablestack.prototype.adopt)
    fn adopt<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        adopt(
            agent,
            this_value,
            arguments,
            DisposableStackKind::Async,
            DisposeKind::Async,
            gc,
        )
    }

    /// ### [27.4.3.3 AsyncDisposableStack.prototype.defer ( onDisposeAsync )](https://tc39.es/ecma262/#sec-asyncdisposablestack.prototype.defer)
    fn defer<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        defer(
            agent,
            this_value,
            arguments,
            DisposableStackKind::Async,
            DisposeKind::Async,
            gc,
        )
    }

    /// ### [27.4.3.4 AsyncDisposableStack.prototype.disposeAsync ( )](https://tc39.es/ecma262/#sec-asyncdisposablestack.prototype.disposeAsync)
    fn dispose_async<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let this_value = this_value.bind(gc.nogc());
        let capability = PromiseCapability::new(agent, gc.nogc());
        let promise = capability.promise();
        // 1. Let asyncDisposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        let async_disposable_stack = match require_disposable_stack(
            agent,
            this_value,
            DisposableStackKind::Async,
            gc.nogc(),
        ) {
            Ok(stack) => stack,
            Err(error) => {
                capability.reject(agent, error.value(), gc.nogc());
                return Ok(promise.unbind().bind(gc.into_nogc()).into());
            }
        };
        let promise = promise.scope(agent, gc.nogc());
        if async_disposable_stack.is_disposed(agent) {
            // 3. If asyncDisposableStack.[[AsyncDisposableState]] is disposed, return undefined.
            capability
                .unbind()
                .resolve(agent, Value::Undefined, gc.reborrow());
        } else {
            // 4. Set asyncDisposableStack.[[AsyncDisposableState]] to disposed.
            // 5. Return ? DisposeResources(asyncDisposableStack.[[DisposableResourceStack]], NormalCompletion(undefined)).
            async_disposable_stack.begin_async_disposal(agent, capability);
            continue_async_disposal(agent, async_disposable_stack.unbind(), gc.reborrow());
        }
        // SAFETY: promise is not shared.
        Ok(unsafe { promise.take(agent) }.bind(gc.into_nogc()).into())
    }

    /// ### [27.4.3.5 get AsyncDisposableStack.prototype.disposed](https://tc39.es/ecma262/#sec-get-asyncdisposablestack.prototype.disposed)
    fn get_disposed<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let asyncDisposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        // 3. If asyncDisposableStack.[[AsyncDisposableState]] is disposed, return true.
        // 4. Return false.
        require_disposable_stack(
            agent,
            this_value,
            DisposableStackKind::Async,
            gc.into_nogc(),
        )
        .map(|stack| stack.is_disposed(agent).into())
    }

    /// ### [27.4.3.6 AsyncDisposableStack.prototype.move ( )](https://tc39.es/ecma262/#sec-asyncdisposablestack.prototype.move)
    fn r#move<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let asyncDisposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        // 3. If asyncDisposableStack.[[AsyncDisposableState]] is disposed, throw a ReferenceError exception.
        let gc = gc.into_nogc();
        require_pending_stack(agent, this_value, DisposableStackKind::Async, gc)
            .map(|stack| stack.move_resources(agent, gc).into())
    }

    /// ### [27.4.3.7 AsyncDisposableStack.prototype.use ( value )](https://tc39.es/ecma262/#sec-asyncdisposablestack.prototype.use)
    fn r#use<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        r#use(
            agent,
            this_value,
            arguments,
            DisposableStackKind::Async,
            DisposeKind::Async,
            gc,
        )
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let async_disposable_stack_constructor = intrinsics.async_disposable_stack();
        let dispose_async = intrinsics.async_disposable_stack_prototype_dispose_async();
        let this = intrinsics.async_disposable_stack_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(9)
            .with_prototype(object_prototype)
            .with_builtin_function_property::<AsyncDisposableStackPrototypeAdopt>()
            .with_constructor_property(async_disposable_stack_constructor)
            .with_builtin_function_property::<AsyncDisposableStackPrototypeDefer>()
            .with_builtin_intrinsic_function_property::<AsyncDisposableStackPrototypeDisposeAsync>()
            .with_builtin_function_getter_property::<AsyncDisposableStackPrototypeGetDisposed>()
            .with_builtin_function_property::<AsyncDisposableStackPrototypeMove>()
            .with_builtin_function_property::<AsyncDisposableStackPrototypeUse>()
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::AsyncDispose.into())
                    .with_value(dispose_async.into())
                    .with_enumerable(AsyncDisposableStackPrototypeDisposeAsync::ENUMERABLE)
                    .with_configurable(AsyncDisposableStackPrototypeDisposeAsync::CONFIGURABLE)
                    .build()
            })
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.AsyncDisposableStack.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}
