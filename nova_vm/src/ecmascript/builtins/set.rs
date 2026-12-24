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

/// ## [24.2 Set Objects](https://tc39.es/ecma262/#sec-set-objects)
///
/// _Set_ objects are collections of ECMAScript language values. A Set may
/// contain each distinct value at most once. Distinct values are discriminated
/// using the semantics of the SameValueZero comparison algorithm.
///
/// Set objects must be implemented using either hash tables or other mechanisms
/// that, on average, provide access times that are sublinear on the number of
/// elements in the collection.
///
/// ### Example
///
/// ```javascript
/// new Set()
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Set<'a>(BaseIndex<'a, SetHeapData<'static>>);
object_handle!(Set);
arena_vec_access!(soa: Set, 'a, SetHeapData, sets, SetHeapDataRef, SetHeapDataMut);

impl Set<'_> {
    pub(crate) fn entries(self, agent: &Agent) -> &KeyedEntries<Value<'static>> {
        self.get(agent).entries
    }

    pub(crate) fn entries_mut(self, agent: &mut Agent) -> &mut KeyedEntries<Value<'static>> {
        self.get_mut(agent).entries
    }

    /// ### [24.2.1.3 SetDataHas ( setData, value )](https://tc39.es/ecma262/#sec-setdatahas)
    pub(crate) fn contains(self, agent: &mut Agent, value: Value) -> bool {
        let Heap {
            bigints,
            numbers,
            strings,
            sets,
            ..
        } = &mut agent.heap;
        let value = canonicalize_keyed_collection_key(numbers, value);
        let arena = PrimitiveHeap::new(bigints, numbers, strings);
        let entries = self.get_direct_mut(sets).entries;
        entries.get(value, &arena).is_some()
    }

    /// Adds a value unless the Set has it.
    pub(crate) fn insert<'gc>(
        self,
        agent: &mut Agent,
        value: Value,
        gc: NoGcScope<'gc, '_>,
    ) -> JsResult<'gc, ()> {
        let Heap {
            bigints,
            numbers,
            strings,
            sets,
            set_iterators,
            alloc_counter,
            ..
        } = &mut agent.heap;
        let value = canonicalize_keyed_collection_key(numbers, value).unbind();
        let arena = PrimitiveHeap::new(bigints, numbers, strings);
        let entries = self.get_direct_mut(sets).entries;
        if entries.has_many_gaps(set_iterators.len()) {
            let moved = entries.close_gaps(&arena);
            for iterator in set_iterators {
                if iterator.set == Some(self.unbind()) {
                    iterator.position = moved.follow(iterator.position);
                }
            }
        }
        if entries.is_full() && entries.get(value, &arena).is_none() {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::RangeError,
                "Set maximum size exceeded",
                gc,
            ));
        }
        if entries.add(value, &arena).is_none() {
            *alloc_counter += KeyedEntries::<Value>::ENTRY_BYTES;
        }
        Ok(())
    }

    /// Deletes a value. Returns whether the Set had it.
    pub(crate) fn remove(self, agent: &mut Agent, value: Value) -> bool {
        let Heap {
            bigints,
            numbers,
            strings,
            sets,
            ..
        } = &mut agent.heap;
        let value = canonicalize_keyed_collection_key(numbers, value);
        let arena = PrimitiveHeap::new(bigints, numbers, strings);
        self.get_direct_mut(sets).entries.delete(value, &arena)
    }
}

impl<'a> InternalSlots<'a> for Set<'a> {
    const DEFAULT_PROTOTYPE: ProtoIntrinsics = ProtoIntrinsics::Set;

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

impl<'a> InternalMethods<'a> for Set<'a> {}

impl HeapMarkAndSweep for Set<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.sets.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.sets.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for Set<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions.sets.shift_weak_index(self.0).map(Self)
    }
}

impl<'a> CreateHeapData<SetHeapData<'a>, Set<'a>> for Heap {
    fn create(&mut self, data: SetHeapData<'a>) -> Set<'a> {
        let i = self.sets.len();
        self.sets
            .push(data.unbind())
            .expect("Failed to allocate Set");
        self.alloc_counter += core::mem::size_of::<SetHeapData<'static>>();
        Set(BaseIndex::from_index_u32(i))
    }
}

impl HeapMarkAndSweep for SetHeapDataRef<'_, 'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            entries,
            object_index,
        } = self;
        entries.mark_values(queues);
        object_index.mark_values(queues);
    }

    fn sweep_values(&mut self, _: &CompactionLists) {
        unreachable!()
    }
}

impl HeapMarkAndSweep for SetHeapDataMut<'_, 'static> {
    fn mark_values(&self, _: &mut WorkQueues) {
        unreachable!()
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            entries,
            object_index,
        } = self;
        entries.sweep_values(compactions);
        object_index.sweep_values(compactions);
    }

    fn external_bytes(&self) -> usize {
        self.entries.external_bytes()
    }
}
