// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        AbstractModule, Agent, Array, ArrayFromAsyncStep, AsyncGenerator, AwaitReaction,
        DisposableStack, Function, Object, Promise, Realm, ResultCapability, SourceTextModule,
    },
    engine::{Bindable, NoGcScope, bindable_handle},
    heap::{
        BaseIndex, CompactionLists, CreateHeapData, Heap, HeapMarkAndSweep, WorkQueues,
        arena_vec_access, index_handle,
    },
};

/// \[\[Type\]\]
///
/// fulfill or reject
///
/// The \[\[Type\]\] is used when \[\[Handler\]\] is empty to allow for
/// behaviour specific to the settlement type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromiseReactionType {
    Fulfill,
    Reject,
}

/// \[\[Handler\]\]
///
/// a JobCallback Record or empty
///
/// The function that should be applied to the incoming value, and whose
/// return value will govern what happens to the derived promise. If
/// \[\[Handler\]\] is empty, a function that depends on the value of
/// \[\[Type\]\] will be used instead.
#[derive(Debug, Clone, Copy)]
pub(crate) enum PromiseReactionHandler<'a> {
    JobCallback(Function<'a>),
    Await(AwaitReaction<'a>),
    AsyncGenerator(AsyncGenerator<'a>),
    /// See `unwrap` Abstract Closure in step 9 of
    /// AsyncFromSyncIteratorContinuation.
    AsyncFromSyncIterator {
        done: bool,
    },
    AsyncFromSyncIteratorClose(Object<'a>),
    AsyncModule(SourceTextModule<'a>),
    /// Await in AsyncDisposableStack.prototype.disposeAsync.
    AsyncDisposal(DisposableStack<'a>),
    /// Await in Array.fromAsync.
    ArrayFromAsync {
        variables: Array<'a>,
        step: ArrayFromAsyncStep,
    },
    DynamicImport {
        promise: Promise<'a>,
        module: AbstractModule<'a>,
    },
    DynamicImportEvaluate {
        promise: Promise<'a>,
        module: AbstractModule<'a>,
    },
    /// Closure that returns undefined.
    ReturnUndefined,
    Empty,
}
bindable_handle!(PromiseReactionHandler);

impl PromiseReactionHandler<'_> {
    /// The realm to record for a handler created now. Handlers that carry their
    /// own realm, or have none, need no record.
    pub(crate) fn realm<'gc>(self, agent: &Agent, gc: NoGcScope<'gc, '_>) -> Option<Realm<'gc>> {
        match self {
            Self::JobCallback(_) | Self::Await(_) | Self::ReturnUndefined | Self::Empty => None,
            Self::AsyncGenerator(_)
            | Self::AsyncFromSyncIterator { .. }
            | Self::AsyncFromSyncIteratorClose(_)
            | Self::AsyncModule(_)
            | Self::AsyncDisposal(_)
            | Self::ArrayFromAsync { .. }
            | Self::DynamicImport { .. }
            | Self::DynamicImportEvaluate { .. } => Some(agent.current_realm(gc)),
        }
    }
}

impl HeapMarkAndSweep for PromiseReactionHandler<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::JobCallback(function) => function.mark_values(queues),
            Self::Await(await_reaction_identifier) => await_reaction_identifier.mark_values(queues),
            Self::AsyncGenerator(async_generator) => async_generator.mark_values(queues),
            Self::AsyncFromSyncIterator { done: _ } => {}
            Self::AsyncFromSyncIteratorClose(object) => object.mark_values(queues),
            Self::AsyncModule(module) => module.mark_values(queues),
            Self::AsyncDisposal(stack) => stack.mark_values(queues),
            Self::ArrayFromAsync { variables, step: _ } => variables.mark_values(queues),
            Self::DynamicImport { promise, module }
            | Self::DynamicImportEvaluate { promise, module } => {
                promise.mark_values(queues);
                module.mark_values(queues);
            }
            Self::ReturnUndefined | Self::Empty => {}
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::JobCallback(function) => function.sweep_values(compactions),
            Self::Await(await_reaction_identifier) => {
                await_reaction_identifier.sweep_values(compactions)
            }
            Self::AsyncGenerator(async_generator) => async_generator.sweep_values(compactions),
            Self::AsyncFromSyncIterator { done: _ } => {}
            Self::AsyncFromSyncIteratorClose(object) => object.sweep_values(compactions),
            Self::AsyncModule(module) => module.sweep_values(compactions),
            Self::AsyncDisposal(stack) => stack.sweep_values(compactions),
            Self::ArrayFromAsync { variables, step: _ } => variables.sweep_values(compactions),
            Self::DynamicImport { promise, module }
            | Self::DynamicImportEvaluate { promise, module } => {
                promise.sweep_values(compactions);
                module.sweep_values(compactions);
            }
            Self::ReturnUndefined | Self::Empty => {}
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PromiseReactionRecord<'a> {
    /// \[\[Capability\]\]
    ///
    /// a PromiseCapability Record or undefined
    ///
    /// The capabilities of the promise for which this record provides a
    /// reaction handler.
    pub(crate) capability: Option<ResultCapability<'a>>,
    /// \[\[Type\]\]
    pub(crate) reaction_type: PromiseReactionType,
    /// \[\[Handler\]\]
    ///
    /// a JobCallback Record or empty
    ///
    /// The function that should be applied to the incoming value, and whose
    /// return value will govern what happens to the derived promise. If
    /// \[\[Handler\]\] is empty, a function that depends on the value of
    /// \[\[Type\]\] will be used instead.
    pub(crate) handler: PromiseReactionHandler<'a>,
    /// The realm of a \[\[Handler\]\] that is a built-in function in the
    /// specification but has no function object here.
    pub(crate) handler_realm: Option<Realm<'a>>,
}
bindable_handle!(PromiseReactionRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(crate) struct PromiseReaction<'a>(BaseIndex<'a, PromiseReactionRecord<'static>>);
index_handle!(PromiseReaction);
arena_vec_access!(PromiseReaction, 'a, PromiseReactionRecord, promise_reaction_records);

impl PromiseReaction<'_> {}

impl HeapMarkAndSweep for PromiseReaction<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.promise_reaction_records.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions
            .promise_reaction_records
            .shift_index(&mut self.0);
    }
}

impl HeapMarkAndSweep for PromiseReactionRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            capability,
            reaction_type: _,
            handler,
            handler_realm,
        } = self;
        capability.mark_values(queues);
        handler.mark_values(queues);
        handler_realm.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            capability,
            reaction_type: _,
            handler,
            handler_realm,
        } = self;
        capability.sweep_values(compactions);
        handler.sweep_values(compactions);
        handler_realm.sweep_values(compactions);
    }
}

impl<'a> CreateHeapData<PromiseReactionRecord<'a>, PromiseReaction<'a>> for Heap {
    fn create(&mut self, data: PromiseReactionRecord<'a>) -> PromiseReaction<'a> {
        self.promise_reaction_records.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<PromiseReactionRecord<'static>>();
        PromiseReaction(BaseIndex::last(&self.promise_reaction_records))
    }
}
