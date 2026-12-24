// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinIntrinsic, BuiltinIntrinsicConstructor, DisposableResource, DisposableStackKind,
        DisposeKind, ExceptionType, Function, JsResult, Object, PropertyKey, ProtoIntrinsics,
        Realm, String, Value, add_disposable_resource,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        dispose_resources, is_callable, ordinary_create_from_constructor, require_disposable_stack,
        require_pending_stack, throw_not_callable,
    },
    engine::{Bindable, GcScope, Scopable},
    heap::{IntrinsicConstructorIndexes, IntrinsicFunctionIndexes, WellKnownSymbols},
};

pub(crate) struct DisposableStackConstructor;
impl Builtin for DisposableStackConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.DisposableStack;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Constructor(DisposableStackConstructor::constructor);
}
impl BuiltinIntrinsicConstructor for DisposableStackConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::DisposableStack;
}

impl DisposableStackConstructor {
    /// ### [27.3.1.1 DisposableStack ( )](https://tc39.es/ecma262/#sec-disposablestack)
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
                "DisposableStack constructor requires 'new'",
                gc.into_nogc(),
            ));
        };
        // 2. Let disposableStack be ? OrdinaryCreateFromConstructor(NewTarget, "%DisposableStack.prototype%", « [[DisposableState]], [[DisposableResourceStack]] »).
        // 3. Set disposableStack.[[DisposableState]] to pending.
        // 4. Set disposableStack.[[DisposableResourceStack]] to a new empty List.
        // 5. Return disposableStack.
        ordinary_create_from_constructor(
            agent,
            Function::from_new_target(new_target.unbind()),
            ProtoIntrinsics::DisposableStack,
            gc,
        )
        .map(Into::into)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let disposable_stack_prototype = intrinsics.disposable_stack_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<DisposableStackConstructor>(
            agent, realm,
        )
        .with_property_capacity(1)
        .with_prototype_property(disposable_stack_prototype.into())
        .build();
    }
}

/// ### [27.3.3 Properties of the DisposableStack Prototype Object](https://tc39.es/ecma262/#sec-properties-of-the-disposablestack-prototype-object)
pub(crate) struct DisposableStackPrototype;

struct DisposableStackPrototypeAdopt;
impl Builtin for DisposableStackPrototypeAdopt {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.adopt;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(DisposableStackPrototype::adopt);
}
struct DisposableStackPrototypeDefer;
impl Builtin for DisposableStackPrototypeDefer {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.defer;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(DisposableStackPrototype::defer);
}
struct DisposableStackPrototypeDispose;
impl Builtin for DisposableStackPrototypeDispose {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.dispose;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(DisposableStackPrototype::dispose);
}
impl BuiltinIntrinsic for DisposableStackPrototypeDispose {
    const INDEX: IntrinsicFunctionIndexes =
        IntrinsicFunctionIndexes::DisposableStackPrototypeDispose;
}
struct DisposableStackPrototypeGetDisposed;
impl Builtin for DisposableStackPrototypeGetDisposed {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.get_disposed;
    const KEY: Option<PropertyKey<'static>> =
        Some(BUILTIN_STRING_MEMORY.disposed.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(DisposableStackPrototype::get_disposed);
}
impl BuiltinGetter for DisposableStackPrototypeGetDisposed {}
struct DisposableStackPrototypeMove;
impl Builtin for DisposableStackPrototypeMove {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#move;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(DisposableStackPrototype::r#move);
}
struct DisposableStackPrototypeUse;
impl Builtin for DisposableStackPrototypeUse {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#use;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(DisposableStackPrototype::r#use);
}

impl DisposableStackPrototype {
    /// ### [27.3.3.1 DisposableStack.prototype.adopt ( value, onDispose )](https://tc39.es/ecma262/#sec-disposablestack.prototype.adopt)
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
            DisposableStackKind::Sync,
            DisposeKind::Sync,
            gc,
        )
    }

    /// ### [27.3.3.3 DisposableStack.prototype.defer ( onDispose )](https://tc39.es/ecma262/#sec-disposablestack.prototype.defer)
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
            DisposableStackKind::Sync,
            DisposeKind::Sync,
            gc,
        )
    }

    /// ### [27.3.3.4 DisposableStack.prototype.dispose ( )](https://tc39.es/ecma262/#sec-disposablestack.prototype.dispose)
    fn dispose<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let disposable_stack =
            require_disposable_stack(agent, this_value, DisposableStackKind::Sync, gc.nogc())
                .unbind()?
                .bind(gc.nogc());
        // 3. If disposableStack.[[DisposableState]] is disposed, return undefined.
        if disposable_stack.is_disposed(agent) {
            return Ok(Value::Undefined);
        }
        // 4. Set disposableStack.[[DisposableState]] to disposed.
        disposable_stack.begin_disposal(agent, None);
        // 5. Return ? DisposeResources(disposableStack.[[DisposableResourceStack]], NormalCompletion(undefined)).
        let disposable_stack = disposable_stack.scope(agent, gc.nogc());
        let awaited = dispose_resources(agent, &disposable_stack, gc.reborrow());
        debug_assert!(awaited.is_none());
        // SAFETY: disposable_stack is not shared.
        unsafe { disposable_stack.take(agent) }
            .end_disposal(agent, gc.into_nogc())
            .map(|_| Value::Undefined)
    }

    /// ### [27.3.3.5 get DisposableStack.prototype.disposed](https://tc39.es/ecma262/#sec-get-disposablestack.prototype.disposed)
    fn get_disposed<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        // 3. If disposableStack.[[DisposableState]] is disposed, return true.
        // 4. Return false.
        require_disposable_stack(agent, this_value, DisposableStackKind::Sync, gc.into_nogc())
            .map(|stack| stack.is_disposed(agent).into())
    }

    /// ### [27.3.3.6 DisposableStack.prototype.move ( )](https://tc39.es/ecma262/#sec-disposablestack.prototype.move)
    fn r#move<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
        let gc = gc.into_nogc();
        require_pending_stack(agent, this_value, DisposableStackKind::Sync, gc)
            .map(|stack| stack.move_resources(agent, gc).into())
    }

    /// ### [27.3.3.7 DisposableStack.prototype.use ( value )](https://tc39.es/ecma262/#sec-disposablestack.prototype.use)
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
            DisposableStackKind::Sync,
            DisposeKind::Sync,
            gc,
        )
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let disposable_stack_constructor = intrinsics.disposable_stack();
        let dispose = intrinsics.disposable_stack_prototype_dispose();
        let this = intrinsics.disposable_stack_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(9)
            .with_prototype(object_prototype)
            .with_builtin_function_property::<DisposableStackPrototypeAdopt>()
            .with_constructor_property(disposable_stack_constructor)
            .with_builtin_function_property::<DisposableStackPrototypeDefer>()
            .with_builtin_intrinsic_function_property::<DisposableStackPrototypeDispose>()
            .with_builtin_function_getter_property::<DisposableStackPrototypeGetDisposed>()
            .with_builtin_function_property::<DisposableStackPrototypeMove>()
            .with_builtin_function_property::<DisposableStackPrototypeUse>()
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::Dispose.into())
                    .with_value(dispose.into())
                    .with_enumerable(DisposableStackPrototypeDispose::ENUMERABLE)
                    .with_configurable(DisposableStackPrototypeDispose::CONFIGURABLE)
                    .build()
            })
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.DisposableStack.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}

/// Steps of the `adopt` methods of both kinds of stacks.
pub(super) fn adopt<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    kind: DisposableStackKind,
    dispose_kind: DisposeKind,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    let value = arguments.get(0).bind(gc);
    let on_dispose = arguments.get(1).bind(gc);
    // 1. Let disposableStack be the this value.
    // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
    // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
    let disposable_stack = require_pending_stack(agent, this_value, kind, gc)?;
    // 4. If IsCallable(onDispose) is false, throw a TypeError exception.
    let Some(on_dispose) = is_callable(agent, on_dispose, gc) else {
        return Err(throw_not_callable(agent, gc));
    };
    // 5. Let closure be a new Abstract Closure with no parameters that captures value and onDispose and performs the following steps when called:
    // a. Return ? Call(onDispose, undefined, « value »).
    // 6. Let func be CreateBuiltinFunction(closure, 0, "", « »).
    // 7. Perform ! AddDisposableResource(disposableStack.[[DisposableResourceStack]], undefined, sync-dispose, func).
    disposable_stack.push(
        agent,
        DisposableResource::adopted(value, on_dispose, dispose_kind),
    );
    // 8. Return value.
    Ok(value)
}

/// Steps of the `defer` methods of both kinds of stacks.
pub(super) fn defer<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    kind: DisposableStackKind,
    dispose_kind: DisposeKind,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    let on_dispose = arguments.get(0).bind(gc);
    // 1. Let disposableStack be the this value.
    // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
    // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
    let disposable_stack = require_pending_stack(agent, this_value, kind, gc)?;
    // 4. If IsCallable(onDispose) is false, throw a TypeError exception.
    let Some(on_dispose) = is_callable(agent, on_dispose, gc) else {
        return Err(throw_not_callable(agent, gc));
    };
    // 5. Perform ! AddDisposableResource(disposableStack.[[DisposableResourceStack]], undefined, sync-dispose, onDispose).
    disposable_stack.push(
        agent,
        DisposableResource::deferred(on_dispose, dispose_kind),
    );
    // 6. Return undefined.
    Ok(Value::Undefined)
}

/// Steps of the `use` methods of both kinds of stacks.
pub(super) fn r#use<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    kind: DisposableStackKind,
    dispose_kind: DisposeKind,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let value = arguments.get(0).bind(gc.nogc());
    // 1. Let disposableStack be the this value.
    // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
    // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
    let disposable_stack = require_pending_stack(agent, this_value, kind, gc.nogc())
        .unbind()?
        .bind(gc.nogc());
    let scoped_value = value.scope(agent, gc.nogc());
    // 4. Perform ? AddDisposableResource(disposableStack.[[DisposableResourceStack]], value, sync-dispose).
    add_disposable_resource(
        agent,
        disposable_stack.unbind(),
        value.unbind(),
        dispose_kind,
        gc.reborrow(),
    )
    .unbind()?;
    // 5. Return value.
    // SAFETY: scoped_value is not shared.
    Ok(unsafe { scoped_value.take(agent) }.bind(gc.into_nogc()))
}
