// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, Array, BUILTIN_STRING_MEMORY, BuiltinPromiseResolvingFunction,
        ErrorHeapData, ErrorStack, ExceptionType, JsResult, OrdinaryObject,
        PromiseCapabilityRecord, PromiseReactionType, PromiseResolvingFunctionType,
        PropertyDescriptor, Value, array_create, call_function, try_define_property_or_throw,
        unwrap_try,
    },
    engine::{Bindable, GcScope, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapMarkAndSweep, ObjectEntry, WorkQueues, arena_vec_access, index_handle,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromiseGroupType {
    All,
    AllSettled,
    Any,
}

/// What the resolve and reject element functions of one call of Promise.all,
/// Promise.allSettled or Promise.any share.
#[derive(Debug, Clone)]
pub(crate) struct PromiseGroupRecord<'a> {
    promise_group_type: PromiseGroupType,
    /// \[\[RemainingElements\]\]
    ///
    /// This starts at 1 instead of 0, so that the group cannot finish before
    /// the end of the iteration.
    remaining_elements_count: u32,
    /// \[\[Values\]\] or \[\[Errors\]\]
    ///
    /// Script gets to see this array when the group is finished.
    values: Array<'a>,
    /// \[\[AlreadyCalled\]\], for each element.
    ///
    /// The two functions that Promise.allSettled makes for an element share
    /// their record. The others only make one function for each element.
    already_called: Vec<bool>,
    /// \[\[Capability\]\]
    capability: PromiseCapabilityRecord<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(crate) struct PromiseGroup<'a>(BaseIndex<'a, PromiseGroupRecord<'static>>);
index_handle!(PromiseGroup);
arena_vec_access!(PromiseGroup, 'a, PromiseGroupRecord, promise_group_records);

impl<'a> PromiseGroup<'a> {
    pub(crate) fn new(
        agent: &mut Agent,
        promise_group_type: PromiseGroupType,
        capability: PromiseCapabilityRecord<'a>,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        let values = array_create(agent, 0, 0, None, gc)?;
        Ok(agent.heap.create(PromiseGroupRecord {
            promise_group_type,
            remaining_elements_count: 1,
            values,
            already_called: vec![],
            capability,
        }))
    }

    /// Append undefined to \[\[Values\]\] and return its index.
    pub(crate) fn append_element<'gc>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> JsResult<'gc, u32> {
        let values = self.get(agent).values;
        if let Err(err) = values.reserve(agent, 1) {
            return Err(agent.throw_allocation_exception(err, gc));
        }
        let index = values.len(agent);
        // SAFETY: reserve did not fail.
        unsafe { values.set_len(agent, index + 1) };
        self.get_mut(agent).already_called.push(false);
        Ok(index)
    }

    /// Make the functions that the "then" method of an element gets, and count
    /// that element as one that the group waits for.
    pub(crate) fn create_element_functions(
        self,
        agent: &mut Agent,
        index: u32,
        gc: NoGcScope<'a, '_>,
    ) -> (Value<'a>, Value<'a>) {
        let record = self.get_mut(agent);
        record.remaining_elements_count += 1;
        let promise_group_type = record.promise_group_type;
        let PromiseCapabilityRecord {
            promise: _,
            resolve,
            reject,
        } = record.capability;
        let mut create = |reaction_type| {
            BuiltinPromiseResolvingFunction::new(
                agent,
                PromiseResolvingFunctionType::Element {
                    promise_group: self,
                    index,
                    reaction_type,
                },
                gc,
            )
            .into()
        };
        match promise_group_type {
            PromiseGroupType::All => (create(PromiseReactionType::Fulfill), reject.into()),
            PromiseGroupType::AllSettled => (
                create(PromiseReactionType::Fulfill),
                create(PromiseReactionType::Reject),
            ),
            PromiseGroupType::Any => (resolve.into(), create(PromiseReactionType::Reject)),
        }
    }

    /// The steps of a resolve or reject element function.
    pub(crate) fn settle<'gc>(
        self,
        agent: &mut Agent,
        reaction_type: PromiseReactionType,
        index: u32,
        value: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let group = self.bind(gc.nogc());
        let value = value.bind(gc.nogc());
        let index = index as usize;
        let record = group.get_mut(agent);
        // 1. Let F be the active function object.
        // 2. If F.[[AlreadyCalled]] is true, return undefined.
        // 3. Set F.[[AlreadyCalled]] to true.
        if core::mem::replace(&mut record.already_called[index], true) {
            return Ok(Value::Undefined);
        }
        let values = record.values;
        let value = if record.promise_group_type == PromiseGroupType::AllSettled {
            create_settled_object(agent, reaction_type, value, gc.nogc())
        } else {
            value
        };
        // Set values[thisIndex] to value.
        values.as_mut_slice(agent)[index] = Some(value.unbind());
        group.unbind().finish_element(agent, gc)
    }

    /// Count one element less that the group waits for. After the last one, the
    /// promise of the group gets its result.
    pub(crate) fn finish_element<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let group = self.bind(gc.nogc());
        let record = group.get_mut(agent);
        // Set remainingElementsCount.[[Value]] to
        // remainingElementsCount.[[Value]] - 1.
        record.remaining_elements_count -= 1;
        // If remainingElementsCount.[[Value]] = 0, then
        if record.remaining_elements_count > 0 {
            return Ok(Value::Undefined);
        }
        let values = record.values;
        let PromiseCapabilityRecord {
            promise: _,
            resolve,
            reject,
        } = record.capability;
        let (function, result) = if record.promise_group_type == PromiseGroupType::Any {
            // Return ? Call(resultCapability.[[Reject]], undefined, « error »).
            (reject, create_aggregate_error(agent, values, gc.nogc()))
        } else {
            // Return ? Call(resultCapability.[[Resolve]], undefined, « valuesArray »).
            (resolve, values.into())
        };
        call_function(
            agent,
            function.unbind(),
            Value::Undefined,
            Some(ArgumentsList::from_mut_value(&mut result.unbind())),
            gc,
        )
    }
}

/// Create the object that Promise.allSettled gives for one element.
fn create_settled_object<'a>(
    agent: &mut Agent,
    reaction_type: PromiseReactionType,
    value: Value<'a>,
    gc: NoGcScope<'a, '_>,
) -> Value<'a> {
    let (status, key) = match reaction_type {
        PromiseReactionType::Fulfill => {
            (BUILTIN_STRING_MEMORY.fulfilled, BUILTIN_STRING_MEMORY.value)
        }
        PromiseReactionType::Reject => {
            (BUILTIN_STRING_MEMORY.rejected, BUILTIN_STRING_MEMORY.reason)
        }
    };
    // Let obj be OrdinaryObjectCreate(%Object.prototype%).
    // Perform ! CreateDataPropertyOrThrow(obj, "status", status).
    // Perform ! CreateDataPropertyOrThrow(obj, key, value).
    OrdinaryObject::create_object(
        agent,
        Some(
            agent
                .current_realm_record()
                .intrinsics()
                .object_prototype()
                .into(),
        ),
        &[
            ObjectEntry::new_data_entry(BUILTIN_STRING_MEMORY.status.into(), status.into()),
            ObjectEntry::new_data_entry(key.into(), value.unbind()),
        ],
    )
    .expect("Should perform GC here")
    .bind(gc)
    .into()
}

/// Create the error that Promise.any gives when every element was rejected.
fn create_aggregate_error<'a>(
    agent: &mut Agent,
    errors: Array<'a>,
    gc: NoGcScope<'a, '_>,
) -> Value<'a> {
    // Let error be a newly created AggregateError object.
    let error_data = ErrorHeapData::new(
        ExceptionType::AggregateError,
        None,
        None,
        ErrorStack::capture(agent),
    );
    let error = agent.heap.create(error_data).bind(gc);
    // Perform ! DefinePropertyOrThrow(error, "errors", PropertyDescriptor {
    // [[Configurable]]: true, [[Enumerable]]: false, [[Writable]]: true,
    // [[Value]]: CreateArrayFromList(errors) }).
    unwrap_try(try_define_property_or_throw(
        agent,
        error,
        BUILTIN_STRING_MEMORY.errors.into(),
        PropertyDescriptor {
            value: Some(errors.unbind().into()),
            writable: Some(true),
            get: None,
            set: None,
            enumerable: Some(false),
            configurable: Some(true),
        },
        None,
        gc,
    ));
    error.into()
}

#[doc(hidden)]
impl AsRef<[PromiseGroupRecord<'static>]> for Agent {
    fn as_ref(&self) -> &[PromiseGroupRecord<'static>] {
        &self.heap.promise_group_records
    }
}

#[doc(hidden)]
impl AsMut<[PromiseGroupRecord<'static>]> for Agent {
    fn as_mut(&mut self) -> &mut [PromiseGroupRecord<'static>] {
        &mut self.heap.promise_group_records
    }
}

impl HeapMarkAndSweep for PromiseGroupRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            promise_group_type: _,
            remaining_elements_count: _,
            values,
            already_called: _,
            capability,
        } = self;
        values.mark_values(queues);
        capability.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            promise_group_type: _,
            remaining_elements_count: _,
            values,
            already_called: _,
            capability,
        } = self;
        values.sweep_values(compactions);
        capability.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for PromiseGroup<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.promise_group_records.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.promise_group_records.shift_index(&mut self.0);
    }
}

bindable_handle!(PromiseGroupRecord);

impl<'a> CreateHeapData<PromiseGroupRecord<'a>, PromiseGroup<'a>> for Heap {
    fn create(&mut self, data: PromiseGroupRecord<'a>) -> PromiseGroup<'a> {
        self.promise_group_records.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<PromiseGroupRecord<'static>>();
        PromiseGroup(BaseIndex::last(&self.promise_group_records))
    }
}
