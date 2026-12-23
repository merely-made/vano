// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [28.4 Module Source Objects](https://tc39.es/proposal-source-phase-imports/#sec-module-source-objects)
//!
//! Module Source Objects represent modules in their source import phase,
//! which are not linked, instantiated or executed. Hosts define the kinds of
//! them that exist, with prototypes that inherit from
//! %AbstractModuleSource%.prototype.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinIntrinsicConstructor, ExceptionType, JsResult, Object, PropertyKey, Realm, String,
        Value,
        builders::{BuiltinFunctionBuilder, OrdinaryObjectBuilder},
    },
    engine::{Bindable, GcScope},
    heap::{IntrinsicConstructorIndexes, WellKnownSymbols},
};

pub(crate) struct AbstractModuleSourceConstructor;
impl Builtin for AbstractModuleSourceConstructor {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.AbstractModuleSource;

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Constructor(Self::constructor);
}
impl BuiltinIntrinsicConstructor for AbstractModuleSourceConstructor {
    const INDEX: IntrinsicConstructorIndexes = IntrinsicConstructorIndexes::AbstractModuleSource;
}

impl AbstractModuleSourceConstructor {
    /// ### [28.4.1.1 %AbstractModuleSource% ( )](https://tc39.es/proposal-source-phase-imports/#sec-%abstractmodulesource%)
    fn constructor<'gc>(
        agent: &mut Agent,
        _this_value: Value,
        _arguments: ArgumentsList,
        _new_target: Option<Object>,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Throw a TypeError exception.
        Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Abstract class AbstractModuleSource not directly constructable",
            gc.into_nogc(),
        ))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let abstract_module_source_prototype = intrinsics.abstract_module_source_prototype();

        BuiltinFunctionBuilder::new_intrinsic_constructor::<Self>(agent, realm)
            .with_property_capacity(1)
            .with_prototype_property(abstract_module_source_prototype.into())
            .build();
    }
}

pub(crate) struct AbstractModuleSourcePrototype;

struct AbstractModuleSourcePrototypeGetToStringTag;
impl Builtin for AbstractModuleSourcePrototypeGetToStringTag {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.get__Symbol_toStringTag_;
    const KEY: Option<PropertyKey<'static>> = Some(WellKnownSymbols::ToStringTag.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour =
        Behaviour::Regular(AbstractModuleSourcePrototype::get_to_string_tag);
}
impl BuiltinGetter for AbstractModuleSourcePrototypeGetToStringTag {}

impl AbstractModuleSourcePrototype {
    /// ### [28.4.3.2 get %AbstractModuleSource%.prototype \[ %Symbol.toStringTag% \]](https://tc39.es/proposal-source-phase-imports/#sec-get-%abstractmodulesource%.prototype-%symbol.tostringtag%)
    fn get_to_string_tag<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let O be the this value.
        // 2. If O is not an Object, return undefined.
        let Ok(o) = Object::try_from(this_value.bind(gc)) else {
            return Ok(Value::Undefined);
        };
        // 3. Let module be HostGetModuleSourceModuleRecord(O).
        // 4. If module is NOT-A-SOURCE, return undefined.
        // 5. Let name be module.GetModuleSourceKind().
        // 6. Assert: name is a String.
        // 7. Return name.
        Ok(agent
            .host_hooks
            .get_module_source_kind(agent, o, gc)
            .map_or(Value::Undefined, |name| name.into()))
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.abstract_module_source_prototype();
        let abstract_module_source = intrinsics.abstract_module_source();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(2)
            .with_prototype(object_prototype)
            .with_constructor_property(abstract_module_source)
            .with_builtin_function_getter_property::<AbstractModuleSourcePrototypeGetToStringTag>()
            .build();
    }
}
