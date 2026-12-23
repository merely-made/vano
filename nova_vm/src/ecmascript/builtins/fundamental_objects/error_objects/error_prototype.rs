// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinSetter, ExceptionType, JsResult, Object, PropertyKey, Realm, String, Value,
        builders::OrdinaryObjectBuilder, get, setter_that_ignores_prototype_properties, to_string,
    },
    engine::{Bindable, GcScope, Scopable},
};

pub(crate) struct ErrorPrototype;

struct ErrorPrototypeToString;

impl Builtin for ErrorPrototypeToString {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.toString;

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(ErrorPrototype::to_string);
}

struct ErrorPrototypeStack;

impl Builtin for ErrorPrototypeStack {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.stack;

    const KEY: Option<PropertyKey<'static>> = Some(BUILTIN_STRING_MEMORY.stack.to_property_key());

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(ErrorPrototype::get_stack);
}

impl BuiltinGetter for ErrorPrototypeStack {
    const GETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.get_stack;
}

impl BuiltinSetter for ErrorPrototypeStack {
    const SETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.set_stack;

    const SETTER_BEHAVIOUR: Behaviour = Behaviour::Regular(ErrorPrototype::set_stack);
}

impl ErrorPrototype {
    /// ### [20.5.3.4 Error.prototype.toString ( )](https://tc39.es/ecma262/#sec-error.prototype.tostring)
    fn to_string<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let this_value = this_value.bind(gc.nogc());
        // 1. Let O be the this value.
        // 2. If O is not an Object, throw a TypeError exception.
        let Ok(o) = Object::try_from(this_value) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        };
        let scoped_o = o.scope(agent, gc.nogc());
        // 3. Let name be ? Get(O, "name").
        let name = get(
            agent,
            o.unbind(),
            PropertyKey::from(BUILTIN_STRING_MEMORY.name),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        // 4. If name is undefined, set name to "Error"; otherwise set name to ? ToString(name).
        let name = if name.is_undefined() {
            None
        } else {
            Some(
                to_string(agent, name.unbind(), gc.reborrow())
                    .unbind()?
                    .scope(agent, gc.nogc()),
            )
        };
        // 5. Let msg be ? Get(O, "message").
        let msg = get(
            agent,
            scoped_o.get(agent),
            BUILTIN_STRING_MEMORY.message.into(),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        // 6. If msg is undefined, set msg to the empty String; otherwise set msg to ? ToString(msg).
        let msg = if msg.is_undefined() {
            String::EMPTY_STRING
        } else {
            to_string(agent, msg.unbind(), gc.reborrow())
                .unbind()?
                .bind(gc.nogc())
        };
        // No more GC can be triggered.
        let msg = msg.unbind();
        let gc = gc.into_nogc();
        let msg = msg.bind(gc);
        // 4. If name is undefined, set name to "Error"
        let name = name
            .map_or(BUILTIN_STRING_MEMORY.Error, |name| name.get(agent))
            .bind(gc);
        if name.is_empty_string() {
            // 7. If name is the empty String, return msg.
            Ok(msg.into())
        } else if msg.is_empty_string() {
            // 8. If msg is the empty String, return name.
            Ok(name.into())
        } else {
            // 9. Return the string-concatenation of name, the code unit 0x003A (COLON), the code unit 0x0020 (SPACE), and msg.
            let result = format!(
                "{}: {}",
                name.to_string_lossy_(agent),
                msg.to_string_lossy_(agent)
            );
            Ok(String::from_string(agent, result, gc).into())
        }
    }

    /// ### [get Error.prototype.stack](https://tc39.es/proposal-error-stack-accessor/#sec-get-error.prototype-stack)
    fn get_stack<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let E be the this value.
        // 2. If E is not an Object, throw a TypeError exception.
        let Ok(e) = Object::try_from(this_value.bind(gc)) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc,
            ));
        };
        // 3. If E does not have an [[ErrorData]] internal slot, return undefined.
        let Object::Error(e) = e else {
            return Ok(Value::Undefined);
        };
        // 4. Return an implementation-defined String that represents the stack
        //    trace of E.
        let stack = e.stack_string(agent);
        Ok(String::from_string(agent, stack, gc).into())
    }

    /// ### [set Error.prototype.stack](https://tc39.es/proposal-error-stack-accessor/#sec-set-error.prototype-stack)
    fn set_stack<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let v = arguments.get(0);
        // 1. Let E be the this value.
        // 2. If E is not an Object, throw a TypeError exception.
        if !this_value.is_object() {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "'this' is not an object",
                gc.into_nogc(),
            ));
        }
        // 3. If v is not a String, throw a TypeError exception.
        if !v.is_string() {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Error stack must be a string",
                gc.into_nogc(),
            ));
        }
        // 4. Perform ? SetterThatIgnoresPrototypeProperties(this value,
        //    %Error.prototype%, "stack", v).
        let error_prototype = agent.current_realm_record().intrinsics().error_prototype();
        setter_that_ignores_prototype_properties(
            agent,
            this_value,
            error_prototype.into(),
            BUILTIN_STRING_MEMORY.stack.into(),
            v,
            gc,
        )?;
        // 5. Return undefined.
        Ok(Value::Undefined)
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.error_prototype();
        let error_constructor = intrinsics.error();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(5)
            .with_prototype(object_prototype)
            .with_constructor_property(error_constructor)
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
                    .with_value(BUILTIN_STRING_MEMORY.Error.into())
                    .build()
            })
            .with_builtin_function_property::<ErrorPrototypeToString>()
            .with_builtin_function_getter_setter_property::<ErrorPrototypeStack>()
            .build();
    }
}
