// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

mod data;

pub(crate) use data::*;

use crate::{
    ecmascript::{
        Agent, ExceptionType, InternalMethods, InternalSlots, JsResult, OrdinaryObject,
        ProtoIntrinsics, Value, builtins::keyed_collections::KeyedEntries,
        canonicalize_keyed_collection_key, object_handle,
    },
    engine::{Bindable, NoGcScope},
    heap::{
        ArenaAccessSoA, ArenaAccessSoAMut, CompactionLists, CreateHeapData,
        DirectArenaAccessSoAMut, Heap, HeapMarkAndSweep, HeapSweepWeakReference, PrimitiveHeap,
        WorkQueues, arena_vec_access, {BaseIndex, HeapIndexHandle},
    },
};

/// ## [24.1 Map Objects](https://tc39.es/ecma262/#sec-map-objects)
///
/// Maps are collections of key/value pairs where both the keys and values may
/// be arbitrary ECMAScript language values. A distinct key value may only occur
/// in one key/value pair within the Map's collection. Distinct key values are
/// discriminated using the semantics of the SameValueZero comparison algorithm.
///
/// Maps must be implemented using either hash tables or other mechanisms that,
/// on average, provide access times that are sublinear on the number of
/// elements in the collection.
///
/// ### Example
///
/// ```javascript
/// new Map()
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Map<'a>(BaseIndex<'a, MapHeapData<'static>>);
object_handle!(Map);
arena_vec_access!(
    soa:
    Map,
    'a,
    MapHeapData,
    maps,
    MapHeapDataRef,
    MapHeapDataMut
);

impl Map<'_> {
    pub(crate) fn entries(self, agent: &Agent) -> &KeyedEntries<(Value<'static>, Value<'static>)> {
        self.get(agent).entries
    }

    pub(crate) fn entries_mut(
        self,
        agent: &mut Agent,
    ) -> &mut KeyedEntries<(Value<'static>, Value<'static>)> {
        self.get_mut(agent).entries
    }

    /// The value that the Map has for the key.
    pub(crate) fn value<'gc>(
        self,
        agent: &mut Agent,
        key: Value,
        gc: NoGcScope<'gc, '_>,
    ) -> Option<Value<'gc>> {
        let Heap {
            bigints,
            numbers,
            strings,
            maps,
            ..
        } = &mut agent.heap;
        let key = canonicalize_keyed_collection_key(numbers, key);
        let arena = PrimitiveHeap::new(bigints, numbers, strings);
        let entries = self.get_direct_mut(maps).entries;
        entries.get(key, &arena).map(|(_, value)| value.bind(gc))
    }

    /// Sets the value of the key, and adds the key if the Map doesn't have it.
    pub(crate) fn insert<'gc>(
        self,
        agent: &mut Agent,
        key: Value,
        value: Value,
        gc: NoGcScope<'gc, '_>,
    ) -> JsResult<'gc, ()> {
        let Heap {
            bigints,
            numbers,
            strings,
            maps,
            map_iterators,
            alloc_counter,
            ..
        } = &mut agent.heap;
        let key = canonicalize_keyed_collection_key(numbers, key).unbind();
        let value = value.unbind();
        let arena = PrimitiveHeap::new(bigints, numbers, strings);
        let entries = self.get_direct_mut(maps).entries;
        if entries.has_many_gaps(map_iterators.len()) {
            let moved = entries.close_gaps(&arena);
            for iterator in map_iterators {
                if iterator.map == Some(self.unbind()) {
                    iterator.position = moved.follow(iterator.position);
                }
            }
        }
        if entries.is_full() && entries.get(key, &arena).is_none() {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Map maximum size exceeded",
                gc,
            ));
        }
        if let Some(entry) = entries.add((key, value), &arena) {
            entry.1 = value;
        } else {
            *alloc_counter += KeyedEntries::<(Value, Value)>::ENTRY_BYTES;
        }
        Ok(())
    }

    /// Deletes a key and its value. Returns whether the Map had it.
    pub(crate) fn remove(self, agent: &mut Agent, key: Value) -> bool {
        let Heap {
            bigints,
            numbers,
            strings,
            maps,
            ..
        } = &mut agent.heap;
        let key = canonicalize_keyed_collection_key(numbers, key);
        let arena = PrimitiveHeap::new(bigints, numbers, strings);
        self.get_direct_mut(maps).entries.delete(key, &arena)
    }
}

impl<'a> InternalSlots<'a> for Map<'a> {
    const DEFAULT_PROTOTYPE: ProtoIntrinsics = ProtoIntrinsics::Map;

    #[inline(always)]
    fn get_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        self.get(agent).object_index.unbind()
    }

    fn set_backing_object(self, agent: &mut Agent, backing_object: OrdinaryObject<'static>) {
        assert!(
            self.get_mut(agent)
                .object_index
                .replace(backing_object.unbind())
                .is_none()
        );
    }
}

impl<'a> InternalMethods<'a> for Map<'a> {}

impl HeapMarkAndSweep for Map<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.maps.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.maps.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for Map<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions.maps.shift_weak_index(self.0).map(Self)
    }
}

impl<'a> CreateHeapData<MapHeapData<'a>, Map<'a>> for Heap {
    fn create(&mut self, data: MapHeapData<'a>) -> Map<'a> {
        let i = self.maps.len();
        self.maps
            .push(data.unbind())
            .expect("Failed to allocate Map");
        self.alloc_counter += core::mem::size_of::<MapHeapData<'static>>();
        Map(BaseIndex::from_index_u32(i))
    }
}
