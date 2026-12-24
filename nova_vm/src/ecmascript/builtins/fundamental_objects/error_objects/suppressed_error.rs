// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin,
        BuiltinIntrinsicConstructor, Error, ErrorConstructor, ExceptionType, InternalMethods,
        JsResult, Object, PropertyDescriptor, Realm, String, Value,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
        unwrap_try,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable},
    heap::IntrinsicConstructorIndexes,
};

/// ### [20.5.8.1 The SuppressedError Constructor](https://tc39.es/ecma262/#sec-suppressederror-constructor)
pub(crate) struct SuppressedErrorConstructor;
impl Builtin for SuppressedErrorConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.SuppressedError;
    const LENGTH: u8 = 3;
    const BEHAVIOUR: Behaviour = Behaviour::Constructor(Self::constructor);
}
impl BuiltinIntrinsicConstructor for SuppressedErrorConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::SuppressedError;
}

impl SuppressedErrorConstructor {
    /// ### [20.5.8.1.1 SuppressedError ( error, suppressed, message )](https://tc39.es/ecma262/#sec-suppressederror)
    fn constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        arguments: ArgumentsList,
        new_target: Option<Object>,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let error = arguments.get(0).scope(agent, gc.nogc());
        let suppressed = arguments.get(1).scope(agent, gc.nogc());
        let message = arguments.get(2).bind(gc.nogc());
        // 1. If NewTarget is undefined, let newTarget be the active function object; else let newTarget be NewTarget.
        // 2. Let obj be ? OrdinaryCreateFromConstructor(newTarget, "%SuppressedError.prototype%", « [[ErrorData]] »).
        // 3. If message is not undefined, then
        // a. Let messageString be ? ToString(message).
        // b. Perform CreateNonEnumerableDataPropertyOrThrow(obj, "message", messageString).
        let obj = ErrorConstructor::base_constructor(
            agent,
            ExceptionType::SuppressedError,
            ArgumentsList::from_mut_slice(&mut [message.unbind()]),
            new_target,
            gc.reborrow(),
        )
        .unbind()?;
        let gc = gc.into_nogc();
        let obj = obj.bind(gc);
        // SAFETY: neither is shared.
        let (error, suppressed) = unsafe { (error.take(agent), suppressed.take(agent)) };
        // 4. Perform CreateNonEnumerableDataPropertyOrThrow(obj, "error", error).
        // 5. Perform CreateNonEnumerableDataPropertyOrThrow(obj, "suppressed", suppressed).
        define_errors(agent, obj, error, suppressed, gc);
        // 6. Return obj.
        Ok(obj.into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let error_constructor = intrinsics.error();
        let suppressed_error_prototype = intrinsics.suppressed_error_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<SuppressedErrorConstructor>(
            agent, realm,
        )
        .with_property_capacity(1)
        .with_prototype(error_constructor)
        .with_prototype_property(suppressed_error_prototype.into())
        .build();
    }
}

/// ### [20.5.8.3 Properties of the SuppressedError Prototype Object](https://tc39.es/ecma262/#sec-properties-of-the-suppressederror-prototype-object)
pub(crate) struct SuppressedErrorPrototype;
impl SuppressedErrorPrototype {
    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let suppressed_error_constructor = intrinsics.suppressed_error();
        let this = intrinsics.suppressed_error_prototype();
        let error_prototype = intrinsics.error_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_prototype(error_prototype)
            .with_property_capacity(3)
            .with_constructor_property(suppressed_error_constructor)
            .with_property(|builder| {
                builder
                    .with_enumerable(false)
                    .with_key(BUILTIN_STRING_MEMORY.message.into())
                    .with_value(String::EMPTY_STRING.into())
                    .build()
            })
            .with_property(|builder| {
                builder
                    .with_enumerable(false)
                    .with_key(BUILTIN_STRING_MEMORY.name.into())
                    .with_value(BUILTIN_STRING_MEMORY.SuppressedError.into())
                    .build()
            })
            .build();
    }
}

/// Creates the SuppressedError for an error that was thrown while a resource
/// was disposed because of an earlier error.
pub(crate) fn create_suppressed_error<'a>(
    agent: &mut Agent,
    error: Value,
    suppressed: Value,
    gc: NoGcScope<'a, '_>,
) -> Value<'a> {
    let obj = agent.create_exception_with_static_message(
        ExceptionType::SuppressedError,
        "An error was suppressed during disposal",
        gc,
    );
    let Value::Error(obj) = obj else {
        unreachable!()
    };
    define_errors(agent, obj, error, suppressed, gc);
    obj.into()
}

fn define_errors(
    agent: &mut Agent,
    obj: Error,
    error: Value,
    suppressed: Value,
    gc: NoGcScope<'_, '_>,
) {
    for (key, value) in [
        (BUILTIN_STRING_MEMORY.error, error),
        (BUILTIN_STRING_MEMORY.suppressed, suppressed),
    ] {
        unwrap_try(obj.try_define_own_property(
            agent,
            key.into(),
            PropertyDescriptor::non_enumerable_data_descriptor(value),
            None,
            gc,
        ));
    }
}
