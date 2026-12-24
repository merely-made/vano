// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        BuiltinIntrinsic, CollectionIteratorKind, ExceptionType, Function, HeapNumber, JsResult,
        Map, MapIterator, Number, PropertyKey, Realm, String, Value,
        builders::OrdinaryObjectBuilder, call_function, is_callable,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, IntrinsicFunctionIndexes, WellKnownSymbols},
};

pub(crate) struct MapPrototype;

struct MapPrototypeClear;
impl Builtin for MapPrototypeClear {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.clear;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::clear);
}
struct MapPrototypeDelete;
impl Builtin for MapPrototypeDelete {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.delete;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::delete);
}
struct MapPrototypeEntries;
impl Builtin for MapPrototypeEntries {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.entries;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::entries);
}
impl BuiltinIntrinsic for MapPrototypeEntries {
    const INDEX: IntrinsicFunctionIndexes = IntrinsicFunctionIndexes::MapPrototypeEntries;
}
struct MapPrototypeForEach;
impl Builtin for MapPrototypeForEach {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.forEach;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::for_each);
}
struct MapPrototypeGet;
impl Builtin for MapPrototypeGet {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.get;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::get);
}
struct MapPrototypeGetOrInsert;
impl Builtin for MapPrototypeGetOrInsert {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.getOrInsert;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::get_or_insert);
}
struct MapPrototypeGetOrInsertComputed;
impl Builtin for MapPrototypeGetOrInsertComputed {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.getOrInsertComputed;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::get_or_insert_computed);
}
struct MapPrototypeHas;
impl Builtin for MapPrototypeHas {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.has;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::has);
}
struct MapPrototypeKeys;
impl Builtin for MapPrototypeKeys {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.keys;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::keys);
}
pub(crate) struct MapPrototypeSet;
impl Builtin for MapPrototypeSet {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.set;
    const LENGTH: u8 = 2;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::set);
}
struct MapPrototypeGetSize;
impl Builtin for MapPrototypeGetSize {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.get_size;
    const KEY: Option<PropertyKey<'static>> = Some(BUILTIN_STRING_MEMORY.size.to_property_key());
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::get_size);
}
impl BuiltinGetter for MapPrototypeGetSize {}
struct MapPrototypeValues;
impl Builtin for MapPrototypeValues {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.values;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapPrototype::values);
}

impl MapPrototype {
    /// ### [24.1.3.1 Map.prototype.clear ( )](https://tc39.es/ecma262/#sec-map.prototype.clear)
    ///
    /// > #### Note
    /// > The existing \[\[MapData]] List is preserved because there may be
    /// > existing Map Iterator objects that are suspended midway through
    /// > iterating over that List.
    fn clear<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;
        // 3. For each Record { [[Key]], [[Value]] } p of M.[[MapData]], do
        // a. Set p.[[Key]] to EMPTY.
        // b. Set p.[[Value]] to EMPTY.
        m.entries_mut(agent).clear();
        // 4. Return undefined.
        Ok(Value::Undefined)
    }

    /// ### [24.1.3.3 Map.prototype.delete ( key )](https://tc39.es/ecma262/#sec-map.prototype.delete)
    ///
    /// > #### Note
    /// > The value EMPTY is used as a specification device to indicate that an
    /// > entry has been deleted. Actual implementations may take other actions
    /// > such as physically removing the entry from internal data structures.
    fn delete<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[MapData]]).
        let key = arguments.get(0).bind(gc);
        let m = require_map_data_internal_slot(agent, this_value, gc)?;

        // 3. Set key to CanonicalizeKeyedCollectionKey(key).
        // 4. For each Record { [[Key]], [[Value]] } p of M.[[MapData]], do
        // a. If p.[[Key]] is not EMPTY and SameValue(p.[[Key]], key) is true, then
        // i. Set p.[[Key]] to EMPTY.
        // ii. Set p.[[Value]] to EMPTY.
        // iii. Return true.
        // 5. Return false.
        Ok(m.remove(agent, key).into())
    }

    /// ### [24.1.3.4 Map.prototype.entries ( )](https://tc39.es/ecma262/#sec-map.prototype.entries)
    fn entries<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let M be the this value.
        // 2. Return ? CreateMapIterator(M, KEY+VALUE).

        // 24.1.5.1 CreateMapIterator ( map, kind )
        // 1. Perform ? RequireInternalSlot(map, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;
        Ok(MapIterator::from_map(agent, m, CollectionIteratorKind::KeyAndValue).into())
    }

    /// ### [24.1.3.5 Map.prototype.forEach ( callbackfn \[ , thisArg \] )](https://tc39.es/ecma262/#sec-map.prototype.foreach)
    ///
    /// > #### Note
    /// > `callbackfn` should be a function that accepts three arguments.
    /// > `forEach` calls `callbackfn` once for each key/value pair present in
    /// > the Map, in key insertion order. `callbackfn` is called only for keys
    /// > of the Map which actually exist; it is not called for keys that have
    /// > been deleted from the Map.
    /// >
    /// > If a `thisArg` parameter is provided, it will be used as the this
    /// > value for each invocation of `callbackfn`. If it is not provided,
    /// > undefined is used instead.
    /// >
    /// > `callbackfn` is called with three arguments: the value of the item,
    /// > the key of the item, and the Map being traversed.
    /// >
    /// > `forEach` does not directly mutate the object on which it is called
    /// > but the object may be mutated by the calls to `callbackfn`. Each
    /// > entry of a map's \[\[MapData]] is only visited once. New keys added
    /// > after the call to `forEach` begins are visited. A key will be
    /// > revisited if it is deleted after it has been visited and then
    /// > re-added before the `forEach` call completes. Keys that are deleted
    /// > after the call to `forEach` begins and before being visited are not
    /// > visited unless the key is added again before the `forEach` call
    /// > completes.
    fn for_each<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let this_value = this_value.bind(nogc);
        let callback_fn = arguments.get(0).bind(nogc);
        let this_arg = arguments.get(1).bind(nogc);
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, nogc)
            .unbind()?
            .bind(nogc);
        // 3. If IsCallable(callbackfn) is false, throw a TypeError exception.
        let Some(callback_fn) = is_callable(agent, callback_fn, nogc) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Callback function parameter is not callable",
                gc.into_nogc(),
            ));
        };
        let this_arg = this_arg.scope(agent, nogc);
        let callback_fn = callback_fn.scope(agent, nogc);
        let scoped_m = m.scope(agent, nogc);

        m.entries_mut(agent).enter_loop();
        let result = call_for_each_entry(agent, &scoped_m, callback_fn, this_arg, gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        scoped_m.get(agent).entries_mut(agent).leave_loop();
        // 8. Return undefined.
        result.unbind()?;
        Ok(Value::Undefined)
    }

    /// ### [24.1.3.6 Map.prototype.get ( key )](https://tc39.es/ecma262/#sec-map.prototype.get)
    fn get<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let key = arguments.get(0).bind(gc);
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;

        // 3. Set key to CanonicalizeKeyedCollectionKey(key).
        // 4. For each Record { [[Key]], [[Value]] } p of M.[[MapData]], do
        // a. If p.[[Key]] is not EMPTY and SameValue(p.[[Key]], key) is true, return p.[[Value]].
        // 5. Return undefined.
        Ok(m.value(agent, key, gc).unwrap_or(Value::Undefined))
    }

    /// ### [24.1.3.7 Map.prototype.getOrInsert ( key, value )](https://tc39.es/ecma262/#sec-map.prototype.getorinsert)
    fn get_or_insert<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let key = arguments.get(0).bind(gc);
        let value = arguments.get(1).bind(gc);
        // 1. Let map be the this value.
        // 2. Perform ? RequireInternalSlot(map, [[MapData]]).
        let map = require_map_data_internal_slot(agent, this_value, gc)?;
        // 3. Set key to CanonicalizeKeyedCollectionKey(key).
        // 4. For each Record { [[Key]], [[Value]] } entry of map.[[MapData]], do
        // a. If entry.[[Key]] is not EMPTY and SameValue(entry.[[Key]], key)
        //    is true, return entry.[[Value]].
        if let Some(value) = map.value(agent, key, gc) {
            return Ok(value);
        }
        // 5. Let entry be the Record { [[Key]]: key, [[Value]]: value }.
        // 6. Append entry to map.[[MapData]].
        map.insert(agent, key, value, gc)?;
        // 7. Return value.
        Ok(value)
    }

    /// ### [24.1.3.8 Map.prototype.getOrInsertComputed ( key, callback )](https://tc39.es/ecma262/#sec-map.prototype.getorinsertcomputed)
    fn get_or_insert_computed<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let nogc = gc.nogc();
        let key = arguments.get(0).bind(nogc);
        let callback = arguments.get(1).bind(nogc);
        // 1. Let map be the this value.
        // 2. Perform ? RequireInternalSlot(map, [[MapData]]).
        let map = require_map_data_internal_slot(agent, this_value, nogc)
            .unbind()?
            .bind(nogc);
        // 3. If IsCallable(callback) is false, throw a TypeError exception.
        let Some(callback) = is_callable(agent, callback, nogc) else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "Callback function parameter is not callable",
                gc.into_nogc(),
            ));
        };
        // 4. Set key to CanonicalizeKeyedCollectionKey(key).
        let key = canonicalize_keyed_collection_key(agent, key);
        // 5. For each Record { [[Key]], [[Value]] } entry of map.[[MapData]], do
        // a. If entry.[[Key]] is not EMPTY and SameValue(entry.[[Key]], key)
        //    is true, return entry.[[Value]].
        if let Some(value) = map.value(agent, key, nogc) {
            return Ok(value.unbind());
        }
        let map = map.scope(agent, nogc);
        let scoped_key = key.scope(agent, nogc);
        // 6. Let value be ? Call(callback, undefined, « key »).
        let value = call_function(
            agent,
            callback.unbind(),
            Value::Undefined,
            Some(ArgumentsList::from_mut_value(&mut key.unbind())),
            gc.reborrow(),
        )
        .unbind()?;
        let gc = gc.into_nogc();
        let value = value.bind(gc);
        // 7. NOTE: The Map may have been modified during execution of callback.
        // 8. For each Record { [[Key]], [[Value]] } entry of map.[[MapData]], do
        // a. If entry.[[Key]] is not EMPTY and SameValue(entry.[[Key]], key)
        //    is true, then
        // i. Set entry.[[Value]] to value.
        // ii. Return value.
        // 9. Let entry be the Record { [[Key]]: key, [[Value]]: value }.
        // 10. Append entry to map.[[MapData]].
        map.get(agent)
            .insert(agent, scoped_key.get(agent), value, gc)?;
        // 11. Return value.
        Ok(value)
    }

    /// ### [24.1.3.9 Map.prototype.has ( key )](https://tc39.es/ecma262/#sec-map.prototype.has)
    fn has<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let key = arguments.get(0).bind(gc);
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;

        // 3. Set key to CanonicalizeKeyedCollectionKey(key).
        // 4. For each Record { [[Key]], [[Value]] } p of M.[[MapData]], do
        // a. If p.[[Key]] is not EMPTY and SameValue(p.[[Key]], key) is true, return true.
        // 5. Return false.
        Ok(m.value(agent, key, gc).is_some().into())
    }

    /// ### [24.1.3.10 Map.prototype.keys ( )](https://tc39.es/ecma262/#sec-map.prototype.keys)
    fn keys<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let M be the this value.
        // 2. Return ? CreateMapIterator(M, KEY).

        // 24.1.5.1 CreateMapIterator ( map, kind )
        // 1. Perform ? RequireInternalSlot(map, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;
        Ok(MapIterator::from_map(agent, m, CollectionIteratorKind::Key).into())
    }

    /// ### [24.1.3.11 Map.prototype.set ( key, value )](https://tc39.es/ecma262/#sec-map.prototype.set)
    fn set<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let key = arguments.get(0).bind(gc);
        let value = arguments.get(1).bind(gc);
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;

        // 3. Set key to CanonicalizeKeyedCollectionKey(key).
        // 4. For each Record { [[Key]], [[Value]] } p of M.[[MapData]], do
        // a. If p.[[Key]] is not EMPTY and SameValue(p.[[Key]], key) is true, then
        // i. Set p.[[Value]] to value.
        // ii. Return M.
        // 5. Let p be the Record { [[Key]]: key, [[Value]]: value }.
        // 6. Append p to M.[[MapData]].
        m.insert(agent, key, value, gc)?;
        // 7. Return M.
        Ok(m.into())
    }

    /// ### [24.1.3.12 get Map.prototype.size](https://tc39.es/ecma262/#sec-get-map.prototype.size)
    fn get_size<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let m = require_map_data_internal_slot(agent, this_value, gc)?;
        let count = m.entries(agent).len();
        Ok(count.into())
    }

    /// ### [24.1.3.13 Map.prototype.values ( )](https://tc39.es/ecma262/#sec-map.prototype.values)
    fn values<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 1. Let M be the this value.
        // 2. Return ? CreateMapIterator(M, VALUE).

        // 24.1.5.1 CreateMapIterator ( map, kind )
        // 1. Perform ? RequireInternalSlot(map, [[MapData]]).
        let m = require_map_data_internal_slot(agent, this_value, gc)?;
        Ok(MapIterator::from_map(agent, m, CollectionIteratorKind::Value).into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let object_prototype = intrinsics.object_prototype();
        let this = intrinsics.map_prototype();
        let map_constructor = intrinsics.map();
        let map_prototype_entries = intrinsics.map_prototype_entries();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(15)
            .with_prototype(object_prototype)
            .with_builtin_function_property::<MapPrototypeClear>()
            .with_constructor_property(map_constructor)
            .with_builtin_function_property::<MapPrototypeDelete>()
            .with_builtin_intrinsic_function_property::<MapPrototypeEntries>()
            .with_builtin_function_property::<MapPrototypeForEach>()
            .with_builtin_function_property::<MapPrototypeGet>()
            .with_builtin_function_property::<MapPrototypeGetOrInsert>()
            .with_builtin_function_property::<MapPrototypeGetOrInsertComputed>()
            .with_builtin_function_property::<MapPrototypeHas>()
            .with_builtin_function_property::<MapPrototypeKeys>()
            .with_builtin_function_property::<MapPrototypeSet>()
            .with_builtin_function_getter_property::<MapPrototypeGetSize>()
            .with_builtin_function_property::<MapPrototypeValues>()
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::Iterator.into())
                    .with_value(map_prototype_entries.into())
                    .with_enumerable(MapPrototypeValues::ENUMERABLE)
                    .with_configurable(MapPrototypeValues::CONFIGURABLE)
                    .build()
            })
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Map.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}

/// Steps 4 to 7 of [`MapPrototype::for_each`].
fn call_for_each_entry<'gc>(
    agent: &mut Agent,
    m: &Scoped<Map>,
    callback_fn: Scoped<Function>,
    this_arg: Scoped<Value>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    // 4. Let entries be M.[[MapData]].
    // 5. Let numEntries be the number of elements in entries.
    // 6. Let index be 0.
    let mut position = 0;
    // 7. Repeat, while index < numEntries,
    // a. Let e be entries[index].
    // b. Set index to index + 1.
    // c. If e.[[Key]] is not EMPTY, then
    // ii. NOTE: The number of elements in entries may have increased during
    //     execution of callbackfn.
    // iii. Set numEntries to the number of elements in entries.
    while let Some(((key, value), next)) = m.get(agent).entries(agent).next(position) {
        position = next;
        // i. Perform ? Call(callbackfn, thisArg, « e.[[Value]], e.[[Key]], M »).
        call_function(
            agent,
            callback_fn.get(agent),
            this_arg.get(agent),
            Some(ArgumentsList::from_mut_slice(&mut [
                value,
                key,
                m.get(agent).into(),
            ])),
            gc.reborrow(),
        )
        .unbind()?;
    }
    Ok(())
}

#[inline(always)]
fn require_map_data_internal_slot<'a>(
    agent: &mut Agent,
    value: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, Map<'a>> {
    match value {
        Value::Map(map) => Ok(map.bind(gc)),
        _ => Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Object is not a Map",
            gc,
        )),
    }
}

#[inline(always)]
/// ### [24.5.1 CanonicalizeKeyedCollectionKey ( key )](https://tc39.es/ecma262/#sec-canonicalizekeyedcollectionkey)
/// The abstract operation CanonicalizeKeyedCollectionKey takes argument key
/// (an ECMAScript language value) and returns an ECMAScript language value.
pub(crate) fn canonicalize_keyed_collection_key<'gc, T>(agent: &T, key: Value<'gc>) -> Value<'gc>
where
    HeapNumber<'gc>: ArenaAccess<T, Output = f64>,
{
    let number = match key {
        Value::SmallF64(key) => key.into_f64(),
        Value::Number(key) => *key.get(agent),
        _ => return key,
    };
    // 1. If key is -0𝔽, return +0𝔽.
    if number == 0.0 {
        return 0.into();
    }
    // NOTE: All NaNs are the same value, but not all of them have the same
    // bits, and keys are looked up by their bits.
    if number.is_nan() {
        return Number::nan().into();
    }
    // 2. Return key.
    key
}
