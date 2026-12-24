// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, DisposableResource, ExceptionType, InternalMethods, InternalSlots, JsError,
        JsResult, OrdinaryObject, PromiseCapability, ProtoIntrinsics, Value,
        create_suppressed_error, object_handle, ordinary_object_create_with_intrinsics,
    },
    engine::{Bindable, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapMarkAndSweep, HeapSweepWeakReference, WorkQueues, arena_vec_access,
    },
};

/// ## [27.3 DisposableStack Objects](https://tc39.es/ecma262/#sec-disposablestack-objects)
///
/// A DisposableStack is an object that can be used to contain one or more
/// resources that should be disposed together.
///
/// AsyncDisposableStack objects are of this type too. The methods of one kind
/// don't accept the other.
///
/// #### Example
///
/// ```javascript
/// const stack = new DisposableStack();
/// stack.defer(() => console.log("disposed"));
/// stack.dispose();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct DisposableStack<'a>(BaseIndex<'a, DisposableStackRecord<'static>>);
object_handle!(DisposableStack);
arena_vec_access!(DisposableStack, 'a, DisposableStackRecord, disposable_stacks);

#[derive(Debug, Clone)]
pub(crate) struct DisposableStackRecord<'a> {
    object_index: Option<OrdinaryObject<'a>>,
    kind: DisposableStackKind,
    /// ### \[\[DisposableState]]
    state: DisposableState<'a>,
    /// ### \[\[DisposableResourceStack]]
    ///
    /// The resources that haven't been disposed yet.
    resources: Vec<DisposableResource<'a>>,
    disposal: Disposal<'a>,
}
bindable_handle!(DisposableStackRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisposableStackKind {
    /// A DisposableStack object.
    Sync,
    /// An AsyncDisposableStack object.
    Async,
    /// The resources that the `using` declarations of a running scope have
    /// added to its Environment Record. Script never sees the object.
    Scope,
}

#[derive(Debug, Clone, Copy)]
enum DisposableState<'a> {
    Pending,
    /// Another object has got \[\[DisposableResourceStack]].
    Moved(DisposableStack<'a>),
    Disposed,
}

/// State of the DisposeResources operation. It can stop at an Await, and a
/// stack is disposed only once.
#[derive(Debug, Clone)]
struct Disposal<'a> {
    /// ### outputCompletion
    completion: JsResult<'a, Option<Value<'a>>>,
    /// ### needsAwait
    needs_await: bool,
    /// ### hasAwaited
    has_awaited: bool,
    /// Capability of the promise that `disposeAsync` has returned.
    capability: Option<PromiseCapability<'a>>,
}

impl DisposableStackRecord<'_> {
    pub(crate) fn new(kind: DisposableStackKind) -> Self {
        Self {
            object_index: None,
            kind,
            state: DisposableState::Pending,
            resources: Vec::new(),
            disposal: Disposal {
                completion: Ok(None),
                needs_await: false,
                has_awaited: false,
                capability: None,
            },
        }
    }
}

impl<'a> DisposableStack<'a> {
    /// Creates the object for the resources of a running scope.
    pub(crate) fn new_scope(agent: &mut Agent) -> Self {
        agent
            .heap
            .create(DisposableStackRecord::new(DisposableStackKind::Scope))
    }

    pub(crate) fn is_disposed(self, agent: &Agent) -> bool {
        !matches!(self.get(agent).state, DisposableState::Pending)
    }

    /// Appends a resource to the List that was \[\[DisposableResourceStack]] of
    /// this object when AddDisposableResource was called. The getter of a
    /// dispose method can move or dispose the stack before it gets here.
    pub(crate) fn push(self, agent: &mut Agent, resource: DisposableResource) {
        let mut stack = self.unbind();
        while let DisposableState::Moved(target) = stack.get(agent).state {
            stack = target;
        }
        if matches!(stack.get(agent).state, DisposableState::Pending) {
            stack.get_mut(agent).resources.push(resource.unbind());
        }
    }

    /// Removes and returns the resource that is to be disposed next.
    pub(crate) fn pop(self, agent: &mut Agent) -> Option<DisposableResource<'a>> {
        self.unbind().get_mut(agent).resources.pop()
    }

    pub(crate) fn last(self, agent: &Agent) -> Option<DisposableResource<'a>> {
        self.unbind().get(agent).resources.last().copied()
    }

    /// Steps 4 to 9 of the `move` methods: gives the resources to a new object,
    /// whose prototype is the default one of the current realm.
    pub(crate) fn move_resources<'gc>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> DisposableStack<'gc> {
        let intrinsic = match self.get(agent).kind {
            DisposableStackKind::Sync => ProtoIntrinsics::DisposableStack,
            DisposableStackKind::Async => ProtoIntrinsics::AsyncDisposableStack,
            DisposableStackKind::Scope => unreachable!(),
        };
        let prototype = agent
            .current_realm_record()
            .intrinsics()
            .get_intrinsic_default_proto(intrinsic);
        // 4. Let newDisposableStack be OrdinaryObjectCreate(%DisposableStack.prototype%, « [[DisposableState]], [[DisposableResourceStack]] »).
        // 5. Set newDisposableStack.[[DisposableState]] to pending.
        let object = ordinary_object_create_with_intrinsics(agent, intrinsic, Some(prototype), gc);
        let Ok(target) = DisposableStack::try_from(object) else {
            unreachable!()
        };
        let source = self.unbind().get_mut(agent);
        // 7. Set disposableStack.[[DisposableResourceStack]] to a new empty List.
        let resources = core::mem::take(&mut source.resources);
        // 8. Set disposableStack.[[DisposableState]] to disposed.
        source.state = DisposableState::Moved(target.unbind());
        // 6. Set newDisposableStack.[[DisposableResourceStack]] to disposableStack.[[DisposableResourceStack]].
        target.unbind().get_mut(agent).resources = resources;
        // 9. Return newDisposableStack.
        target
    }

    /// Sets the stack's state to disposed and starts the DisposeResources
    /// operation with the given completion.
    pub(crate) fn begin_disposal(self, agent: &mut Agent, completion: Option<Value>) {
        let record = self.unbind().get_mut(agent);
        record.state = DisposableState::Disposed;
        record.disposal.completion = Ok(completion.unbind());
    }

    /// Like [`DisposableStack::begin_disposal`], for the async method.
    pub(crate) fn begin_async_disposal(self, agent: &mut Agent, capability: PromiseCapability) {
        self.begin_disposal(agent, Some(Value::Undefined));
        self.unbind().get_mut(agent).disposal.capability = Some(capability.unbind());
    }

    /// Returns true, and forgets about it, if an `await using` declaration with
    /// null or undefined still needs an Await.
    pub(crate) fn take_needed_await(self, agent: &mut Agent) -> bool {
        let disposal = &mut self.unbind().get_mut(agent).disposal;
        !disposal.has_awaited && core::mem::take(&mut disposal.needs_await)
    }

    pub(crate) fn set_needs_await(self, agent: &mut Agent) {
        self.unbind().get_mut(agent).disposal.needs_await = true;
    }

    pub(crate) fn set_has_awaited(self, agent: &mut Agent) {
        self.unbind().get_mut(agent).disposal.has_awaited = true;
    }

    /// Step 4.g of DisposeResources: adds an error to outputCompletion.
    pub(crate) fn add_error(self, agent: &mut Agent, error: JsError, gc: NoGcScope) {
        let stack = self.unbind();
        // The scope ends with an error that was thrown before the disposal.
        stack.get_mut(agent).state = DisposableState::Disposed;
        let error = match stack.get(agent).disposal.completion {
            // i. If outputCompletion is a throw completion, then
            // 1. Set result to result.[[Value]].
            // 2. Let suppressed be outputCompletion.[[Value]].
            // 3. Let error be a newly created SuppressedError object.
            // 4. Perform CreateNonEnumerableDataPropertyOrThrow(error, "error", result).
            // 5. Perform CreateNonEnumerableDataPropertyOrThrow(error, "suppressed", suppressed).
            // 6. Set outputCompletion to ThrowCompletion(error).
            Err(suppressed) => JsError::new(create_suppressed_error(
                agent,
                error.value(),
                suppressed.value(),
                gc,
            )),
            // ii. Else,
            // 1. Set outputCompletion to result.
            Ok(_) => error,
        };
        stack.get_mut(agent).disposal.completion = Err(error.unbind());
    }

    /// Returns outputCompletion.
    pub(crate) fn end_disposal<'gc>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> JsResult<'gc, Option<Value<'gc>>> {
        core::mem::replace(
            &mut self.unbind().get_mut(agent).disposal.completion,
            Ok(None),
        )
        .bind(gc)
    }

    pub(crate) fn take_capability<'gc>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> PromiseCapability<'gc> {
        self.unbind()
            .get_mut(agent)
            .disposal
            .capability
            .take()
            .expect("disposeAsync has no promise")
            .bind(gc)
    }
}

/// Performs RequireInternalSlot(value, \[\[DisposableState]]) or
/// RequireInternalSlot(value, \[\[AsyncDisposableState]]).
pub(crate) fn require_disposable_stack<'a>(
    agent: &mut Agent,
    value: Value,
    kind: DisposableStackKind,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, DisposableStack<'a>> {
    match value {
        Value::DisposableStack(stack) if stack.get(agent).kind == kind => {
            Ok(stack.unbind().bind(gc))
        }
        _ => Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            match kind {
                DisposableStackKind::Async => "'this' is not an AsyncDisposableStack",
                _ => "'this' is not a DisposableStack",
            },
            gc,
        )),
    }
}

/// Like [`require_disposable_stack`], and throws a ReferenceError if the stack
/// is disposed.
pub(crate) fn require_pending_stack<'a>(
    agent: &mut Agent,
    value: Value,
    kind: DisposableStackKind,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, DisposableStack<'a>> {
    let stack = require_disposable_stack(agent, value, kind, gc)?;
    if stack.is_disposed(agent) {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::ReferenceError,
            match kind {
                DisposableStackKind::Async => "AsyncDisposableStack is disposed",
                _ => "DisposableStack is disposed",
            },
            gc,
        ));
    }
    Ok(stack)
}

impl<'a> InternalSlots<'a> for DisposableStack<'a> {
    #[inline(always)]
    fn get_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        self.get(agent).object_index.unbind()
    }

    fn set_backing_object(self, agent: &mut Agent, backing_object: OrdinaryObject<'static>) {
        assert!(
            self.get_mut(agent)
                .object_index
                .replace(backing_object)
                .is_none()
        );
    }
}

impl<'a> InternalMethods<'a> for DisposableStack<'a> {}

impl<'a> CreateHeapData<DisposableStackRecord<'a>, DisposableStack<'a>> for Heap {
    fn create(&mut self, data: DisposableStackRecord<'a>) -> DisposableStack<'a> {
        self.alloc_counter += core::mem::size_of::<DisposableStackRecord<'static>>();
        self.disposable_stacks.push(data.unbind());
        DisposableStack(BaseIndex::last(&self.disposable_stacks))
    }
}

impl HeapMarkAndSweep for DisposableStack<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.disposable_stacks.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.disposable_stacks.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for DisposableStack<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions
            .disposable_stacks
            .shift_weak_index(self.0)
            .map(Self)
    }
}

impl HeapMarkAndSweep for DisposableStackRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            object_index,
            kind: _,
            state,
            resources,
            disposal,
        } = self;
        object_index.mark_values(queues);
        state.mark_values(queues);
        resources.mark_values(queues);
        disposal.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            object_index,
            kind: _,
            state,
            resources,
            disposal,
        } = self;
        object_index.sweep_values(compactions);
        state.sweep_values(compactions);
        resources.sweep_values(compactions);
        disposal.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for DisposableState<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::Moved(target) => target.mark_values(queues),
            Self::Pending | Self::Disposed => {}
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::Moved(target) => target.sweep_values(compactions),
            Self::Pending | Self::Disposed => {}
        }
    }
}

impl HeapMarkAndSweep for Disposal<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            completion,
            needs_await: _,
            has_awaited: _,
            capability,
        } = self;
        match completion {
            Ok(value) => value.mark_values(queues),
            Err(error) => error.mark_values(queues),
        }
        capability.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            completion,
            needs_await: _,
            has_awaited: _,
            capability,
        } = self;
        match completion {
            Ok(value) => value.sweep_values(compactions),
            Err(error) => error.sweep_values(compactions),
        }
        capability.sweep_values(compactions);
    }
}
