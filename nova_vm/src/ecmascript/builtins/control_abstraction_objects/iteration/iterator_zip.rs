// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, Array, BUILTIN_STRING_MEMORY, ExceptionType, InternalMethods,
        IteratorHelper, IteratorHelperClosure, JsError, JsResult, MaybeInvalidIteratorRecord,
        Object, OrdinaryObject, PrimitiveHandling, PropertyKey, ScopedIteratorHelper, String,
        Value, get, get_iterator, get_iterator_flattenable, iterator_close_all,
        iterator_close_with_value,
    },
    engine::{
        Bindable, GcScope, NoGcScope, Scopable, ScopableCollection, Scoped, bindable_handle,
        trivially_bindable,
    },
    heap::{CompactionLists, HeapMarkAndSweep, ObjectEntry, WorkQueues},
};

/// What the zipping functions do once one of the iterators has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IteratorZipMode {
    /// End as well.
    Shortest,
    /// Go on until every iterator has ended.
    Longest,
    /// Throw an error unless all iterators end together.
    Strict,
}
trivially_bindable!(IteratorZipMode);

/// Captures of the closure of [IteratorZip ( iters, mode, padding, finishResults )](https://tc39.es/ecma262/#sec-iteratorzip)
#[derive(Debug, Clone)]
pub(crate) struct IteratorZip<'a> {
    mode: IteratorZipMode,
    /// The iterators, with None in place of those that are not open anymore.
    ///
    /// NOTE: In the spec this is two lists, iters and openIters. No value is
    /// ever asked of an iterator that is not in openIters.
    iters: Vec<Option<MaybeInvalidIteratorRecord<'a>>>,
    /// Values that take the place of the values of iterators that have ended.
    padding: Vec<Value<'a>>,
    /// Property names of the results of `Iterator.zipKeyed`. This is None for
    /// `Iterator.zip`, whose results are Arrays.
    keys: Option<Vec<PropertyKey<'a>>>,
    results: Vec<Value<'a>>,
}
bindable_handle!(IteratorZip);

impl<'a> IteratorZip<'a> {
    /// Returns the iterators in openIters.
    pub(super) fn open_iterators(&self) -> impl Iterator<Item = Value<'a>> {
        self.iters
            .iter()
            .flatten()
            .map(|record| record.iterator.into())
    }
}

fn zip<'agent>(
    agent: &'agent Agent,
    helper: &ScopedIteratorHelper,
) -> &'agent IteratorZip<'static> {
    let IteratorHelperClosure::Zip(zip) = helper.get(agent).closure(agent) else {
        unreachable!()
    };
    zip
}

fn zip_mut<'agent>(
    agent: &'agent mut Agent,
    helper: &ScopedIteratorHelper,
) -> &'agent mut IteratorZip<'static> {
    let IteratorHelperClosure::Zip(zip) = helper.get(agent).closure_mut(agent) else {
        unreachable!()
    };
    zip
}

/// Performs IteratorCloseAll(openIters, completion).
fn close_open_iterators<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    completion: JsResult<()>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    let iterators = zip(agent, helper)
        .open_iterators()
        .collect::<Vec<_>>()
        .scope(agent, gc.nogc());
    iterator_close_all(agent, iterators, completion.unbind(), gc)
}

/// Performs IteratorCloseAll(openIters, ThrowCompletion(error)).
fn close_with_error<'gc, T: 'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    error: JsError,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, T> {
    match close_open_iterators(agent, helper, Err(error.unbind()), gc) {
        Ok(()) => unreachable!(),
        Err(error) => Err(error),
    }
}

/// Performs IteratorCloseAll(openIters, ThrowCompletion(a newly created
/// TypeError object)).
fn close_with_different_lengths<'gc, T: 'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, T> {
    let error = agent.throw_exception_with_static_message(
        ExceptionType::TypeError,
        "Iterators have different lengths",
        gc.nogc(),
    );
    close_with_error(agent, helper, error.unbind(), gc)
}

/// Closure of [IteratorZip ( iters, mode, padding, finishResults )](https://tc39.es/ecma262/#sec-iteratorzip)
pub(crate) fn resume_zip<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Option<Value<'gc>>> {
    let &IteratorZip {
        mode, ref iters, ..
    } = zip(agent, helper);
    let iter_count = iters.len();
    // a. If iterCount = 0, return ReturnCompletion(undefined).
    if iter_count == 0 {
        return Ok(None);
    }
    // b. Repeat,
    // i. Let results be a new empty List.
    zip_mut(agent, helper).results = Vec::with_capacity(iter_count);
    // ii. Assert: openIters is not empty.
    // iii. For each integer i such that 0 ≤ i < iterCount, in ascending order, do
    for i in 0..iter_count {
        // 1. Let iter be iters[i].
        let result = if let Some(iter) = zip(agent, helper).iters[i] {
            // 3. Else,
            // a. Let result be Completion(IteratorStepValue(iter)).
            let result = iter
                .step_value(agent, gc.reborrow())
                .unbind()
                .bind(gc.nogc());
            // b. If result is an abrupt completion, then
            // d. If result is done, then
            if !matches!(result, Ok(Some(_))) {
                // i. Remove iter from openIters.
                zip_mut(agent, helper).iters[i] = None;
            }
            match result {
                // b. If result is an abrupt completion, then
                // ii. Return ? IteratorCloseAll(openIters, result).
                Err(error) => return close_with_error(agent, helper, error.unbind(), gc),
                // c. Set result to ! result.
                Ok(result) => result,
            }
        } else {
            // 2. If iter is null, then
            // a. Assert: mode is "longest".
            debug_assert_eq!(mode, IteratorZipMode::Longest);
            None
        };
        let result = match (result, mode) {
            (Some(result), _) => result,
            // ii. If mode is "shortest", then
            (None, IteratorZipMode::Shortest) => {
                // i. Return ? IteratorCloseAll(openIters, ReturnCompletion(undefined)).
                return close_open_iterators(agent, helper, Ok(()), gc).map(|_| None);
            }
            // iii. Else if mode is "strict", then
            (None, IteratorZipMode::Strict) => {
                // i. If i ≠ 0, then
                if i != 0 {
                    // i. Return ? IteratorCloseAll(openIters, ThrowCompletion(a newly created TypeError object)).
                    return close_with_different_lengths(agent, helper, gc);
                }
                return check_that_others_have_ended(agent, helper, iter_count, gc).map(|_| None);
            }
            // iv. Else,
            // i. Assert: mode is "longest".
            (None, IteratorZipMode::Longest) => {
                let IteratorZip { iters, padding, .. } = zip(agent, helper);
                // ii. If openIters is empty, return ReturnCompletion(undefined).
                if iters.iter().all(|iter| iter.is_none()) {
                    return Ok(None);
                }
                // iii. Set iters[i] to null.
                // iv. Set result to padding[i].
                padding[i].bind(gc.nogc())
            }
        };
        // 4. Append result to results.
        zip_mut(agent, helper).results.push(result.unbind());
    }
    // iv. Set results to finishResults(results).
    // v. Let completion be Completion(Yield(results)).
    finish_results(agent, helper, gc.into_nogc()).map(Some)
}

/// Checks that all iterators end after the first one did, for mode "strict".
fn check_that_others_have_ended<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    iter_count: usize,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, ()> {
    // ii. For each integer k such that 1 ≤ k < iterCount, in ascending order, do
    for k in 1..iter_count {
        // i. Assert: iters[k] is not null.
        let iter = zip(agent, helper).iters[k].expect("Zipped iterator is not open");
        // ii. Let open be Completion(IteratorStep(iters[k])).
        let open = iter.step(agent, gc.reborrow()).unbind().bind(gc.nogc());
        if !matches!(open, Ok(Some(_))) {
            // iii. If open is an abrupt completion, then
            // v. If open is done, then
            // i. Remove iters[k] from openIters.
            zip_mut(agent, helper).iters[k] = None;
        }
        match open {
            // iii. If open is an abrupt completion, then
            // ii. Return ? IteratorCloseAll(openIters, open).
            Err(error) => return close_with_error(agent, helper, error.unbind(), gc),
            // iv. Set open to ! open.
            // v. If open is done, then
            Ok(None) => {}
            // vi. Else,
            // i. Return ? IteratorCloseAll(openIters, ThrowCompletion(a newly created TypeError object)).
            Ok(Some(_)) => return close_with_different_lengths(agent, helper, gc),
        }
    }
    // iii. Return ReturnCompletion(undefined).
    Ok(())
}

/// The closures finishResults of `Iterator.zip` and `Iterator.zipKeyed`.
fn finish_results<'gc>(
    agent: &mut Agent,
    helper: &ScopedIteratorHelper,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let IteratorZip { keys, results, .. } = zip_mut(agent, helper);
    let results = core::mem::take(results);
    let Some(keys) = keys else {
        // a. Return CreateArrayFromList(results).
        return Ok(Array::from_slice(agent, &results, gc).into());
    };
    // a. Let obj be OrdinaryObjectCreate(null).
    // b. For each integer i such that 0 ≤ i < iterCount, in ascending order, do
    // i. Perform ! CreateDataPropertyOrThrow(obj, keys[i], results[i]).
    // c. Return obj.
    let entries = keys
        .iter()
        .zip(results)
        .map(|(key, result)| ObjectEntry::new_data_entry(*key, result))
        .collect::<Vec<_>>();
    OrdinaryObject::create_object(agent, None, &entries)
        .map(|obj| obj.into())
        .map_err(|err| agent.throw_allocation_exception(err, gc))
}

/// ### [Iterator.zip ( iterables \[ , options \] )](https://tc39.es/ecma262/#sec-iterator.zip)
pub(crate) fn iterator_zip<'gc>(
    agent: &mut Agent,
    _this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = arguments.get(1).scope(agent, gc.nogc());
    // 1. If iterables is not an Object, throw a TypeError exception.
    let iterables = require_iterables(agent, arguments.get(0), gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    let (mode, padding_option) = get_zip_options(agent, options.get(agent), gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    let padding_option = padding_option.map(|option| option.scope(agent, gc.nogc()));
    // 6. Let iters be a new empty List.
    // 7. Let padding be a new empty List.
    let helper = create_zip_helper(agent, mode, None, gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    // 8. Let inputIter be ? GetIterator(iterables, sync).
    let input_iter = get_iterator(agent, iterables.get(agent).into(), false, gc.reborrow())
        .unbind()?
        .bind(gc.nogc())
        .scope(agent, gc.nogc());
    // 9. Let next be not-started.
    // 10. Repeat, while next is not done,
    loop {
        // a. Set next to Completion(IteratorStepValue(inputIter)).
        let next = input_iter
            .get(agent)
            .step_value(agent, gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        let next = match next {
            // c. If next is not done, then
            Ok(Some(next)) => next,
            Ok(None) => break,
            // b. IfAbruptCloseIterators(next, iters).
            Err(error) => return close_with_error(agent, &helper, error.unbind(), gc),
        };
        // i. Let iter be Completion(GetIteratorFlattenable(next, reject-primitives)).
        let iter = get_iterator_flattenable(
            agent,
            next.unbind(),
            PrimitiveHandling::RejectPrimitives,
            gc.reborrow(),
        )
        .unbind()
        .bind(gc.nogc());
        match iter {
            // iv. Append iter to iters.
            Ok(iter) => zip_mut(agent, &helper).iters.push(Some(iter.unbind())),
            Err(error) => {
                // ii. Let needClosing be the list-concatenation of « inputIter » and iters.
                let mut need_closing = vec![input_iter.get(agent).iterator.into()];
                need_closing.extend(zip(agent, &helper).open_iterators());
                let need_closing = need_closing.scope(agent, gc.nogc());
                // iii. IfAbruptCloseIterators(iter, needClosing).
                return iterator_close_all(agent, need_closing, Err(error.unbind()), gc)
                    .map(|_| unreachable!());
            }
        }
    }
    // 11. Let iterCount be the number of elements in iters.
    let iter_count = zip(agent, &helper).iters.len();
    // 12. If mode is "longest", then
    // b. Else,
    if let Some(padding_option) = padding_option {
        // i. Let paddingIter be Completion(GetIterator(paddingOption, sync)).
        let padding_iter = get_iterator(
            agent,
            padding_option.get(agent).into(),
            false,
            gc.reborrow(),
        )
        .unbind()
        .bind(gc.nogc());
        let padding_iter = match padding_iter {
            Ok(padding_iter) => padding_iter.scope(agent, gc.nogc()),
            // ii. IfAbruptCloseIterators(paddingIter, iters).
            Err(error) => return close_with_error(agent, &helper, error.unbind(), gc),
        };
        // iii. Let usingIterator be true.
        let mut using_iterator = true;
        // iv. Repeat iterCount times:
        // 1. If usingIterator is true, then
        while using_iterator && zip(agent, &helper).padding.len() < iter_count {
            // a. Set next to Completion(IteratorStepValue(paddingIter)).
            let next = padding_iter
                .get(agent)
                .step_value(agent, gc.reborrow())
                .unbind()
                .bind(gc.nogc());
            match next {
                // d. Else,
                // i. Append next to padding.
                Ok(Some(next)) => zip_mut(agent, &helper).padding.push(next.unbind()),
                // c. If next is done, then
                // i. Set usingIterator to false.
                Ok(None) => using_iterator = false,
                // b. IfAbruptCloseIterators(next, iters).
                Err(error) => return close_with_error(agent, &helper, error.unbind(), gc),
            }
        }
        // v. If usingIterator is true, then
        if using_iterator {
            // 1. Let completion be Completion(IteratorClose(paddingIter, NormalCompletion(unused))).
            let completion = iterator_close_with_value(
                agent,
                padding_iter.get(agent).iterator,
                Value::Undefined,
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc());
            // 2. IfAbruptCloseIterators(completion, iters).
            if let Err(error) = completion {
                return close_with_error(agent, &helper, error.unbind(), gc);
            }
        }
    }
    if mode == IteratorZipMode::Longest {
        // a. If paddingOption is undefined, then
        // i. Repeat iterCount times:
        // 1. Append undefined to padding.
        // b. iv. 2. If usingIterator is false, append undefined to padding.
        zip_mut(agent, &helper)
            .padding
            .resize(iter_count, Value::Undefined);
    }
    // 13. Let finishResults be a new Abstract Closure with parameters (results) that captures nothing [...]
    // 14. Return IteratorZip(iters, mode, padding, finishResults).
    Ok(helper.get(agent).into())
}

/// ### [Iterator.zipKeyed ( iterables \[ , options \] )](https://tc39.es/ecma262/#sec-iterator.zipkeyed)
pub(crate) fn iterator_zip_keyed<'gc>(
    agent: &mut Agent,
    _this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let options = arguments.get(1).scope(agent, gc.nogc());
    // 1. If iterables is not an Object, throw a TypeError exception.
    let iterables = require_iterables(agent, arguments.get(0), gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    let (mode, padding_option) = get_zip_options(agent, options.get(agent), gc.reborrow())
        .unbind()?
        .bind(gc.nogc());
    let padding_option = padding_option.map(|option| option.scope(agent, gc.nogc()));
    // 6. Let iters be a new empty List.
    // 7. Let padding be a new empty List.
    // 9. Let keys be a new empty List.
    let helper = create_zip_helper(agent, mode, Some(vec![]), gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    // 8. Let allKeys be ? iterables.[[OwnPropertyKeys]]().
    let all_keys = iterables
        .get(agent)
        .internal_own_property_keys(agent, gc.reborrow())
        .unbind()?
        .scope(agent, gc.nogc());
    // 10. For each element key of allKeys, do
    for key in all_keys.iter(agent) {
        // a. Let propertyDesc be Completion(iterables.[[GetOwnProperty]](key)).
        let property_desc = iterables
            .get(agent)
            .internal_get_own_property(agent, key.get(gc.nogc()).unbind(), gc.reborrow())
            .unbind()
            .bind(gc.nogc());
        match property_desc {
            // c. If propertyDesc is not undefined and propertyDesc.[[Enumerable]] is true, then
            Ok(Some(property_desc)) if property_desc.enumerable == Some(true) => {}
            Ok(_) => continue,
            // b. IfAbruptCloseIterators(propertyDesc, iters).
            Err(error) => return close_with_error(agent, &helper, error.unbind(), gc),
        }
        // i. Let value be Completion(Get(iterables, key)).
        let value = get(
            agent,
            iterables.get(agent),
            key.get(gc.nogc()).unbind(),
            gc.reborrow(),
        )
        .unbind()
        .bind(gc.nogc());
        let iter = match value {
            // iii. If value is not undefined, then
            Ok(Value::Undefined) => continue,
            // 2. Let iter be Completion(GetIteratorFlattenable(value, reject-primitives)).
            Ok(value) => get_iterator_flattenable(
                agent,
                value.unbind(),
                PrimitiveHandling::RejectPrimitives,
                gc.reborrow(),
            )
            .unbind()
            .bind(gc.nogc()),
            Err(error) => Err(error),
        };
        match iter {
            Ok(iter) => {
                let key = key.get(gc.nogc()).unbind();
                let zip = zip_mut(agent, &helper);
                // 1. Append key to keys.
                zip.keys.get_or_insert_default().push(key);
                // 4. Append iter to iters.
                zip.iters.push(Some(iter.unbind()));
            }
            // ii. IfAbruptCloseIterators(value, iters).
            // 3. IfAbruptCloseIterators(iter, iters).
            Err(error) => return close_with_error(agent, &helper, error.unbind(), gc),
        }
    }
    // 11. Let iterCount be the number of elements in iters.
    let iter_count = zip(agent, &helper).iters.len();
    // 12. If mode is "longest", then
    // b. Else,
    if let Some(padding_option) = padding_option {
        // i. For each element key of keys, do
        for i in 0..iter_count {
            let key = zip(agent, &helper).keys.as_ref().unwrap()[i];
            // 1. Let value be Completion(Get(paddingOption, key)).
            let value = get(agent, padding_option.get(agent), key, gc.reborrow())
                .unbind()
                .bind(gc.nogc());
            match value {
                // 3. Append value to padding.
                Ok(value) => zip_mut(agent, &helper).padding.push(value.unbind()),
                // 2. IfAbruptCloseIterators(value, iters).
                Err(error) => return close_with_error(agent, &helper, error.unbind(), gc),
            }
        }
    }
    if mode == IteratorZipMode::Longest {
        // a. If paddingOption is undefined, then
        // i. Repeat iterCount times:
        // 1. Append undefined to padding.
        zip_mut(agent, &helper)
            .padding
            .resize(iter_count, Value::Undefined);
    }
    // 13. Let finishResults be a new Abstract Closure with parameters (results) that captures keys and iterCount [...]
    // 14. Return IteratorZip(iters, mode, padding, finishResults).
    Ok(helper.get(agent).into())
}

fn require_iterables<'a>(
    agent: &mut Agent,
    iterables: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, Object<'a>> {
    Object::try_from(iterables.bind(gc)).map_err(|_| {
        agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Iterables are not an object",
            gc,
        )
    })
}

fn create_zip_helper<'a>(
    agent: &mut Agent,
    mode: IteratorZipMode,
    keys: Option<Vec<PropertyKey>>,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, IteratorHelper<'a>> {
    IteratorHelper::create(
        agent,
        None,
        IteratorHelperClosure::Zip(Box::new(IteratorZip {
            mode,
            iters: Vec::new(),
            padding: Vec::new(),
            keys: keys.unbind(),
            results: Vec::new(),
        })),
        gc,
    )
}

/// Performs the steps with which `Iterator.zip` and `Iterator.zipKeyed` get
/// mode and paddingOption out of their options.
fn get_zip_options<'gc>(
    agent: &mut Agent,
    options: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, (IteratorZipMode, Option<Object<'gc>>)> {
    let options = options.bind(gc.nogc());
    // 2. Set options to ? GetOptionsObject(options).
    if options.is_undefined() {
        return Ok((IteratorZipMode::Shortest, None));
    }
    let Ok(options) = Object::try_from(options) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Options are not an object",
            gc.into_nogc(),
        ));
    };
    let scoped_options: Scoped<'_, Object<'static>> = options.scope(agent, gc.nogc());
    // 3. Let mode be ? GetStringOption(options, "mode", reject, « "shortest", "longest", "strict" », "shortest").
    let mode = get(
        agent,
        options.unbind(),
        BUILTIN_STRING_MEMORY.mode.into(),
        gc.reborrow(),
    )
    .unbind()?
    .bind(gc.nogc());
    let mode = if mode.is_undefined() {
        Some(IteratorZipMode::Shortest)
    } else if let Ok(mode) = String::try_from(mode) {
        match mode.as_str(agent) {
            Some("shortest") => Some(IteratorZipMode::Shortest),
            Some("longest") => Some(IteratorZipMode::Longest),
            Some("strict") => Some(IteratorZipMode::Strict),
            _ => None,
        }
    } else {
        None
    };
    let Some(mode) = mode else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Option 'mode' is not \"shortest\", \"longest\", or \"strict\"",
            gc.into_nogc(),
        ));
    };
    // 4. Let paddingOption be undefined.
    // 5. If mode is "longest", then
    if mode != IteratorZipMode::Longest {
        return Ok((mode, None));
    }
    // a. Set paddingOption to ? Get(options, "padding").
    let padding_option = get(
        agent,
        scoped_options.get(agent),
        BUILTIN_STRING_MEMORY.padding.into(),
        gc.reborrow(),
    )
    .unbind()?;
    let gc = gc.into_nogc();
    let padding_option = padding_option.bind(gc);
    // b. If paddingOption is not undefined and paddingOption is not an Object, throw a TypeError exception.
    if padding_option.is_undefined() {
        Ok((mode, None))
    } else if let Ok(padding_option) = Object::try_from(padding_option) {
        Ok((mode, Some(padding_option)))
    } else {
        Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Option 'padding' is not an object",
            gc,
        ))
    }
}

impl HeapMarkAndSweep for IteratorZip<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            mode: _,
            iters,
            padding,
            keys,
            results,
        } = self;
        iters.mark_values(queues);
        padding.mark_values(queues);
        keys.mark_values(queues);
        results.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            mode: _,
            iters,
            padding,
            keys,
            results,
        } = self;
        iters.sweep_values(compactions);
        padding.sweep_values(compactions);
        keys.sweep_values(compactions);
        results.sweep_values(compactions);
    }
}
