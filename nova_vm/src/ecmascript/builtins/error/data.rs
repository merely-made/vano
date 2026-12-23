// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::ErrorStack;
use crate::{
    ecmascript::{OrdinaryObject, String, Value, execution::ExceptionType},
    engine::bindable_handle,
    heap::{CompactionLists, HeapMarkAndSweep, WorkQueues},
};

#[derive(Debug, Clone)]
pub(crate) struct ErrorHeapData<'a> {
    pub(crate) object_index: Option<OrdinaryObject<'a>>,
    pub(crate) kind: ExceptionType,
    /// The `message` property's value while the Error has no backing object.
    /// Once a backing object exists that holds the property, and this stays
    /// the message the Error was created with, for use in its stack trace.
    pub(crate) message: Option<String<'a>>,
    pub(crate) cause: Option<Value<'a>>,
    /// The calls that were active when the Error was created.
    pub(crate) stack: ErrorStack<'a>,
}

impl<'a> ErrorHeapData<'a> {
    pub(crate) fn new(
        kind: ExceptionType,
        message: Option<String<'a>>,
        cause: Option<Value<'a>>,
        stack: ErrorStack<'a>,
    ) -> Self {
        Self {
            object_index: None,
            kind,
            message,
            cause,
            stack,
        }
    }
}

bindable_handle!(ErrorHeapData);

impl HeapMarkAndSweep for ErrorHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            object_index,
            kind: _,
            message,
            cause,
            stack,
        } = self;

        object_index.mark_values(queues);
        message.mark_values(queues);
        cause.mark_values(queues);
        stack.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            object_index,
            kind: _,
            message,
            cause,
            stack,
        } = self;
        object_index.sweep_values(compactions);
        message.sweep_values(compactions);
        cause.sweep_values(compactions);
        stack.sweep_values(compactions);
    }
}
