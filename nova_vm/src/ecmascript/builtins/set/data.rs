// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{OrdinaryObject, Value, builtins::map::rebuild_keyed_table},
    engine::bindable_handle,
    heap::PrimitiveHeapAccess,
};
use core::{
    cell::RefCell,
    sync::atomic::{AtomicBool, Ordering},
};
use hashbrown::HashTable;
use soavec_derive::SoAble;

#[derive(Debug, Default, SoAble)]
pub(crate) struct SetHeapData<'a> {
    pub(crate) set_data: RefCell<HashTable<u32>>,
    pub(crate) values: Vec<Option<Value<'a>>>,
    pub(crate) object_index: Option<OrdinaryObject<'a>>,
    /// Set by garbage collection when values moved: `set_data` must be
    /// rebuilt (`rehash_set_if_needed`) before it's used again.
    pub(crate) needs_primitive_rehashing: AtomicBool,
    // TODO: When an non-terminal (start or end) iterator exists for the Set,
    // the items in the set cannot be compacted.
    // pub(crate) observed: bool;
}

bindable_handle!(SetHeapData);

impl SetHeapData<'_> {
    pub(crate) const ENTRY_BYTES: usize = core::mem::size_of::<Option<Value<'static>>>();
}

impl<'set, 'soa> SetHeapDataRef<'set, 'soa> {
    pub(crate) fn cloned_data(&self) -> SetHeapData<'soa> {
        SetHeapData {
            set_data: RefCell::new(self.set_data.borrow().clone()),
            values: self.values.clone(),
            object_index: *self.object_index,
            needs_primitive_rehashing: AtomicBool::new(
                self.needs_primitive_rehashing.load(Ordering::Relaxed),
            ),
        }
    }
}

/// Rebuilds the Set's hash table if garbage collection moved its values
/// (see `rebuild_keyed_table`). Call before looking values up.
pub(crate) fn rehash_set_if_needed(
    set_data: &RefCell<HashTable<u32>>,
    values: &[Option<Value>],
    needs_rehashing: &AtomicBool,
    arena: &impl PrimitiveHeapAccess,
) {
    if !needs_rehashing.load(Ordering::Relaxed) {
        return;
    }
    rebuild_keyed_table(values, &mut set_data.borrow_mut(), arena);
    needs_rehashing.store(false, Ordering::Relaxed);
}
