// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{OrdinaryObject, Value, builtins::keyed_collections::KeyedEntries},
    engine::bindable_handle,
};
use soavec_derive::SoAble;

#[derive(Debug, Default, SoAble)]
pub(crate) struct SetHeapData<'a> {
    pub(crate) entries: KeyedEntries<Value<'static>>,
    pub(crate) object_index: Option<OrdinaryObject<'a>>,
}

bindable_handle!(SetHeapData);

impl<'set, 'soa> SetHeapDataRef<'set, 'soa> {
    pub(crate) fn cloned_data(&self) -> SetHeapData<'soa> {
        SetHeapData {
            entries: self.entries.copy(),
            object_index: *self.object_index,
        }
    }
}
