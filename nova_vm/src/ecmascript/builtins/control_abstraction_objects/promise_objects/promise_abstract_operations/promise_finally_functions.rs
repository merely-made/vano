// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, ExecutionContext, Function,
        FunctionInternalProperties, JsError, JsResult, OrdinaryObject, Realm, String, Value,
        call_function, function_handle, invoke, promise_resolve,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapMarkAndSweep, HeapSweepWeakReference, WorkQueues, arena_vec_access,
    },
};

#[derive(Debug, Clone, Copy)]
enum PromiseFinallyFunctionType<'a> {
    ResolveFinally {
        on_finally: Function<'a>,
        /// Promise constructor
        c: Function<'a>,
    },
    RejectFinally {
        on_finally: Function<'a>,
        /// Promise constructor
        c: Function<'a>,
    },
    ReturnValue {
        value: Value<'a>,
    },
    ThrowReason {
        reason: JsError<'a>,
    },
}
bindable_handle!(PromiseFinallyFunctionType);

/// ### [27.2.1.3.1 Promise Finally Functions](https://tc39.es/ecma262/#sec-promise.prototype.finally)
///
/// A promise finally function is an abstract closure
/// \[\[Promise\]\] and \[\[AlreadyResolved\]\] internal slots.
///
/// The "length" property of a promise reject function is 1𝔽.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PromiseFinallyFunctionHeapData<'a> {
    backing_object: Option<OrdinaryObject<'a>>,
    /// \[\[Realm\]\]
    realm: Realm<'a>,
    resolve_type: PromiseFinallyFunctionType<'a>,
}
bindable_handle!(PromiseFinallyFunctionHeapData);

/// Special functions created as part of `Promise.prototype.finally`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct BuiltinPromiseFinallyFunction<'a>(
    BaseIndex<'a, PromiseFinallyFunctionHeapData<'static>>,
);
function_handle!(BuiltinPromiseFinallyFunction);
arena_vec_access!(BuiltinPromiseFinallyFunction, 'a, PromiseFinallyFunctionHeapData, promise_finally_functions);

impl<'f> BuiltinPromiseFinallyFunction<'f> {
    pub(crate) fn create_finally_functions(
        agent: &mut Agent,
        c: Function<'f>,
        on_finally: Function<'f>,
        gc: NoGcScope<'f, '_>,
    ) -> (Self, Self) {
        (
            Self::new(
                agent,
                PromiseFinallyFunctionType::ResolveFinally { on_finally, c },
                gc,
            ),
            Self::new(
                agent,
                PromiseFinallyFunctionType::RejectFinally { on_finally, c },
                gc,
            ),
        )
    }

    fn new(
        agent: &mut Agent,
        resolve_type: PromiseFinallyFunctionType<'f>,
        gc: NoGcScope<'f, '_>,
    ) -> Self {
        let realm = agent.current_realm(gc);
        agent.heap.create(PromiseFinallyFunctionHeapData {
            backing_object: None,
            realm,
            resolve_type,
        })
    }

    /// Get the function's \[\[Realm\]\].
    pub(crate) fn realm(self, agent: &Agent) -> Realm<'f> {
        self.get(agent).realm
    }
}

impl<'a> FunctionInternalProperties<'a> for BuiltinPromiseFinallyFunction<'a> {
    fn get_name(self, _: &Agent) -> &String<'a> {
        &String::EMPTY_STRING
    }

    fn get_length(self, agent: &Agent) -> u32 {
        match self.get(agent).resolve_type {
            PromiseFinallyFunctionType::ResolveFinally { .. }
            | PromiseFinallyFunctionType::RejectFinally { .. } => 1,
            PromiseFinallyFunctionType::ReturnValue { .. }
            | PromiseFinallyFunctionType::ThrowReason { .. } => 0,
        }
    }

    #[inline(always)]
    fn get_function_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        self.unbind().get(agent).backing_object
    }

    fn set_function_backing_object(
        self,
        agent: &mut Agent,
        backing_object: OrdinaryObject<'static>,
    ) {
        assert!(
            self.get_mut(agent)
                .backing_object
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
        let argument = arguments_list.get(0).bind(gc.nogc());
        let PromiseFinallyFunctionHeapData {
            backing_object: _,
            realm,
            resolve_type,
        } = *f.get(agent);
        agent.push_execution_context(ExecutionContext {
            ecmascript_code: None,
            function: Some(f.unbind().into()),
            realm: realm.unbind(),
            script_or_module: None,
        });
        let result = match resolve_type {
            PromiseFinallyFunctionType::ResolveFinally { on_finally, c } => call_on_finally(
                agent,
                on_finally.unbind(),
                c.unbind(),
                // iii. Let returnValue be a new Abstract Closure with no
                //      parameters that captures value and performs the
                //      following steps when called:
                //      1. Return NormalCompletion(value).
                PromiseFinallyFunctionType::ReturnValue {
                    value: argument.unbind(),
                },
                gc,
            ),
            PromiseFinallyFunctionType::RejectFinally { on_finally, c } => call_on_finally(
                agent,
                on_finally.unbind(),
                c.unbind(),
                // iii. Let throwReason be a new Abstract Closure with no
                //      parameters that captures reason and performs the
                //      following steps when called:
                //      1. Return ThrowCompletion(reason).
                PromiseFinallyFunctionType::ThrowReason {
                    reason: JsError::new(argument.unbind()),
                },
                gc,
            ),
            PromiseFinallyFunctionType::ReturnValue { value } => {
                // 1. Return NormalCompletion(value).
                Ok(value.unbind().bind(gc.into_nogc()))
            }
            PromiseFinallyFunctionType::ThrowReason { reason } => {
                // 1. Return ThrowCompletion(reason).
                Err(reason.unbind().bind(gc.into_nogc()))
            }
        };
        agent.pop_execution_context();
        result
    }
}

/// The steps that the two finally functions share. `next` is what the "then"
/// method of the promise for the result of `on_finally` gets.
fn call_on_finally<'gc>(
    agent: &mut Agent,
    on_finally: Function,
    c: Function,
    next: PromiseFinallyFunctionType,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let on_finally = on_finally.bind(gc.nogc());
    let c = c.bind(gc.nogc()).scope(agent, gc.nogc());
    // The function exists before script runs, so that it keeps the value alive.
    let next = BuiltinPromiseFinallyFunction::new(agent, next.bind(gc.nogc()), gc.nogc())
        .scope(agent, gc.nogc());
    // i. Let result be ? Call(onFinally, undefined).
    let result = call_function(
        agent,
        on_finally.unbind(),
        Value::Undefined,
        None,
        gc.reborrow(),
    )
    .unbind()?
    .bind(gc.nogc());
    // ii. Let p be ? PromiseResolve(C, result).
    // SAFETY: not shared.
    let c = unsafe { c.take(agent) }.bind(gc.nogc());
    let p = promise_resolve(agent, c.unbind().into(), result.unbind(), gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    // iv. Let valueThunk be CreateBuiltinFunction(returnValue, 0, "", « »).
    // SAFETY: not shared.
    let next = unsafe { next.take(agent) }.bind(gc.nogc());
    // v. Return ? Invoke(p, "then", « valueThunk »).
    invoke(
        agent,
        p.unbind().into(),
        BUILTIN_STRING_MEMORY.then.to_property_key(),
        Some(ArgumentsList::from_mut_value(&mut next.unbind().into())),
        gc,
    )
}

impl<'a> CreateHeapData<PromiseFinallyFunctionHeapData<'a>, BuiltinPromiseFinallyFunction<'a>>
    for Heap
{
    fn create(
        &mut self,
        data: PromiseFinallyFunctionHeapData<'a>,
    ) -> BuiltinPromiseFinallyFunction<'a> {
        self.promise_finally_functions.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<PromiseFinallyFunctionHeapData<'static>>();

        BuiltinPromiseFinallyFunction(BaseIndex::last(&self.promise_finally_functions))
    }
}

impl HeapMarkAndSweep for BuiltinPromiseFinallyFunction<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.promise_finally_functions.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions
            .promise_finally_functions
            .shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for BuiltinPromiseFinallyFunction<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions
            .promise_finally_functions
            .shift_weak_index(self.0)
            .map(Self)
    }
}

impl HeapMarkAndSweep for PromiseFinallyFunctionHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            backing_object,
            realm,
            resolve_type,
        } = self;
        backing_object.mark_values(queues);
        realm.mark_values(queues);
        resolve_type.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            backing_object,
            realm,
            resolve_type,
        } = self;
        backing_object.sweep_values(compactions);
        realm.sweep_values(compactions);
        resolve_type.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for PromiseFinallyFunctionType<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            PromiseFinallyFunctionType::ResolveFinally { on_finally, c }
            | PromiseFinallyFunctionType::RejectFinally { on_finally, c } => {
                on_finally.mark_values(queues);
                c.mark_values(queues);
            }
            PromiseFinallyFunctionType::ReturnValue { value } => value.mark_values(queues),
            PromiseFinallyFunctionType::ThrowReason { reason } => reason.mark_values(queues),
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            PromiseFinallyFunctionType::ResolveFinally { on_finally, c }
            | PromiseFinallyFunctionType::RejectFinally { on_finally, c } => {
                on_finally.sweep_values(compactions);
                c.sweep_values(compactions);
            }
            PromiseFinallyFunctionType::ReturnValue { value } => value.sweep_values(compactions),
            PromiseFinallyFunctionType::ThrowReason { reason } => reason.sweep_values(compactions),
        }
    }
}
