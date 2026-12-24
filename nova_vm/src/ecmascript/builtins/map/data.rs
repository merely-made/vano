// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{OrdinaryObject, Value, builtins::keyed_collections::KeyedEntries},
    engine::bindable_handle,
    heap::{CompactionLists, HeapMarkAndSweep, WorkQueues},
};
use soavec_derive::SoAble;

#[derive(Debug, Default, SoAble)]
pub(crate) struct MapHeapData<'a> {
    pub(crate) entries: KeyedEntries<(Value<'static>, Value<'static>)>,
    pub(crate) object_index: Option<OrdinaryObject<'a>>,
}

bindable_handle!(MapHeapData);

impl<'map, 'soa> MapHeapDataRef<'map, 'soa> {
    pub(crate) fn cloned_data(&self) -> MapHeapData<'soa> {
        MapHeapData {
            entries: self.entries.copy(),
            object_index: *self.object_index,
        }
    }
}

impl HeapMarkAndSweep for MapHeapDataRef<'_, 'static> {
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

impl HeapMarkAndSweep for MapHeapDataMut<'_, 'static> {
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
