// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, Array, BUILTIN_STRING_MEMORY, Behaviour, Builtin, ExceptionType,
        Function, InternalMethods, InternalSlots, IteratorZip, JsError, JsResult,
        MaybeInvalidIteratorRecord, Object, OrdinaryObject, PrimitiveHandling, Realm, String,
        Value, builders::OrdinaryObjectBuilder, call_function, create_iter_result_object,
        get_iterator_flattenable, get_iterator_from_method, get_object_method, iterator_close_all,
        iterator_close_with_error, iterator_close_with_value, object_handle, resume_zip,
        throw_not_callable, to_boolean,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, ScopableCollection, Scoped, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapMarkAndSweep, HeapSweepWeakReference, WellKnownSymbols, WorkQueues, arena_vec_access,
    },
};

/// ### [27.1.2 Iterator Helper Objects](https://tc39.es/ecma262/#sec-iterator-helper-objects)
///
/// An Iterator Helper object is an ordinary object that represents a lazy
/// transformation of some specific source iterator object. There is not a named
/// constructor for Iterator Helper objects. Instead, Iterator Helper objects
/// are created by calling certain methods of Iterator instance objects.
///
/// The objects that `Iterator.from` returns for iterators which don't inherit
/// from `Iterator.prototype` are of this type too. The methods of one kind
/// don't accept the other.
///
/// #### Example
///
/// ```javascript
/// [1, 2, 3].values().map((value) => value * 2)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct IteratorHelper<'a>(BaseIndex<'a, IteratorHelperRecord<'static>>);
object_handle!(IteratorHelper);
arena_vec_access!(IteratorHelper, 'a, IteratorHelperRecord, iterator_helpers);

#[derive(Debug, Clone)]
pub(crate) struct IteratorHelperRecord<'a> {
    backing_object: OrdinaryObject<'a>,
    /// ### \[\[GeneratorState]]
    state: IteratorHelperState,
    /// Underlying iterator of the closures that go through the values of one
    /// iterator.
    iterated: Option<MaybeInvalidIteratorRecord<'a>>,
    closure: IteratorHelperClosure<'a>,
}
bindable_handle!(IteratorHelperRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IteratorHelperState {
    SuspendedStart,
    SuspendedYield,
    Executing,
    Completed,
}

/// Abstract Closure of an Iterator Helper object, with the values that it
/// captures and those that it keeps from one Yield to the next.
#[derive(Debug, Clone)]
pub(crate) enum IteratorHelperClosure<'a> {
    /// The closure has nothing left to yield, and no iterator left to close.
    End,
    Map {
        mapper: CountedFunction<'a>,
    },
    Filter {
        predicate: CountedFunction<'a>,
    },
    FlatMap {
        mapper: CountedFunction<'a>,
        inner: Option<MaybeInvalidIteratorRecord<'a>>,
    },
    Take {
        remaining: Limit,
    },
    Drop {
        remaining: Limit,
    },
    Chunks {
        chunk_size: u32,
        buffer: Vec<Value<'a>>,
    },
    Windows {
        window_size: u32,
        allow_partial: bool,
        buffer: Vec<Value<'a>>,
    },
    Concat {
        /// \[\[OpenMethod]] and \[\[Iterable]] of the iterables that are left,
        /// from last to first.
        iterables: Vec<(Function<'a>, Object<'a>)>,
        inner: Option<MaybeInvalidIteratorRecord<'a>>,
    },
    Zip(Box<IteratorZip<'a>>),
    /// The object is not an Iterator Helper: it wraps an iterator to give it
    /// the methods of `Iterator.prototype`.
    Wrapper,
}
bindable_handle!(IteratorHelperClosure);

/// Number of values that `take` still lets through or that `drop` still leaves
/// out. None stands for infinity.
pub(crate) type Limit = Option<u64>;

/// Function that is called with a value and the number of earlier calls.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CountedFunction<'a> {
    function: Function<'a>,
    counter: i64,
}

impl<'a> From<Function<'a>> for CountedFunction<'a> {
    fn from(function: Function<'a>) -> Self {
        Self {
            function,
            counter: 0,
        }
    }
}

pub(crate) type ScopedIteratorHelper<'a> = Scoped<'a, IteratorHelper<'static>>;

impl<'a> IteratorHelper<'a> {
    pub(crate) fn create(
        agent: &mut Agent,
        iterated: Option<MaybeInvalidIteratorRecord>,
        closure: IteratorHelperClosure,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, Self> {
        let intrinsics = agent.current_realm_record().intrinsics();
        let prototype = match closure {
            IteratorHelperClosure::Wrapper => intrinsics.wrap_for_valid_iterator_prototype(),
            _ => intrinsics.iterator_helper_prototype(),
        };
        let backing_object = OrdinaryObject::create_object(agent, Some(prototype.into()), &[])
            .map_err(|err| agent.throw_allocation_exception(err, gc))?;
        let helper: IteratorHelper = agent.heap.create(IteratorHelperRecord {
            backing_object: backing_object.unbind(),
            state: IteratorHelperState::SuspendedStart,
            iterated: iterated.unbind(),
            closure: closure.unbind(),
        });
        Ok(helper.bind(gc))
    }

    pub(crate) fn closure(self, agent: &Agent) -> &IteratorHelperClosure<'static> {
        &self.unbind().get(agent).closure
    }

    pub(crate) fn closure_mut(self, agent: &mut Agent) -> &mut IteratorHelperClosure<'static> {
        &mut self.unbind().get_mut(agent).closure
    }

    fn is_wrapper(self, agent: &Agent) -> bool {
        matches!(self.closure(agent), IteratorHelperClosure::Wrapper)
    }

    fn iterated(self, agent: &Agent) -> MaybeInvalidIteratorRecord<'a> {
        self.get(agent)
            .iterated
            .expect("Iterator Helper has no underlying iterator")
    }

    /// Returns the iterators that have to be closed if no more values are asked
    /// of the object. The last one is to be closed first.
    fn open_iterators(self, agent: &Agent) -> Vec<Value<'a>> {
        let IteratorHelperRecord {
            iterated, closure, ..
        } = self.get(agent);
        let mut iterators: Vec<Value> = Vec::new();
        iterators.extend(iterated.iter().map(|record| Value::from(record.iterator)));
        match closure {
            IteratorHelperClosure::FlatMap { inner, .. }
            | IteratorHelperClosure::Concat { inner, .. } => {
                iterators.extend(inner.iter().map(|record| Value::from(record.iterator)));
            }
            IteratorHelperClosure::Zip(zip) => iterators.extend(zip.open_iterators()),
            _ => {}
        }
        iterators
    }

    /// Lets go of everything that the closure holds.
    fn end(self, agent: &mut Agent) {
        let record = self.unbind().get_mut(agent);
        record.iterated = None;
        record.closure = IteratorHelperClosure::End;
    }

    fn complete(self, agent: &mut Agent) {
        self.end(agent);
        self.get_mut(agent).state = IteratorHelperState::Completed;
    }
}

/// Runs the closure of an Iterator Helper object until its next Yield, and
/// returns the value that it yields. Returns None if the closure returns
/// instead.
fn resume<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    match helper.get(agent).closure(agent) {
        IteratorHelperClosure::End => Ok(None),
        IteratorHelperClosure::Map { .. } => resume_map(agent, helper, gc),
        IteratorHelperClosure::Filter { .. } => resume_filter(agent, helper, gc),
        IteratorHelperClosure::FlatMap { .. } => resume_flat_map(agent, helper, gc),
        IteratorHelperClosure::Take { .. } => resume_take(agent, helper, gc),
        IteratorHelperClosure::Drop { .. } => resume_drop(agent, helper, gc),
        IteratorHelperClosure::Chunks { .. } => resume_chunks(agent, helper, gc),
        IteratorHelperClosure::Windows { .. } => resume_windows(agent, helper, gc),
        IteratorHelperClosure::Concat { .. } => resume_concat(agent, helper, gc),
        IteratorHelperClosure::Zip(_) => resume_zip(agent, helper, gc),
        IteratorHelperClosure::Wrapper => unreachable!(),
    }
}

/// Performs IteratorStepValue(iterated).
fn step_value<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    helper.get(agent).iterated(agent).step_value(agent, gc)
}

/// Performs IteratorClose(iterated, ThrowCompletion(error)).
fn close_with_error<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    error: JsError,
    gc: GcScope<'gc, '_>,
) -> JsError<'gc> {
    let iterator = helper.get(agent).iterated(agent).iterator;
    iterator_close_with_error(agent, iterator, error, gc)
}

/// Performs Call(function, undefined, « value, counter ») and adds one to the
/// counter.
fn call_with_counter<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    value: Value,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let (IteratorHelperClosure::Map { mapper: function }
    | IteratorHelperClosure::Filter {
        predicate: function,
    }
    | IteratorHelperClosure::FlatMap {
        mapper: function, ..
    }) = helper.get(agent).closure_mut(agent)
    else {
        unreachable!()
    };
    let CountedFunction { function, counter } = {
        let current = *function;
        // NOTE: The spec counts in Numbers, which stay at 2**53 forever. It
        // takes centuries to get there.
        function.counter += 1;
        current
    };
    let counter = Value::from_i64(agent, counter, gc.nogc()).unbind();
    call_function(
        agent,
        function,
        Value::Undefined,
        Some(ArgumentsList::from_mut_slice(&mut [
            value.unbind(),
            counter,
        ])),
        gc,
    )
}

/// Closure of [27.1.4.8 Iterator.prototype.map ( mapper )](https://tc39.es/ecma262/#sec-iterator.prototype.map)
fn resume_map<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    // i. Let value be ? IteratorStepValue(iterated).
    let Some(value) = step_value(agent, helper, gc.reborrow())
        .unbind()?
        .bind(gc.nogc())
    else {
        // ii. If value is done, return ReturnCompletion(undefined).
        return Ok(None);
    };
    // iii. Let mapped be Completion(Call(mapper, undefined, « value, counter »)).
    // vii. Set counter to counter + 1𝔽.
    let mapped = call_with_counter(agent, helper, value.unbind(), gc.reborrow())
        .unbind()
        .bind(gc.nogc());
    match mapped {
        // v. Let completion be Completion(Yield(mapped)).
        Ok(mapped) => Ok(Some(mapped.unbind())),
        // iv. IfAbruptCloseIterator(mapped, iterated).
        Err(error) => Err(close_with_error(agent, helper, error.unbind(), gc)),
    }
}

/// Closure of [27.1.4.4 Iterator.prototype.filter ( predicate )](https://tc39.es/ecma262/#sec-iterator.prototype.filter)
fn resume_filter<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    loop {
        // i. Let value be ? IteratorStepValue(iterated).
        let Some(value) = step_value(agent, helper, gc.reborrow())
            .unbind()?
            .bind(gc.nogc())
        else {
            // ii. If value is done, return ReturnCompletion(undefined).
            return Ok(None);
        };
        let scoped_value = value.scope(agent, gc.nogc());
        // iii. Let selected be Completion(Call(predicate, undefined, « value, counter »)).
        // vii. Set counter to counter + 1𝔽.
        let selected = call_with_counter(agent, helper, value.unbind(), gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        // SAFETY: scoped_value is not shared.
        let value = unsafe { scoped_value.take(agent) }.bind(gc.nogc());
        match selected {
            // v. If ToBoolean(selected) is true, then
            // 1. Let completion be Completion(Yield(value)).
            Ok(selected) if to_boolean(agent, selected) => return Ok(Some(value.unbind())),
            Ok(_) => {}
            // iv. IfAbruptCloseIterator(selected, iterated).
            Err(error) => return Err(close_with_error(agent, helper, error.unbind(), gc)),
        }
    }
}

/// Closure of [27.1.4.6 Iterator.prototype.flatMap ( mapper )](https://tc39.es/ecma262/#sec-iterator.prototype.flatmap)
fn resume_flat_map<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    loop {
        let IteratorHelperClosure::FlatMap { inner, .. } = helper.get(agent).closure(agent) else {
            unreachable!()
        };
        // viii. Repeat, while innerAlive is true,
        if let Some(inner) = *inner {
            // 1. Let innerValue be Completion(IteratorStepValue(innerIterator)).
            let inner_value = inner
                .step_value(agent, gc.reborrow())
                .unbind()
                .bind(gc.nogc());
            match inner_value {
                // 4. Else,
                // a. Let completion be Completion(Yield(innerValue)).
                Ok(Some(inner_value)) => return Ok(Some(inner_value.unbind())),
                // 3. If innerValue is done, then
                // a. Set innerAlive to false.
                Ok(None) => set_inner(agent, helper, None),
                // 2. IfAbruptCloseIterator(innerValue, iterated).
                Err(error) => return Err(close_with_error(agent, helper, error.unbind(), gc)),
            }
        }
        // i. Let value be ? IteratorStepValue(iterated).
        let Some(value) = step_value(agent, helper, gc.reborrow())
            .unbind()?
            .bind(gc.nogc())
        else {
            // ii. If value is done, return ReturnCompletion(undefined).
            return Ok(None);
        };
        // iii. Let mapped be Completion(Call(mapper, undefined, « value, counter »)).
        // x. Set counter to counter + 1𝔽.
        let mapped = call_with_counter(agent, helper, value.unbind(), gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        let inner_iterator = match mapped {
            // v. Let innerIterator be Completion(GetIteratorFlattenable(mapped, reject-primitives)).
            Ok(mapped) => get_iterator_flattenable(
                agent,
                mapped.unbind(),
                PrimitiveHandling::RejectPrimitives,
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc()),
            Err(error) => Err(error),
        };
        match inner_iterator {
            // vii. Let innerAlive be true.
            Ok(inner_iterator) => set_inner(agent, helper, Some(inner_iterator)),
            // iv. IfAbruptCloseIterator(mapped, iterated).
            // vi. IfAbruptCloseIterator(innerIterator, iterated).
            Err(error) => return Err(close_with_error(agent, helper, error.unbind(), gc)),
        }
    }
}

/// Sets the iterator that `flatMap` or `concat` are going through.
fn set_inner(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    iterator_record: Option<MaybeInvalidIteratorRecord>,
) {
    let (IteratorHelperClosure::FlatMap { inner, .. }
    | IteratorHelperClosure::Concat { inner, .. }) = helper.get(agent).closure_mut(agent)
    else {
        unreachable!()
    };
    *inner = iterator_record.unbind();
}

/// Closure of [27.1.4.11 Iterator.prototype.take ( limit )](https://tc39.es/ecma262/#sec-iterator.prototype.take)
fn resume_take<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    // i. If remaining is +0𝔽, then
    // ii. Set remaining to remaining - 1𝔽.
    if !count_down(agent, helper) {
        // 1. Return ? IteratorClose(iterated, ReturnCompletion(undefined)).
        let iterator = helper.get(agent).iterated(agent).iterator;
        return iterator_close_with_value(agent, iterator, Value::Undefined, gc).map(|_| None);
    }
    // iii. Let value be ? IteratorStepValue(iterated).
    // iv. If value is done, return ReturnCompletion(undefined).
    // v. Let completion be Completion(Yield(value)).
    step_value(agent, helper, gc)
}

/// Closure of [27.1.4.2 Iterator.prototype.drop ( limit )](https://tc39.es/ecma262/#sec-iterator.prototype.drop)
fn resume_drop<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    // ii. Repeat, while remaining > +0𝔽,
    // 1. Set remaining to remaining - 1𝔽.
    while count_down(agent, helper) {
        // 2. Let next be ? IteratorStep(iterated).
        let next = helper
            .get(agent)
            .iterated(agent)
            .step(agent, gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        // 3. If next is done, return ReturnCompletion(undefined).
        if next.is_none() {
            return Ok(None);
        }
    }
    // iii. Repeat,
    // 1. Let value be ? IteratorStepValue(iterated).
    // 2. If value is done, return ReturnCompletion(undefined).
    // 3. Let completion be Completion(Yield(value)).
    step_value(agent, helper, gc)
}

/// Subtracts one from the values that remain to be taken or dropped. Returns
/// false if there were none.
fn count_down(agent: &mut Agent, helper: &ScopedIteratorHelper) -> bool {
    let (IteratorHelperClosure::Take { remaining } | IteratorHelperClosure::Drop { remaining }) =
        helper.get(agent).closure_mut(agent)
    else {
        unreachable!()
    };
    match remaining {
        Some(0) => false,
        Some(remaining) => {
            *remaining -= 1;
            true
        }
        None => true,
    }
}

/// Closure of [Iterator.prototype.chunks ( chunkSize )](https://tc39.es/ecma262/#sec-iterator.prototype.chunks)
fn resume_chunks<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    loop {
        // i. Let value be ? IteratorStepValue(iterated).
        let value = step_value(agent, helper, gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let IteratorHelperClosure::Chunks { chunk_size, buffer } =
            helper.get(agent).closure_mut(agent)
        else {
            unreachable!()
        };
        let is_last = value.is_none();
        // iii. Append value to buffer.
        buffer.extend(value.unbind());
        // ii. If value is done, then
        // iv. If the number of elements in buffer is ℝ(chunkSize), then
        if is_last || buffer.len() == *chunk_size as usize {
            // 3. Set buffer to a new empty List.
            let buffer = core::mem::take(buffer);
            if is_last {
                // NOTE: The underlying iterator is not closed if the last
                // Yield has an abrupt completion.
                helper.get(agent).end(agent);
            }
            // 1. If buffer is not empty, then
            // a. Perform Completion(Yield(CreateArrayFromList(buffer))).
            // 2. Return ReturnCompletion(undefined).
            return Ok((!buffer.is_empty())
                .then(|| Array::from_slice(agent, &buffer, gc.into_nogc()).into()));
        }
    }
}

/// Closure of [Iterator.prototype.windows ( windowSize \[ , undersized \] )](https://tc39.es/ecma262/#sec-iterator.prototype.windows)
fn resume_windows<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    loop {
        // i. Let value be ? IteratorStepValue(iterated).
        let value = step_value(agent, helper, gc.reborrow())
            .unbind()?
            .bind(gc.nogc());
        let IteratorHelperClosure::Windows {
            window_size,
            allow_partial,
            buffer,
        } = helper.get(agent).closure_mut(agent)
        else {
            unreachable!()
        };
        let window_size = *window_size as usize;
        // ii. If value is done, then
        let Some(value) = value else {
            // 1. If undersized is "allow-partial", buffer is not empty, and
            //    the number of elements in buffer < ℝ(windowSize), then
            let yields_buffer = *allow_partial && !buffer.is_empty() && buffer.len() < window_size;
            let buffer = core::mem::take(buffer);
            // NOTE: The underlying iterator is not closed if the last Yield
            // has an abrupt completion.
            helper.get(agent).end(agent);
            // a. Perform Completion(Yield(CreateArrayFromList(buffer))).
            // 2. Return ReturnCompletion(undefined).
            return Ok(
                yields_buffer.then(|| Array::from_slice(agent, &buffer, gc.into_nogc()).into())
            );
        };
        // iii. If the number of elements in buffer is ℝ(windowSize), then
        if buffer.len() == window_size {
            // 1. Remove the first element from buffer.
            buffer.remove(0);
        }
        // iv. Append value to buffer.
        buffer.push(value.unbind());
        // v. If the number of elements in buffer is ℝ(windowSize), then
        if buffer.len() == window_size {
            // 1. Let completion be Completion(Yield(CreateArrayFromList(buffer))).
            let buffer = buffer.clone();
            return Ok(Some(
                Array::from_slice(agent, &buffer, gc.into_nogc()).into(),
            ));
        }
    }
}

/// Closure of [Iterator.concat ( ...items )](https://tc39.es/ecma262/#sec-iterator.concat)
fn resume_concat<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    // a. For each Record iterable of iterables, do
    loop {
        let IteratorHelperClosure::Concat { iterables, inner } =
            helper.get(agent).closure_mut(agent)
        else {
            unreachable!()
        };
        // v. Repeat, while innerAlive is true,
        if let Some(inner) = *inner {
            // 1. Let innerValue be ? IteratorStepValue(iteratorRecord).
            let inner_value = inner
                .step_value(agent, gc.reborrow())
                .unbind()?
                .bind(gc.nogc());
            // 3. Else,
            // a. Let completion be Completion(Yield(innerValue)).
            if inner_value.is_some() {
                return Ok(inner_value.unbind());
            }
            // 2. If innerValue is done, then
            // a. Set innerAlive to false.
            set_inner(agent, helper, None);
        } else if let Some((open_method, iterable)) = iterables.pop() {
            // i. Let iterator be ? Call(iterable.[[OpenMethod]], iterable.[[Iterable]]).
            // ii. If iterator is not an Object, throw a TypeError exception.
            // iii. Let iteratorRecord be ? GetIteratorDirect(iterator).
            let iterator_record =
                get_iterator_from_method(agent, iterable.into(), open_method, gc.reborrow())
                    .unbind()?
                    .bind(gc.nogc());
            // iv. Let innerAlive be true.
            set_inner(agent, helper, Some(iterator_record));
        } else {
            // b. Return ReturnCompletion(undefined).
            return Ok(None);
        }
    }
}

impl<'a> InternalSlots<'a> for IteratorHelper<'a> {
    #[inline(always)]
    fn get_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        Some(self.get(agent).backing_object.unbind())
    }

    fn set_backing_object(self, _agent: &mut Agent, _backing_object: OrdinaryObject<'static>) {
        unreachable!();
    }

    fn create_backing_object(self, _: &mut Agent) -> OrdinaryObject<'static> {
        unreachable!();
    }
}

impl<'a> InternalMethods<'a> for IteratorHelper<'a> {}

impl<'a> CreateHeapData<IteratorHelperRecord<'a>, IteratorHelper<'a>> for Heap {
    fn create(&mut self, data: IteratorHelperRecord<'a>) -> IteratorHelper<'a> {
        self.alloc_counter += core::mem::size_of::<IteratorHelperRecord<'static>>();
        self.iterator_helpers.push(data.unbind());
        IteratorHelper(BaseIndex::last(&self.iterator_helpers))
    }
}

impl HeapMarkAndSweep for IteratorHelper<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.iterator_helpers.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.iterator_helpers.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for IteratorHelper<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions
            .iterator_helpers
            .shift_weak_index(self.0)
            .map(Self)
    }
}

impl HeapMarkAndSweep for IteratorHelperRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            backing_object,
            state: _,
            iterated,
            closure,
        } = self;
        backing_object.mark_values(queues);
        iterated.mark_values(queues);
        closure.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            backing_object,
            state: _,
            iterated,
            closure,
        } = self;
        backing_object.sweep_values(compactions);
        iterated.sweep_values(compactions);
        closure.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for IteratorHelperClosure<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::End | Self::Take { remaining: _ } | Self::Drop { remaining: _ } => {}
            Self::Map { mapper: function }
            | Self::Filter {
                predicate: function,
            } => function.mark_values(queues),
            Self::FlatMap { mapper, inner } => {
                mapper.mark_values(queues);
                inner.mark_values(queues);
            }
            Self::Chunks {
                chunk_size: _,
                buffer,
            }
            | Self::Windows {
                window_size: _,
                allow_partial: _,
                buffer,
            } => buffer.mark_values(queues),
            Self::Concat { iterables, inner } => {
                iterables.mark_values(queues);
                inner.mark_values(queues);
            }
            Self::Zip(zip) => zip.mark_values(queues),
            Self::Wrapper => {}
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::End | Self::Take { remaining: _ } | Self::Drop { remaining: _ } => {}
            Self::Map { mapper: function }
            | Self::Filter {
                predicate: function,
            } => function.sweep_values(compactions),
            Self::FlatMap { mapper, inner } => {
                mapper.sweep_values(compactions);
                inner.sweep_values(compactions);
            }
            Self::Chunks {
                chunk_size: _,
                buffer,
            }
            | Self::Windows {
                window_size: _,
                allow_partial: _,
                buffer,
            } => buffer.sweep_values(compactions),
            Self::Concat { iterables, inner } => {
                iterables.sweep_values(compactions);
                inner.sweep_values(compactions);
            }
            Self::Zip(zip) => zip.sweep_values(compactions),
            Self::Wrapper => {}
        }
    }
}

impl HeapMarkAndSweep for CountedFunction<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            function,
            counter: _,
        } = self;
        function.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            function,
            counter: _,
        } = self;
        function.sweep_values(compactions);
    }
}

/// ### [27.1.2.1 The %IteratorHelperPrototype% Object](https://tc39.es/ecma262/#sec-%iteratorhelperprototype%-object)
pub(crate) struct IteratorHelperPrototype;

struct IteratorHelperPrototypeNext;
impl Builtin for IteratorHelperPrototypeNext {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.next;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorHelperPrototype::next);
}

struct IteratorHelperPrototypeReturn;
impl Builtin for IteratorHelperPrototypeReturn {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#return;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(IteratorHelperPrototype::r#return);
}

impl IteratorHelperPrototype {
    /// ### [27.1.2.1.1 %IteratorHelperPrototype%.next ( )](https://tc39.es/ecma262/#sec-%iteratorhelperprototype%.next)
    fn next<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Return ? GeneratorResume(this value, undefined, "Iterator Helper").
        let helper = require_iterator_helper(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        match helper.get(agent).state {
            IteratorHelperState::SuspendedStart | IteratorHelperState::SuspendedYield => {}
            IteratorHelperState::Executing => {
                return Err(throw_already_running(agent, gc.into_nogc()));
            }
            IteratorHelperState::Completed => {
                return create_iter_result_object(agent, Value::Undefined, true, gc.into_nogc())
                    .map(|result| result.into());
            }
        }
        helper.get_mut(agent).state = IteratorHelperState::Executing;
        let scoped_helper = helper.scope(agent, gc.nogc());
        let result = resume(agent, &scoped_helper, gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        // SAFETY: scoped_helper is not shared.
        let helper = unsafe { scoped_helper.take(agent) }.bind(gc.nogc());
        if let Ok(Some(_)) = result {
            helper.get_mut(agent).state = IteratorHelperState::SuspendedYield;
        } else {
            helper.complete(agent);
        }
        let result = result.unbind()?;
        let done = result.is_none();
        create_iter_result_object(
            agent,
            result.unwrap_or(Value::Undefined),
            done,
            gc.into_nogc(),
        )
        .map(|result| result.into())
    }

    /// ### [27.1.2.1.2 %IteratorHelperPrototype%.return ( )](https://tc39.es/ecma262/#sec-%iteratorhelperprototype%.return)
    fn r#return<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let obj be this value.
        // 2. Perform ? RequireInternalSlot(obj, [[UnderlyingIterators]]).
        // 3. Assert: obj has a [[GeneratorState]] internal slot.
        let obj = require_iterator_helper(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        let state = match obj.get(agent).state {
            // 4. If obj.[[GeneratorState]] is suspended-start, then
            // a. Set obj.[[GeneratorState]] to completed.
            IteratorHelperState::SuspendedStart => IteratorHelperState::Completed,
            // 5. Let completion be ReturnCompletion(undefined).
            // 6. Return ? GeneratorResumeAbrupt(obj, completion, "Iterator Helper").
            // NOTE: Every closure closes its open iterators and ends if a
            // Yield has a return completion.
            IteratorHelperState::SuspendedYield => IteratorHelperState::Executing,
            IteratorHelperState::Executing => {
                return Err(throw_already_running(agent, gc.into_nogc()));
            }
            IteratorHelperState::Completed => {
                return create_iter_result_object(agent, Value::Undefined, true, gc.into_nogc())
                    .map(|result| result.into());
            }
        };
        obj.get_mut(agent).state = state;
        let iterators = obj.open_iterators(agent).scope(agent, gc.nogc());
        let scoped_obj = obj.scope(agent, gc.nogc());
        // c. Perform ? IteratorCloseAll(obj.[[UnderlyingIterators]], NormalCompletion(unused)).
        let result = iterator_close_all(agent, iterators, Ok(()), gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        // SAFETY: scoped_obj is not shared.
        unsafe { scoped_obj.take(agent) }.complete(agent);
        result.unbind()?;
        // d. Return CreateIteratorResultObject(undefined, true).
        create_iter_result_object(agent, Value::Undefined, true, gc.into_nogc())
            .map(|result| result.into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let iterator_prototype = intrinsics.iterator_prototype();
        let this = intrinsics.iterator_helper_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(3)
            .with_prototype(iterator_prototype)
            .with_builtin_function_property::<IteratorHelperPrototypeNext>()
            .with_builtin_function_property::<IteratorHelperPrototypeReturn>()
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Iterator_Helper.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}

/// Performs RequireInternalSlot(value, \[\[UnderlyingIterators]]).
fn require_iterator_helper<'a>(
    agent: &mut Agent,
    value: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, IteratorHelper<'a>> {
    match value {
        Value::IteratorHelper(helper) if !helper.is_wrapper(agent) => Ok(helper.unbind().bind(gc)),
        _ => Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "'this' is not an Iterator Helper",
            gc,
        )),
    }
}

fn throw_already_running<'a>(agent: &mut Agent, gc: NoGcScope<'a, '_>) -> JsError<'a> {
    agent.throw_exception_with_static_message(
        ExceptionType::TypeError,
        "Iterator Helper is already running",
        gc,
    )
}

/// ### [27.1.3.2.1.1 The %WrapForValidIteratorPrototype% Object](https://tc39.es/ecma262/#sec-%wrapforvaliditeratorprototype%-object)
pub(crate) struct WrapForValidIteratorPrototype;

struct WrapForValidIteratorPrototypeNext;
impl Builtin for WrapForValidIteratorPrototypeNext {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.next;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(WrapForValidIteratorPrototype::next);
}

struct WrapForValidIteratorPrototypeReturn;
impl Builtin for WrapForValidIteratorPrototypeReturn {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.r#return;
    const LENGTH: u8 = 0;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(WrapForValidIteratorPrototype::r#return);
}

impl WrapForValidIteratorPrototype {
    /// ### [27.1.3.2.1.1.1 %WrapForValidIteratorPrototype%.next ( )](https://tc39.es/ecma262/#sec-%wrapforvaliditeratorprototype%.next)
    fn next<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let obj be this value.
        // 2. Perform ? RequireInternalSlot(obj, [[Iterated]]).
        // 3. Let iteratorRecord be obj.[[Iterated]].
        let MaybeInvalidIteratorRecord {
            iterator,
            next_method,
        } = require_iterated(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc());
        // 4. Return ? Call(iteratorRecord.[[NextMethod]], iteratorRecord.[[Iterator]]).
        let Some(next_method) = next_method else {
            return Err(throw_not_callable(agent, gc.into_nogc()));
        };
        call_function(
            agent,
            next_method.unbind(),
            iterator.unbind().into(),
            None,
            gc,
        )
    }

    /// ### [27.1.3.2.1.1.2 %WrapForValidIteratorPrototype%.return ( )](https://tc39.es/ecma262/#sec-%wrapforvaliditeratorprototype%.return)
    fn r#return<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let obj be this value.
        // 2. Perform ? RequireInternalSlot(obj, [[Iterated]]).
        // 3. Let iterator be obj.[[Iterated]].[[Iterator]].
        // 4. Assert: iterator is an Object.
        let iterator = require_iterated(agent, this_value, gc.nogc())
            .unbind()?
            .bind(gc.nogc())
            .iterator;
        let scoped_iterator = iterator.scope(agent, gc.nogc());
        // 5. Let returnMethod be ? GetMethod(iterator, "return").
        let return_method = get_object_method(
            agent,
            iterator.unbind(),
            BUILTIN_STRING_MEMORY.r#return.into(),
            gc.reborrow(),
        )
        .unbind()?
        .bind(gc.nogc());
        // 6. If returnMethod is undefined, then
        let Some(return_method) = return_method else {
            // a. Return CreateIteratorResultObject(undefined, true).
            return create_iter_result_object(agent, Value::Undefined, true, gc.into_nogc())
                .map(|result| result.into());
        };
        // SAFETY: scoped_iterator is not shared.
        let iterator = unsafe { scoped_iterator.take(agent) }.bind(gc.nogc());
        // 7. Return ? Call(returnMethod, iterator).
        call_function(
            agent,
            return_method.unbind(),
            iterator.unbind().into(),
            None,
            gc,
        )
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let iterator_prototype = intrinsics.iterator_prototype();
        let this = intrinsics.wrap_for_valid_iterator_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(2)
            .with_prototype(iterator_prototype)
            .with_builtin_function_property::<WrapForValidIteratorPrototypeNext>()
            .with_builtin_function_property::<WrapForValidIteratorPrototypeReturn>()
            .build();
    }
}

/// Performs RequireInternalSlot(value, \[\[Iterated]]) and returns
/// value.\[\[Iterated]].
fn require_iterated<'a>(
    agent: &mut Agent,
    value: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, MaybeInvalidIteratorRecord<'a>> {
    match value {
        Value::IteratorHelper(wrapper) if wrapper.is_wrapper(agent) => {
            Ok(wrapper.unbind().bind(gc).iterated(agent))
        }
        _ => Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "'this' is not a wrapped iterator",
            gc,
        )),
    }
}
