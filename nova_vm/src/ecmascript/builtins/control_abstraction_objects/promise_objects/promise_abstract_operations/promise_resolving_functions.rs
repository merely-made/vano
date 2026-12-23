// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, ExecutionContext, FunctionInternalProperties, JsResult,
        OrdinaryObject, PromiseCapability, PromiseReactionType, Realm, String, Value,
        function_handle,
    },
    engine::{Bindable, GcScope, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapMarkAndSweep, HeapSweepWeakReference, WorkQueues, arena_vec_access,
    },
};

use super::promise_group_record::PromiseGroup;

#[derive(Debug, Clone)]
pub(crate) enum PromiseResolvingFunctionType<'a> {
    /// ### [27.2.1.3.2 Promise Resolve Functions](https://tc39.es/ecma262/#sec-promise-resolve-functions)
    Resolve(PromiseCapability<'a>),
    /// ### [27.2.1.3.1 Promise Reject Functions](https://tc39.es/ecma262/#sec-promise-reject-functions)
    Reject(PromiseCapability<'a>),
    /// A resolve or reject **element** function of Promise.all,
    /// Promise.allSettled or Promise.any.
    Element {
        promise_group: PromiseGroup<'a>,
        /// \[\[Index\]\]
        index: u32,
        reaction_type: PromiseReactionType,
    },
}
bindable_handle!(PromiseResolvingFunctionType);

/// A promise resolving function is an anonymous built-in function that settles
/// a promise, or one element of a promise combinator.
///
/// The "length" property of a promise resolving function is 1𝔽.
#[derive(Debug, Clone)]
pub(crate) struct PromiseResolvingFunctionHeapData<'a> {
    object_index: Option<OrdinaryObject<'a>>,
    /// \[\[Realm\]\]
    realm: Realm<'a>,
    resolve_type: PromiseResolvingFunctionType<'a>,
}

/// Special built-in functions created to resolve or reject native [`Promise`]
/// objects.
///
/// [`Promise`]: crate::ecmascript::Promise
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct BuiltinPromiseResolvingFunction<'a>(
    BaseIndex<'a, PromiseResolvingFunctionHeapData<'static>>,
);
function_handle!(BuiltinPromiseResolvingFunction);
arena_vec_access!(BuiltinPromiseResolvingFunction, 'a, PromiseResolvingFunctionHeapData, promise_resolving_functions);

impl<'a> BuiltinPromiseResolvingFunction<'a> {
    pub(crate) fn new(
        agent: &mut Agent,
        resolve_type: PromiseResolvingFunctionType<'a>,
        gc: NoGcScope<'a, '_>,
    ) -> Self {
        let realm = agent.current_realm(gc);
        agent.heap.create(PromiseResolvingFunctionHeapData {
            object_index: None,
            realm,
            resolve_type,
        })
    }

    /// Get the function's \[\[Realm\]\].
    pub(crate) fn realm(self, agent: &Agent) -> Realm<'a> {
        self.get(agent).realm
    }
}

impl<'a> FunctionInternalProperties<'a> for BuiltinPromiseResolvingFunction<'a> {
    fn get_name(self, _: &Agent) -> &String<'a> {
        &String::EMPTY_STRING
    }

    fn get_length(self, _: &Agent) -> u32 {
        1
    }

    #[inline(always)]
    fn get_function_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        self.get(agent).object_index.unbind()
    }

    fn set_function_backing_object(
        self,
        agent: &mut Agent,
        backing_object: OrdinaryObject<'static>,
    ) {
        assert!(
            self.get_mut(agent)
                .object_index
                .replace(backing_object)
                .is_none()
        );
    }

    fn function_call<'gc>(
        self,
        agent: &mut Agent,
        _this_value: Value,
        arguments_list: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        agent.check_call_depth(gc.nogc()).unbind()?;
        let f = self.bind(gc.nogc());
        let value = arguments_list.get(0).bind(gc.nogc());
        let PromiseResolvingFunctionHeapData {
            object_index: _,
            realm,
            resolve_type,
        } = f.get(agent).clone();
        agent.push_execution_context(ExecutionContext {
            ecmascript_code: None,
            function: Some(f.unbind().into()),
            realm: realm.unbind(),
            script_or_module: None,
        });
        let result = match resolve_type {
            PromiseResolvingFunctionType::Resolve(promise_capability) => {
                promise_capability
                    .unbind()
                    .resolve(agent, value.unbind(), gc);
                Ok(Value::Undefined)
            }
            PromiseResolvingFunctionType::Reject(promise_capability) => {
                promise_capability.reject(agent, value, gc.nogc());
                Ok(Value::Undefined)
            }
            PromiseResolvingFunctionType::Element {
                promise_group,
                index,
                reaction_type,
            } => promise_group
                .unbind()
                .settle(agent, reaction_type, index, value.unbind(), gc),
        };
        agent.pop_execution_context();
        result
    }
}

impl<'a> CreateHeapData<PromiseResolvingFunctionHeapData<'a>, BuiltinPromiseResolvingFunction<'a>>
    for Heap
{
    fn create(
        &mut self,
        data: PromiseResolvingFunctionHeapData<'a>,
    ) -> BuiltinPromiseResolvingFunction<'a> {
        self.promise_resolving_functions.push(data.unbind());
        self.alloc_counter +=
            core::mem::size_of::<Option<PromiseResolvingFunctionHeapData<'static>>>();

        BuiltinPromiseResolvingFunction(BaseIndex::last(&self.promise_resolving_functions))
    }
}

impl HeapMarkAndSweep for BuiltinPromiseResolvingFunction<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.promise_resolving_functions.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions
            .promise_resolving_functions
            .shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for BuiltinPromiseResolvingFunction<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions
            .promise_resolving_functions
            .shift_weak_index(self.0)
            .map(Self)
    }
}

bindable_handle!(PromiseResolvingFunctionHeapData);

impl HeapMarkAndSweep for PromiseResolvingFunctionHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            object_index,
            realm,
            resolve_type,
        } = self;
        object_index.mark_values(queues);
        realm.mark_values(queues);
        resolve_type.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            object_index,
            realm,
            resolve_type,
        } = self;
        object_index.sweep_values(compactions);
        realm.sweep_values(compactions);
        resolve_type.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for PromiseResolvingFunctionType<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::Resolve(promise_capability) | Self::Reject(promise_capability) => {
                promise_capability.mark_values(queues)
            }
            Self::Element {
                promise_group,
                index: _,
                reaction_type: _,
            } => promise_group.mark_values(queues),
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::Resolve(promise_capability) | Self::Reject(promise_capability) => {
                promise_capability.sweep_values(compactions)
            }
            Self::Element {
                promise_group,
                index: _,
                reaction_type: _,
            } => promise_group.sweep_values(compactions),
        }
    }
}
