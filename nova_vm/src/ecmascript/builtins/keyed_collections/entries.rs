// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The entries of Map and Set objects.
//!
//! The standard keeps the entries of a collection in a List that only grows:
//! deleting an entry leaves an EMPTY element behind, so that an iterator in
//! progress still knows where it is. Programs that add and delete all the time
//! would fill the memory with empty elements, so this list drops the ones that
//! nobody needs. A place in the list is a _position_: the index that the entry
//! has in the standard's List. Positions stay valid when elements before them
//! are dropped, and [`KeyedEntries::close_gaps`] tells the iterators where to
//! go when elements between them are.

use core::hash::Hasher;
use std::collections::VecDeque;

use ahash::AHasher;
use hashbrown::{HashTable, hash_table::Entry};

use crate::{
    ecmascript::{Value, same_value},
    engine::Bindable,
    heap::{CompactionLists, HeapMarkAndSweep, PrimitiveHeapAccess, WorkQueues},
};

/// What a collection keeps for each of its keys: a Set only keeps the key, a
/// Map the key and its value.
pub(crate) trait KeyedEntry: Copy {
    fn key(&self) -> Value<'static>;
}

impl KeyedEntry for Value<'static> {
    fn key(&self) -> Value<'static> {
        *self
    }
}

impl KeyedEntry for (Value<'static>, Value<'static>) {
    fn key(&self) -> Value<'static> {
        self.0
    }
}

#[derive(Debug, Clone)]
pub(crate) struct KeyedEntries<E> {
    /// The entries in the order of their insertion, with `None` in the place
    /// of deleted ones. The first element is never `None`.
    list: VecDeque<Option<E>>,
    /// Position of the list's first element.
    first: u64,
    /// Finds an entry by its key. An entry is named by the low half of its
    /// position.
    table: HashTable<u32>,
    /// Garbage collection moved keys, which changes their hashes: the table
    /// has to be filled again before its next use.
    moved: bool,
    /// Number of loops in native code that hold a position in this list.
    loops: u32,
}

impl<E> Default for KeyedEntries<E> {
    fn default() -> Self {
        Self {
            list: VecDeque::new(),
            first: 0,
            table: HashTable::new(),
            moved: false,
            loops: 0,
        }
    }
}

fn hash(key: Value, arena: &impl PrimitiveHeapAccess) -> u64 {
    let mut hasher = AHasher::default();
    key.unbind().hash(arena, &mut hasher);
    hasher.finish()
}

fn is_same_key(a: Value, b: Value, arena: &impl PrimitiveHeapAccess) -> bool {
    // Quick check: equal values are the same value.
    a == b || same_value(arena, a, b)
}

impl<E> KeyedEntries<E> {
    /// Memory that one more entry takes.
    pub(crate) const ENTRY_BYTES: usize = core::mem::size_of::<Option<E>>();

    /// The most entries that a collection takes.
    const MAX_LENGTH: usize = 1 << 26;
}

impl<E: KeyedEntry> KeyedEntries<E> {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        let mut entries = Self::default();
        entries.reserve(capacity);
        entries
    }

    /// Makes room for entries that are added right after this.
    pub(crate) fn reserve(&mut self, additional: usize) {
        if self.list.is_empty() {
            self.list.reserve(additional);
            self.table.reserve(additional, |_| unreachable!());
        }
    }

    /// The number of entries.
    pub(crate) fn len(&self) -> u32 {
        self.table.len() as u32
    }

    pub(crate) fn is_full(&self) -> bool {
        self.table.len() >= Self::MAX_LENGTH
    }

    /// The same entries for another collection.
    pub(crate) fn copy(&self) -> Self {
        Self {
            loops: 0,
            ..self.clone()
        }
    }

    /// The first entry at or after the position, and the position after it.
    pub(crate) fn next(&self, position: u64) -> Option<(E, u64)> {
        let mut index = position.saturating_sub(self.first) as usize;
        while let Some(element) = self.list.get(index) {
            index += 1;
            if let Some(entry) = element {
                return Some((*entry, self.first + index as u64));
            }
        }
        None
    }

    fn index(first: u64, position: u32) -> usize {
        position.wrapping_sub(first as u32) as usize
    }

    fn fill_table(&mut self, arena: &impl PrimitiveHeapAccess) {
        let Self {
            list, first, table, ..
        } = self;
        let first = *first;
        table.clear();
        for (index, element) in list.iter().enumerate() {
            let Some(entry) = element else {
                continue;
            };
            table.insert_unique(
                hash(entry.key(), arena),
                (first as u32).wrapping_add(index as u32),
                |position| hash(list[Self::index(first, *position)].unwrap().key(), arena),
            );
        }
        self.moved = false;
    }

    fn refresh(&mut self, arena: &impl PrimitiveHeapAccess) {
        if self.moved {
            self.fill_table(arena);
        }
    }

    /// The entry with the given key. The key must be canonicalized, here and
    /// in the functions below.
    pub(crate) fn get(&mut self, key: Value, arena: &impl PrimitiveHeapAccess) -> Option<&mut E> {
        self.refresh(arena);
        let Self {
            list, first, table, ..
        } = self;
        let first = *first;
        let position = *table.find(hash(key, arena), |position| {
            let entry = list[Self::index(first, *position)].unwrap();
            is_same_key(entry.key(), key, arena)
        })?;
        list[Self::index(first, position)].as_mut()
    }

    /// Adds an entry unless there is one with the same key, which is returned
    /// in that case.
    pub(crate) fn add(&mut self, entry: E, arena: &impl PrimitiveHeapAccess) -> Option<&mut E> {
        self.refresh(arena);
        let Self {
            list, first, table, ..
        } = self;
        let first = *first;
        let key = entry.key();
        match table.entry(
            hash(key, arena),
            |position| {
                let entry = list[Self::index(first, *position)].unwrap();
                is_same_key(entry.key(), key, arena)
            },
            |position| hash(list[Self::index(first, *position)].unwrap().key(), arena),
        ) {
            Entry::Occupied(found) => {
                let index = Self::index(first, *found.get());
                list[index].as_mut()
            }
            Entry::Vacant(place) => {
                place.insert((first as u32).wrapping_add(list.len() as u32));
                list.push_back(Some(entry));
                None
            }
        }
    }

    /// Deletes the entry with the given key.
    pub(crate) fn delete(&mut self, key: Value, arena: &impl PrimitiveHeapAccess) -> bool {
        self.refresh(arena);
        let Self {
            list, first, table, ..
        } = self;
        let Ok(found) = table.find_entry(hash(key, arena), |position| {
            let entry = list[Self::index(*first, *position)].unwrap();
            is_same_key(entry.key(), key, arena)
        }) else {
            return false;
        };
        let (position, _) = found.remove();
        list[Self::index(*first, position)] = None;
        while let Some(None) = list.front() {
            list.pop_front();
            *first += 1;
        }
        true
    }

    /// Deletes all entries.
    pub(crate) fn clear(&mut self) {
        self.first += self.list.len() as u64;
        self.list.clear();
        self.table.clear();
        self.moved = false;
    }

    /// Tells that native code is about to hold a position in this list. Until
    /// the matching call of [`Self::leave_loop`], all positions stay as they
    /// are.
    pub(crate) fn enter_loop(&mut self) {
        self.loops += 1;
    }

    pub(crate) fn leave_loop(&mut self) {
        self.loops -= 1;
    }

    /// Whether it is time to drop the deleted entries in the middle of the
    /// list: it would have to grow for the next entry, and more than half of
    /// it is empty. `iterators` is the number of iterators that have to be
    /// looked at then.
    pub(crate) fn has_many_gaps(&self, iterators: usize) -> bool {
        let gaps = self.list.len() - self.table.len();
        self.loops == 0
            && self.list.len() == self.list.capacity()
            && gaps > self.table.len()
            && gaps.saturating_mul(8) >= iterators
    }

    /// Drops all deleted entries.
    pub(crate) fn close_gaps(&mut self, arena: &impl PrimitiveHeapAccess) -> MovedPositions {
        let mut left = Vec::with_capacity(self.table.len());
        let mut index = 0;
        self.list.retain(|element| {
            if element.is_some() {
                left.push(index);
            }
            index += 1;
            element.is_some()
        });
        self.fill_table(arena);
        MovedPositions {
            first: self.first,
            left,
        }
    }
}

/// Where positions are after [`KeyedEntries::close_gaps`].
pub(crate) struct MovedPositions {
    first: u64,
    /// The former indexes of the elements that are left.
    left: Vec<u32>,
}

impl MovedPositions {
    pub(crate) fn follow(&self, position: u64) -> u64 {
        let index = position.saturating_sub(self.first);
        self.first + self.left.partition_point(|left| u64::from(*left) < index) as u64
    }
}

impl<E: KeyedEntry + HeapMarkAndSweep> HeapMarkAndSweep for KeyedEntries<E> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        for entry in self.list.iter().flatten() {
            entry.mark_values(queues);
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        for entry in self.list.iter_mut().flatten() {
            let key = entry.key();
            entry.sweep_values(compactions);
            self.moved |= entry.key() != key;
        }
    }

    fn external_bytes(&self) -> usize {
        self.list.len() * Self::ENTRY_BYTES
    }
}
