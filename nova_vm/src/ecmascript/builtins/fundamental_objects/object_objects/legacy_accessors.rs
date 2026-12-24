// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ### [20.1.3.8 Object.prototype.\_\_proto\_\_](https://tc39.es/ecma262/#sec-object.prototype.__proto__)
//! ### [20.1.3.9 Legacy Object.prototype Accessor Methods](https://tc39.es/ecma262/#sec-legacy-object.prototype-accessor-methods)

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinSetter, ExceptionType, InternalMethods, JsResult, Object, PropertyDescriptor,
        PropertyKey, String, Value, define_property_or_throw, is_callable,
        require_object_coercible, throw_not_callable, to_object, to_property_key,
    },
    engine::{Bindable, GcScope, Scopable},
};

pub(super) struct ObjectPrototypeProto;
impl Builtin for ObjectPrototypeProto {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.__proto__;
    const KEY: Option<PropertyKey<'static>> =
        Some(BUILTIN_STRING_MEMORY.__proto__.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(get_proto);
}
impl BuiltinGetter for ObjectPrototypeProto {
    const GETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.get___proto__;
}
impl BuiltinSetter for ObjectPrototypeProto {
    const SETTER_NAME: String<'static> = BUILTIN_STRING_MEMORY.set___proto__;
    const SETTER_BEHAVIOUR: Behaviour = Behaviour::Regular(set_proto);
}

pub(super) struct ObjectPrototypeDefineGetter;
impl Builtin for ObjectPrototypeDefineGetter {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.__defineGetter__;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(define_getter);
}

pub(super) struct ObjectPrototypeDefineSetter;
impl Builtin for ObjectPrototypeDefineSetter {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.__defineSetter__;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(define_setter);
}

pub(super) struct ObjectPrototypeLookupGetter;
impl Builtin for ObjectPrototypeLookupGetter {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.__lookupGetter__;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(lookup_getter);
}

pub(super) struct ObjectPrototypeLookupSetter;
impl Builtin for ObjectPrototypeLookupSetter {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.__lookupSetter__;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(lookup_setter);
}

/// ### [20.1.3.8.1 get Object.prototype.\_\_proto\_\_](https://tc39.es/ecma262/#sec-get-object.prototype.__proto__)
fn get_proto<'gc>(
    agent: &mut Agent,
    this_value: Value,
    _arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    // 1. Let obj be ? ToObject(this value).
    let object = to_object(agent, this_value, gc.nogc())
        .unbind()?
        .bind(gc.nogc());
    // 2. Return ? obj.[[GetPrototypeOf]]().
    let prototype = object.unbind().internal_get_prototype_of(agent, gc)?;
    Ok(prototype.map_or(Value::Null, |prototype| prototype.into()))
}

/// ### [20.1.3.8.2 set Object.prototype.\_\_proto\_\_](https://tc39.es/ecma262/#sec-set-object.prototype.__proto__)
fn set_proto<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let proto = arguments.get(0).bind(gc.nogc());
    // 1. Let thisValue be the this value.
    // 2. Perform ? RequireObjectCoercible(thisValue).
    let this_value = require_object_coercible(agent, this_value, gc.nogc())
        .unbind()?
        .bind(gc.nogc());
    // 3. If proto is not an Object and proto is not null, return undefined.
    let proto = match Object::try_from(proto) {
        Ok(proto) => Some(proto),
        Err(_) if proto.is_null() => None,
        Err(_) => return Ok(Value::Undefined),
    };
    // 4. If thisValue is not an Object, return undefined.
    let Ok(object) = Object::try_from(this_value) else {
        return Ok(Value::Undefined);
    };
    // 5. Let status be ? thisValue.[[SetPrototypeOf]](proto).
    let status = object
        .unbind()
        .internal_set_prototype_of(agent, proto.unbind(), gc.reborrow())
        .unbind()?;
    // 6. If status is false, throw a TypeError exception.
    if !status {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Could not set prototype",
            gc.into_nogc(),
        ));
    }
    // 7. Return undefined.
    Ok(Value::Undefined)
}

/// ### [20.1.3.9.1 Object.prototype.\_\_defineGetter\_\_ ( key, getter )](https://tc39.es/ecma262/#sec-object.prototype.__defineGetter__)
fn define_getter<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    define_accessor(agent, this_value, arguments, Accessor::Getter, gc)
}

/// ### [20.1.3.9.2 Object.prototype.\_\_defineSetter\_\_ ( key, setter )](https://tc39.es/ecma262/#sec-object.prototype.__defineSetter__)
fn define_setter<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    define_accessor(agent, this_value, arguments, Accessor::Setter, gc)
}

/// ### [20.1.3.9.3 Object.prototype.\_\_lookupGetter\_\_ ( key )](https://tc39.es/ecma262/#sec-object.prototype.__lookupGetter__)
fn lookup_getter<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    lookup_accessor(agent, this_value, arguments, Accessor::Getter, gc)
}

/// ### [20.1.3.9.4 Object.prototype.\_\_lookupSetter\_\_ ( key )](https://tc39.es/ecma262/#sec-object.prototype.__lookupSetter__)
fn lookup_setter<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    lookup_accessor(agent, this_value, arguments, Accessor::Setter, gc)
}

#[derive(Clone, Copy)]
enum Accessor {
    Getter,
    Setter,
}

fn define_accessor<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    accessor: Accessor,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let key = arguments.get(0).bind(gc.nogc());
    // 1. Let obj be ? ToObject(this value).
    let object = to_object(agent, this_value, gc.nogc())
        .unbind()?
        .bind(gc.nogc());
    // 2. If IsCallable(getter) is false, throw a TypeError exception.
    let Some(function) = is_callable(agent, arguments.get(1), gc.nogc()) else {
        return Err(throw_not_callable(agent, gc.into_nogc()));
    };
    let object = object.scope(agent, gc.nogc());
    let function = function.scope(agent, gc.nogc());
    // 4. Let propertyKey be ? ToPropertyKey(key).
    let key = to_property_key(agent, key.unbind(), gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    // 3. Let propertyDesc be PropertyDescriptor { [[Getter]]: getter,
    //    [[Enumerable]]: true, [[Configurable]]: true }.
    let function = Some(Some(function.get(agent)));
    let mut descriptor = PropertyDescriptor {
        enumerable: Some(true),
        configurable: Some(true),
        ..Default::default()
    };
    match accessor {
        Accessor::Getter => descriptor.get = function,
        Accessor::Setter => descriptor.set = function,
    }
    // 5. Perform ? DefinePropertyOrThrow(obj, propertyKey, propertyDesc).
    define_property_or_throw(agent, object.get(agent), key.unbind(), descriptor, gc)?;
    // 6. Return undefined.
    Ok(Value::Undefined)
}

fn lookup_accessor<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    accessor: Accessor,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let key = arguments.get(0).bind(gc.nogc());
    // 1. Let obj be ? ToObject(this value).
    let mut object = to_object(agent, this_value, gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    // 2. Let propertyKey be ? ToPropertyKey(key).
    let key = to_property_key(agent, key.unbind(), gc.reborrow())
        .unbind()?
        .scope(agent, gc.nogc());
    // 3. Repeat,
    loop {
        // a. Let propertyDesc be ? obj.[[GetOwnProperty]](propertyKey).
        let descriptor = object
            .get(agent)
            .internal_get_own_property(agent, key.get(agent), gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        // b. If propertyDesc is not undefined, then
        if let Some(descriptor) = descriptor {
            // i. If IsAccessorDescriptor(propertyDesc) is true,
            //    return propertyDesc.[[Getter]].
            // ii. Return undefined.
            let function = match accessor {
                Accessor::Getter => descriptor.get,
                Accessor::Setter => descriptor.set,
            };
            let function = function.flatten().map(Value::from);
            return Ok(function.unwrap_or(Value::Undefined).unbind());
        }
        // c. Set obj to ? obj.[[GetPrototypeOf]]().
        let prototype = object
            .get(agent)
            .internal_get_prototype_of(agent, gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        // d. If obj is null, return undefined.
        let Some(prototype) = prototype else {
            return Ok(Value::Undefined);
        };
        // SAFETY: object is not shared.
        unsafe { object.replace(agent, prototype.unbind()) };
    }
}
