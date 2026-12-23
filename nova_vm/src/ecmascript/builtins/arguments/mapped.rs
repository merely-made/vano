// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::collections::TryReserveError;

use crate::{
    ecmascript::{
        Agent, Function, FunctionEnvironment, InternalMethods, InternalSlots, JsResult, Object,
        OrdinaryObject, PropertyDescriptor, PropertyKey, PropertyLookupCache, PropertyOffset,
        ScopedArgumentsList, SetAtOffsetProps, SetResult, String, TryError, TryGetResult,
        TryResult, Value, object_handle, ordinary_define_own_property, ordinary_delete,
        ordinary_get, ordinary_get_own_property, ordinary_set, ordinary_set_at_offset,
        ordinary_try_get, ordinary_try_set,
    },
    engine::{Bindable, GcScope, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapMarkAndSweep, HeapSweepWeakReference, WorkQueues, arena_vec_access,
    },
};

use super::{UnmappedArguments, create_arguments_properties};

/// ### [10.4.4 Arguments Exotic Objects](https://tc39.es/ecma262/#sec-arguments-exotic-objects)
///
/// Most ECMAScript functions make an arguments object available to their code.
/// Depending upon the characteristics of the function definition, its arguments
/// object is either an ordinary object or an arguments exotic object.
///
/// This is the exotic object version of arguments: its array index properties
/// share their values with the parameters of the function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct MappedArguments<'a>(BaseIndex<'a, MappedArgumentsRecord<'static>>);
object_handle!(MappedArguments);
arena_vec_access!(MappedArguments, 'a, MappedArgumentsRecord, mapped_arguments);

#[derive(Debug, Clone)]
pub(crate) struct MappedArgumentsRecord<'a> {
    /// Ordinary object that holds the properties.
    ///
    /// The value that it has for a mapped property is out of date, and must not
    /// be used.
    properties: OrdinaryObject<'a>,
    /// Environment Record that has the bindings of the parameters.
    environment: FunctionEnvironment<'a>,
    /// ### \[\[ParameterMap]]
    ///
    /// The parameter that each array index property is mapped to, if any.
    parameter_map: Box<[Option<String<'a>>]>,
}
bindable_handle!(MappedArgumentsRecord);

/// ### [10.4.4.7 CreateMappedArgumentsObject ( func, formals, argumentsList, env )](https://tc39.es/ecma262/#sec-createmappedargumentsobject)
///
/// The abstract operation CreateMappedArgumentsObject takes arguments func (an
/// Object), formals (a Parse Node), argumentsList (a List of ECMAScript
/// language values), and env (an Environment Record) and returns an arguments
/// exotic object.
///
/// Instead of formals this takes the parameter that each index is mapped to.
/// If two parameters have the same name, then only the last one is mapped.
pub(crate) fn create_mapped_arguments_object<'a, 'b>(
    agent: &mut Agent,
    func: Function,
    mut parameter_map: Vec<Option<String>>,
    arguments_list: &ScopedArgumentsList<'b>,
    env: FunctionEnvironment,
    gc: NoGcScope<'a, 'b>,
) -> Result<Object<'a>, TryReserveError> {
    // 1. Assert: formals does not contain a rest parameter, any binding
    //    patterns, or any initializers. It may contain duplicate identifiers.
    let properties = create_arguments_properties(agent, arguments_list, Some(func), gc)?;
    // 19. Repeat, while index ≥ 0,
    // b. If mappedNames does not contain name, then
    // ii. If index < len, then
    parameter_map.truncate(arguments_list.len(agent));
    if parameter_map.iter().all(|name| name.is_none()) {
        // OPTIMISATION: Without mapped properties an arguments exotic object
        // is no different from an ordinary object.
        return Ok(UnmappedArguments(properties).into());
    }
    // 22. Return obj.
    let obj: MappedArguments = agent.heap.create(MappedArgumentsRecord {
        properties: properties.unbind(),
        environment: env.unbind(),
        parameter_map: parameter_map.unbind().into_boxed_slice(),
    });
    Ok(obj.bind(gc).into())
}

impl<'a> MappedArguments<'a> {
    /// Returns the parameter that the property is mapped to.
    fn get_mapped_parameter(self, agent: &Agent, property_key: PropertyKey) -> Option<String<'a>> {
        let PropertyKey::Integer(index) = property_key else {
            return None;
        };
        let index = usize::try_from(index.into_i64()).ok()?;
        *self.get(agent).parameter_map.get(index)?
    }

    /// Returns the value of the parameter that the property is mapped to.
    fn get_mapped_value(self, agent: &Agent, property_key: PropertyKey) -> Option<Value<'a>> {
        let name = self.get_mapped_parameter(agent, property_key)?;
        Some(self.get(agent).environment.get_parameter_value(agent, name))
    }

    /// Sets the value of the parameter that the property is mapped to. Returns
    /// false if it is not mapped.
    fn set_mapped_value(self, agent: &mut Agent, property_key: PropertyKey, value: Value) -> bool {
        let Some(name) = self.get_mapped_parameter(agent, property_key) else {
            return false;
        };
        self.get(agent)
            .environment
            .set_parameter_value(agent, name, value);
        true
    }

    /// Ends the correspondence between the property and its parameter.
    fn remove_mapping(self, agent: &mut Agent, property_key: PropertyKey) {
        if self.get_mapped_parameter(agent, property_key).is_some()
            && let PropertyKey::Integer(index) = property_key
        {
            self.get_mut(agent).parameter_map[index.into_i64() as usize] = None;
        }
    }
}

impl<'a> InternalSlots<'a> for MappedArguments<'a> {
    #[inline(always)]
    fn get_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        Some(self.get(agent).properties.unbind())
    }

    #[inline(always)]
    fn set_backing_object(self, _agent: &mut Agent, _backing_object: OrdinaryObject<'static>) {
        unreachable!();
    }

    #[inline(always)]
    fn create_backing_object(self, _: &mut Agent) -> OrdinaryObject<'static> {
        unreachable!();
    }
}

impl<'a> InternalMethods<'a> for MappedArguments<'a> {
    /// ### [10.4.4.1 \[\[GetOwnProperty]] ( P )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-getownproperty-p)
    fn try_get_own_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, Option<PropertyDescriptor<'gc>>> {
        // 1. Let desc be OrdinaryGetOwnProperty(args, P).
        let properties = self.get(agent).properties;
        let desc =
            ordinary_get_own_property(agent, self.into(), properties, property_key, cache, gc);
        // 2. If desc is undefined, return undefined.
        let Some(mut desc) = desc else {
            return TryResult::Continue(None);
        };
        // 3. Let map be args.[[ParameterMap]].
        // 4. Let isMapped be ! HasOwnProperty(map, P).
        // 5. If isMapped is true, then
        if let Some(value) = self.get_mapped_value(agent, property_key) {
            // a. Set desc.[[Value]] to ! Get(map, P).
            desc.value = Some(value.bind(gc));
        }
        // 6. Return desc.
        TryResult::Continue(Some(desc))
    }

    /// ### [10.4.4.2 \[\[DefineOwnProperty]] ( P, Desc )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-defineownproperty-p-desc)
    fn try_define_own_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        property_descriptor: PropertyDescriptor,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, bool> {
        let desc = property_descriptor;
        // 1. Let map be args.[[ParameterMap]].
        // 2. Let isMapped be ! HasOwnProperty(map, P).
        let mapped_value = self.get_mapped_value(agent, property_key);
        // 3. Let newArgDesc be Desc.
        let mut new_arg_desc = desc.clone();
        // 4. If isMapped is true and IsDataDescriptor(Desc) is true, then
        // a. If Desc does not have a [[Value]] field, Desc has a [[Writable]]
        //    field, and Desc.[[Writable]] is false, then
        if desc.value.is_none() && desc.writable == Some(false) {
            // i. Set newArgDesc to a copy of Desc.
            // ii. Set newArgDesc.[[Value]] to ! Get(map, P).
            new_arg_desc.value = mapped_value;
        }
        // 5. If ! OrdinaryDefineOwnProperty(args, P, newArgDesc) is false,
        //    return false.
        let properties = self.get(agent).properties;
        let result = ordinary_define_own_property(
            agent,
            self.into(),
            properties,
            property_key,
            new_arg_desc,
            cache,
            gc,
        );
        match result {
            Ok(true) => {}
            Ok(false) => return TryResult::Continue(false),
            Err(err) => return TryError::Err(err).into(),
        }
        // 6. If isMapped is true, then
        if mapped_value.is_some() {
            // b.i. If Desc has a [[Value]] field, then
            if let Some(value) = desc.value {
                // 1. Assert: The following Set will succeed, since formal
                //    parameters mapped by arguments objects are always
                //    writable.
                // 2. Perform ! Set(map, P, Desc.[[Value]], false).
                self.set_mapped_value(agent, property_key, value);
            }
            // a. If IsAccessorDescriptor(Desc) is true, then
            // b.ii. If Desc has a [[Writable]] field and Desc.[[Writable]] is
            //       false, then
            if desc.is_accessor_descriptor() || desc.writable == Some(false) {
                // 1. Perform ! map.[[Delete]](P).
                self.remove_mapping(agent, property_key);
            }
        }
        // 7. Return true.
        TryResult::Continue(true)
    }

    /// ### [10.4.4.3 \[\[Get]] ( P, Receiver )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-get-p-receiver)
    fn try_get<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        receiver: Value,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, TryGetResult<'gc>> {
        // 1. Let map be args.[[ParameterMap]].
        // 2. Let isMapped be ! HasOwnProperty(map, P).
        // 4. Else,
        if let Some(value) = self.get_mapped_value(agent, property_key) {
            // a. Assert: map contains a formal parameter mapping for P.
            // b. Return ! Get(map, P).
            return TryGetResult::Value(value.bind(gc)).into();
        }
        // 3. If isMapped is false, then
        // a. Return ? OrdinaryGet(args, P, Receiver).
        let properties = self.get(agent).properties;
        ordinary_try_get(
            agent,
            self.into(),
            Some(properties),
            property_key,
            receiver,
            cache,
            gc,
        )
    }

    /// ### [10.4.4.3 \[\[Get]] ( P, Receiver )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-get-p-receiver)
    fn internal_get<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        receiver: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        if let Some(value) = self.get_mapped_value(agent, property_key) {
            return Ok(value.unbind());
        }
        let properties = self.get(agent).properties;
        ordinary_get(agent, properties.unbind(), property_key, receiver, gc)
    }

    /// ### [10.4.4.4 \[\[Set]] ( P, V, Receiver )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-set-p-v-receiver)
    fn try_set<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        value: Value,
        receiver: Value,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, SetResult<'gc>> {
        // 1. If SameValue(args, Receiver) is false, then
        // a. Let isMapped be false.
        // 2. Else,
        // a. Let map be args.[[ParameterMap]].
        // b. Let isMapped be ! HasOwnProperty(map, P).
        // 3. If isMapped is true, then
        // a. Assert: The following Set will succeed, since formal parameters
        //    mapped by arguments objects are always writable.
        // b. Perform ! Set(map, P, V, false).
        if Value::from(self) == receiver && self.set_mapped_value(agent, property_key, value) {
            // OPTIMISATION: The only thing left to do for OrdinarySet is to
            // set the value once more, as mapped properties are writable data
            // properties.
            return SetResult::Done.into();
        }
        // 4. Return ? OrdinarySet(args, P, V, Receiver).
        ordinary_try_set(agent, self, property_key, value, receiver, cache, gc)
    }

    /// ### [10.4.4.4 \[\[Set]] ( P, V, Receiver )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-set-p-v-receiver)
    fn internal_set<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        value: Value,
        receiver: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        if Value::from(self) == receiver && self.set_mapped_value(agent, property_key, value) {
            return Ok(true);
        }
        ordinary_set(agent, self.into(), property_key, value, receiver, gc)
    }

    /// ### [10.4.4.5 \[\[Delete]] ( P )](https://tc39.es/ecma262/#sec-arguments-exotic-objects-delete-p)
    fn try_delete<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, bool> {
        // 1. Let map be args.[[ParameterMap]].
        // 2. Let isMapped be ! HasOwnProperty(map, P).
        // 3. Let result be ? OrdinaryDelete(args, P).
        let properties = self.get(agent).properties;
        let result = ordinary_delete(agent, self.into(), properties, property_key, gc);
        // 4. If result is true and isMapped is true, then
        if result {
            // a. Perform ! map.[[Delete]](P).
            self.remove_mapping(agent, property_key);
        }
        // 5. Return result.
        TryResult::Continue(result)
    }

    fn get_own_property_at_offset<'gc>(
        self,
        agent: &Agent,
        offset: PropertyOffset,
        gc: NoGcScope<'gc, '_>,
    ) -> TryGetResult<'gc> {
        // NOTE: Ordinary objects can have the same Object Shape as this one,
        // and leave cached offsets of array index properties behind.
        let properties = self.get(agent).properties;
        let property_key =
            properties.get_property_storage(agent).keys[offset.get_property_offset() as usize];
        if let Some(value) = self.get_mapped_value(agent, property_key) {
            return TryGetResult::Value(value.bind(gc));
        }
        properties.get_own_property_at_offset(agent, offset, gc)
    }

    fn set_at_offset<'gc>(
        self,
        agent: &mut Agent,
        props: &SetAtOffsetProps,
        offset: PropertyOffset,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, SetResult<'gc>> {
        if Value::from(self) == props.receiver && self.set_mapped_value(agent, props.p, props.value)
        {
            return SetResult::Done.into();
        }
        let properties = self.get(agent).properties;
        ordinary_set_at_offset(agent, props, self.into(), Some(properties), offset, gc)
    }
}

impl<'a> CreateHeapData<MappedArgumentsRecord<'a>, MappedArguments<'a>> for Heap {
    fn create(&mut self, data: MappedArgumentsRecord<'a>) -> MappedArguments<'a> {
        self.alloc_counter += core::mem::size_of::<MappedArgumentsRecord<'static>>()
            + core::mem::size_of_val(&*data.parameter_map);
        self.mapped_arguments.push(data.unbind());
        MappedArguments(BaseIndex::last(&self.mapped_arguments))
    }
}

impl HeapMarkAndSweep for MappedArguments<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.mapped_arguments.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.mapped_arguments.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for MappedArguments<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions
            .mapped_arguments
            .shift_weak_index(self.0)
            .map(Self)
    }
}

impl HeapMarkAndSweep for MappedArgumentsRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            properties,
            environment,
            parameter_map,
        } = self;
        properties.mark_values(queues);
        environment.mark_values(queues);
        parameter_map.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            properties,
            environment,
            parameter_map,
        } = self;
        properties.sweep_values(compactions);
        environment.sweep_values(compactions);
        parameter_map.sweep_values(compactions);
    }
}
