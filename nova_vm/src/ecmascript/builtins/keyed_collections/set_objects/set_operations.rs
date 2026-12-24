// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The methods of Set objects that combine or compare two Sets.

use core::ops::ControlFlow;

use super::{
    set_iterator_objects::SetIteratorPrototypeNext,
    set_prototype::{SetPrototypeHas, SetPrototypeValues, require_set_data_internal_slot},
};
use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, ExceptionType, Function,
        InternalSlots, JsError, JsResult, Object, ScopedIteratorRecord, Set, SetHeapData, String,
        TryGetResult, Value, builtins::keyed_collections::KeyedEntries, call_function, get,
        get_iterator_from_method, is_callable, iterator_close_with_value, to_boolean, to_number,
        try_get,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped},
    heap::{ArenaAccess, CreateHeapData, HeapMarkAndSweep},
};

struct SetOperations;

pub(super) struct SetPrototypeDifference;
impl Builtin for SetPrototypeDifference {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.difference;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::difference);
}
pub(super) struct SetPrototypeIntersection;
impl Builtin for SetPrototypeIntersection {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.intersection;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::intersection);
}
pub(super) struct SetPrototypeIsDisjointFrom;
impl Builtin for SetPrototypeIsDisjointFrom {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.isDisjointFrom;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::is_disjoint_from);
}
pub(super) struct SetPrototypeIsSubsetOf;
impl Builtin for SetPrototypeIsSubsetOf {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.isSubsetOf;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::is_subset_of);
}
pub(super) struct SetPrototypeIsSupersetOf;
impl Builtin for SetPrototypeIsSupersetOf {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.isSupersetOf;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::is_superset_of);
}
pub(super) struct SetPrototypeSymmetricDifference;
impl Builtin for SetPrototypeSymmetricDifference {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.symmetricDifference;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::symmetric_difference);
}
pub(super) struct SetPrototypeUnion;
impl Builtin for SetPrototypeUnion {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.union;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetOperations::union);
}

impl SetOperations {
    /// ### [24.2.4.5 Set.prototype.difference ( other )](https://tc39.es/ecma262/#sec-set.prototype.difference)
    fn difference<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let resultSetData be a copy of O.[[SetData]].
        let entries = set.get(agent).entries(agent).copy();
        let result = create_set(agent, entries, gc.nogc()).scope(agent, gc.nogc());
        // 5. If SetDataSize(O.[[SetData]]) ≤ otherRec.[[Size]], then
        if other.has_at_least(set.get(agent).entries(agent).len()) {
            // a. Let thisSize be the number of elements in O.[[SetData]].
            // b. Let index be 0.
            let mut position = 0;
            // c. Repeat, while index < thisSize,
            // i. Let e be resultSetData[index].
            // ii. If e is not EMPTY, then
            while let Some((e, next)) = result.get(agent).entries(agent).next(position) {
                // 1. Let inOther be ToBoolean(? Call(otherRec.[[Has]],
                //    otherRec.[[SetObject]], « e »)).
                let in_other = other
                    .has(agent, e, gc.reborrow())
                    .map_err(JsError::unbind)?;
                // 2. If inOther is true, then
                if in_other {
                    // a. Set resultSetData[index] to EMPTY.
                    // NOTE: Script can't reach the result, so the entry is
                    // still where it was. Its value may have moved.
                    let (e, _) = result.get(agent).entries(agent).next(position).unwrap();
                    result.get(agent).remove(agent, e);
                }
                // iii. Set index to index + 1.
                position = next;
            }
        } else {
            // 6. Else,
            // a. Let keysIter be ? GetIteratorFromMethod(otherRec.[[SetObject]], otherRec.[[Keys]]).
            let mut keys = other.keys(agent, gc.reborrow()).map_err(JsError::unbind)?;
            // b. Let next be NOT-STARTED.
            // c. Repeat, while next is not DONE,
            // i. Set next to ? IteratorStepValue(keysIter).
            // ii. If next is not DONE, then
            // 1. Set next to CanonicalizeKeyedCollectionKey(next).
            // 2. Let valueIndex be SetDataIndex(resultSetData, next).
            // 3. If valueIndex is not NOT-FOUND, then
            // a. Set resultSetData[valueIndex] to EMPTY.
            while let Some(next) = keys.next(agent, gc.reborrow()).unbind()? {
                result.get(agent).remove(agent, next);
            }
        }
        // 7. Let result be OrdinaryObjectCreate(%Set.prototype%, « [[SetData]] »).
        // 8. Set result.[[SetData]] to resultSetData.
        // 9. Return result.
        Ok(result.get(agent).into())
    }

    /// ### [24.2.4.9 Set.prototype.intersection ( other )](https://tc39.es/ecma262/#sec-set.prototype.intersection)
    fn intersection<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let resultSetData be a new empty List.
        let result = create_set(agent, KeyedEntries::default(), gc.nogc()).scope(agent, gc.nogc());
        // 5. If SetDataSize(O.[[SetData]]) ≤ otherRec.[[Size]], then
        if other.has_at_least(set.get(agent).entries(agent).len()) {
            // iii. If e is not EMPTY, then
            // 1. Let inOther be ToBoolean(? Call(otherRec.[[Has]],
            //    otherRec.[[SetObject]], « e »)).
            // 2. If inOther is true, then
            // a. NOTE: It is possible for earlier calls to otherRec.[[Has]]
            //    to remove and re-add an element of O.[[SetData]], which can
            //    cause the same element to be visited twice during this
            //    iteration.
            // b. If SetDataHas(resultSetData, e) is false, then
            // i. Append e to resultSetData.
            check_values(
                agent,
                &set,
                &other,
                |agent, e, in_other, gc| {
                    if in_other {
                        result.get(agent).insert(agent, e, gc)?;
                    }
                    Ok(true)
                },
                gc.reborrow(),
            )
            .unbind()?;
        } else {
            // 6. Else,
            // a. Let keysIter be ? GetIteratorFromMethod(otherRec.[[SetObject]], otherRec.[[Keys]]).
            let mut keys = other.keys(agent, gc.reborrow()).map_err(JsError::unbind)?;
            // b. Let next be NOT-STARTED.
            // c. Repeat, while next is not DONE,
            // i. Set next to ? IteratorStepValue(keysIter).
            // ii. If next is not DONE, then
            // 1. Set next to CanonicalizeKeyedCollectionKey(next).
            // 2. Let inThis be SetDataHas(O.[[SetData]], next).
            // 3. If inThis is true, then
            // a. NOTE: Because other is an arbitrary object, it is possible
            //    for its "keys" iterator to produce the same value more than
            //    once.
            // b. If SetDataHas(resultSetData, next) is false, then
            // i. Append next to resultSetData.
            while let Some(next) = keys.next(agent, gc.reborrow()).unbind()? {
                let next = next.bind(gc.nogc());
                if set.get(agent).contains(agent, next) {
                    result.get(agent).insert(agent, next, gc.nogc()).unbind()?;
                }
            }
        }
        // 7. Let result be OrdinaryObjectCreate(%Set.prototype%, « [[SetData]] »).
        // 8. Set result.[[SetData]] to resultSetData.
        // 9. Return result.
        Ok(result.get(agent).into())
    }

    /// ### [24.2.4.10 Set.prototype.isDisjointFrom ( other )](https://tc39.es/ecma262/#sec-set.prototype.isdisjointfrom)
    fn is_disjoint_from<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. If SetDataSize(O.[[SetData]]) ≤ otherRec.[[Size]], then
        if other.has_at_least(set.get(agent).entries(agent).len()) {
            // iii. If e is not EMPTY, then
            // 1. Let inOther be ToBoolean(? Call(otherRec.[[Has]],
            //    otherRec.[[SetObject]], « e »)).
            // 2. If inOther is true, return false.
            // 6. Return true.
            return check_values(agent, &set, &other, |_, _, in_other, _| Ok(!in_other), gc)
                .map(Value::from);
        }
        // 5. Else,
        // a. Let keysIter be ? GetIteratorFromMethod(otherRec.[[SetObject]], otherRec.[[Keys]]).
        let mut keys = other.keys(agent, gc.reborrow()).map_err(JsError::unbind)?;
        // b. Let next be NOT-STARTED.
        // c. Repeat, while next is not DONE,
        // i. Set next to ? IteratorStepValue(keysIter).
        // ii. If next is not DONE, then
        while let Some(next) = keys.next(agent, gc.reborrow()).unbind()? {
            // 1. If SetDataHas(O.[[SetData]], next) is true, then
            if set.get(agent).contains(agent, next) {
                // a. Perform ? IteratorClose(keysIter, NormalCompletion(UNUSED)).
                keys.close(agent, gc).map_err(JsError::unbind)?;
                // b. Return false.
                return Ok(false.into());
            }
        }
        // 6. Return true.
        Ok(true.into())
    }

    /// ### [24.2.4.11 Set.prototype.isSubsetOf ( other )](https://tc39.es/ecma262/#sec-set.prototype.issubsetof)
    fn is_subset_of<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. If SetDataSize(O.[[SetData]]) > otherRec.[[Size]], return false.
        if !other.has_at_least(set.get(agent).entries(agent).len()) {
            return Ok(false.into());
        }
        // 7. Repeat, while index < thisSize,
        // c. If e is not EMPTY, then
        // i. Let inOther be ToBoolean(? Call(otherRec.[[Has]],
        //    otherRec.[[SetObject]], « e »)).
        // ii. If inOther is false, return false.
        // 8. Return true.
        check_values(agent, &set, &other, |_, _, in_other, _| Ok(in_other), gc).map(Value::from)
    }

    /// ### [24.2.4.12 Set.prototype.isSupersetOf ( other )](https://tc39.es/ecma262/#sec-set.prototype.issupersetof)
    fn is_superset_of<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. If SetDataSize(O.[[SetData]]) < otherRec.[[Size]], return false.
        if f64::from(set.get(agent).entries(agent).len()) < other.size {
            return Ok(false.into());
        }
        // 5. Let keysIter be ? GetIteratorFromMethod(otherRec.[[SetObject]], otherRec.[[Keys]]).
        let mut keys = other.keys(agent, gc.reborrow()).map_err(JsError::unbind)?;
        // 6. Let next be NOT-STARTED.
        // 7. Repeat, while next is not DONE,
        // a. Set next to ? IteratorStepValue(keysIter).
        // b. If next is not DONE, then
        while let Some(next) = keys.next(agent, gc.reborrow()).unbind()? {
            // i. If SetDataHas(O.[[SetData]], next) is false, then
            if !set.get(agent).contains(agent, next) {
                // 1. Perform ? IteratorClose(keysIter, NormalCompletion(UNUSED)).
                keys.close(agent, gc).map_err(JsError::unbind)?;
                // 2. Return false.
                return Ok(false.into());
            }
        }
        // 8. Return true.
        Ok(true.into())
    }

    /// ### [24.2.4.15 Set.prototype.symmetricDifference ( other )](https://tc39.es/ecma262/#sec-set.prototype.symmetricdifference)
    fn symmetric_difference<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let keysIter be ? GetIteratorFromMethod(otherRec.[[SetObject]], otherRec.[[Keys]]).
        let mut keys = other.keys(agent, gc.reborrow()).map_err(JsError::unbind)?;
        // 5. Let resultSetData be a copy of O.[[SetData]].
        let entries = set.get(agent).entries(agent).copy();
        let result = create_set(agent, entries, gc.nogc()).scope(agent, gc.nogc());
        // 6. Let next be NOT-STARTED.
        // 7. Repeat, while next is not DONE,
        // a. Set next to ? IteratorStepValue(keysIter).
        // b. If next is not DONE, then
        // i. Set next to CanonicalizeKeyedCollectionKey(next).
        // ii. Let resultIndex be SetDataIndex(resultSetData, next).
        // iii. If resultIndex is NOT-FOUND, let alreadyInResult be false;
        //      else let alreadyInResult be true.
        while let Some(next) = keys.next(agent, gc.reborrow()).unbind()? {
            let next = next.bind(gc.nogc());
            // iv. If SetDataHas(O.[[SetData]], next) is true, then
            if set.get(agent).contains(agent, next) {
                // 1. If alreadyInResult is true, set
                //    resultSetData[resultIndex] to EMPTY.
                result.get(agent).remove(agent, next);
            } else {
                // v. Else,
                // 1. If alreadyInResult is false, append next to resultSetData.
                result.get(agent).insert(agent, next, gc.nogc()).unbind()?;
            }
        }
        // 8. Let result be OrdinaryObjectCreate(%Set.prototype%, « [[SetData]] »).
        // 9. Set result.[[SetData]] to resultSetData.
        // 10. Return result.
        Ok(result.get(agent).into())
    }

    /// ### [24.2.4.16 Set.prototype.union ( other )](https://tc39.es/ecma262/#sec-set.prototype.union)
    fn union<'gc>(
        agent: &mut Agent,
        this_value: Value,
        arguments: ArgumentsList,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        // 1. Let O be the this value.
        // 2. Perform ? RequireInternalSlot(O, [[SetData]]).
        // 3. Let otherRec be ? GetSetRecord(other).
        let (set, other) = get_operands(agent, this_value, arguments.get(0), gc.reborrow())
            .map_err(JsError::unbind)?;
        // 4. Let keysIter be ? GetIteratorFromMethod(otherRec.[[SetObject]], otherRec.[[Keys]]).
        let mut keys = other.keys(agent, gc.reborrow()).map_err(JsError::unbind)?;
        // 5. Let resultSetData be a copy of O.[[SetData]].
        let entries = set.get(agent).entries(agent).copy();
        let result = create_set(agent, entries, gc.nogc()).scope(agent, gc.nogc());
        // 6. Let next be NOT-STARTED.
        // 7. Repeat, while next is not DONE,
        // a. Set next to ? IteratorStepValue(keysIter).
        // b. If next is not DONE, then
        // i. Set next to CanonicalizeKeyedCollectionKey(next).
        // ii. If SetDataHas(resultSetData, next) is false, then
        // 1. Append next to resultSetData.
        while let Some(next) = keys.next(agent, gc.reborrow()).unbind()? {
            result.get(agent).insert(agent, next, gc.nogc()).unbind()?;
        }
        // 8. Let result be OrdinaryObjectCreate(%Set.prototype%, « [[SetData]] »).
        // 9. Set result.[[SetData]] to resultSetData.
        // 10. Return result.
        Ok(result.get(agent).into())
    }
}

/// OrdinaryObjectCreate(%Set.prototype%, « [[SetData]] ») with the given
/// \[\[SetData]].
fn create_set<'gc>(
    agent: &mut Agent,
    entries: KeyedEntries<Value<'static>>,
    gc: NoGcScope<'gc, '_>,
) -> Set<'gc> {
    agent.heap.alloc_counter += entries.external_bytes();
    let set = agent
        .heap
        .create(SetHeapData {
            entries,
            object_index: None,
        })
        .bind(gc);
    set.create_backing_object(agent);
    set
}

/// The first three steps of every method: the Set that it is called on, and
/// the Set Record of its argument.
fn get_operands<'gc, 'scope>(
    agent: &mut Agent,
    this_value: Value,
    other: Value,
    gc: GcScope<'gc, 'scope>,
) -> JsResult<'gc, (Scoped<'scope, Set<'static>>, SetRecord<'scope>)> {
    let other = other.bind(gc.nogc());
    let set = require_set_data_internal_slot(agent, this_value, gc.nogc())
        .unbind()?
        .scope(agent, gc.nogc());
    let other = get_set_record(agent, other.unbind(), gc)?;
    Ok((set, other))
}

/// Calls the `has` method of a Set Record with each value of a Set, and
/// `check` with the value and the result. The Set may change in the meantime.
/// Returns false as soon as `check` does.
fn check_values<'gc>(
    agent: &mut Agent,
    set: &Scoped<Set>,
    other: &SetRecord,
    check: impl for<'a> FnMut(&mut Agent, Value, bool, NoGcScope<'a, '_>) -> JsResult<'a, bool>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, bool> {
    set.get(agent).entries_mut(agent).enter_loop();
    let result = check_live_values(agent, set, other, check, gc.reborrow())
        .unbind()
        .bind(gc.nogc());
    set.get(agent).entries_mut(agent).leave_loop();
    result.unbind()
}

fn check_live_values<'gc>(
    agent: &mut Agent,
    set: &Scoped<Set>,
    other: &SetRecord,
    mut check: impl for<'a> FnMut(&mut Agent, Value, bool, NoGcScope<'a, '_>) -> JsResult<'a, bool>,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, bool> {
    let mut value = Value::Undefined.scope_static(gc.nogc());
    // a. Let thisSize be the number of elements in O.[[SetData]].
    // b. Let index be 0.
    let mut position = 0;
    // c. Repeat, while index < thisSize,
    // i. Let e be O.[[SetData]][index].
    // ii. Set index to index + 1.
    // iii. If e is not EMPTY, then
    while let Some((e, next)) = set.get(agent).entries(agent).next(position) {
        position = next;
        // SAFETY: The rooted value doesn't leave this function.
        unsafe { value.replace(agent, e) };
        let in_other = other
            .has(agent, e, gc.reborrow())
            .map_err(JsError::unbind)?;
        if !check(agent, value.get(agent), in_other, gc.nogc()).unbind()? {
            return Ok(false);
        }
        // NOTE: The number of elements in O.[[SetData]] may have increased
        // during execution of otherRec.[[Has]].
        // Set thisSize to the number of elements in O.[[SetData]].
    }
    Ok(true)
}

/// ### [24.2.1.1 Set Records](https://tc39.es/ecma262/#sec-set-records)
///
/// A _Set Record_ is a Record used to encapsulate the interface of a Set or
/// similar object.
struct SetRecord<'scope> {
    /// ### \[\[SetObject]]
    ///
    /// the Set or similar object.
    set_object: Scoped<'scope, Object<'static>>,
    /// ### \[\[Size]]
    ///
    /// The reported size of the object: a non-negative integer or +∞.
    size: f64,
    /// ### \[\[Has]]
    ///
    /// The `has` method of the object.
    has: Scoped<'scope, Function<'static>>,
    /// ### \[\[Keys]]
    ///
    /// The `keys` method of the object.
    keys: Scoped<'scope, Function<'static>>,
}

/// ### [24.2.1.2 GetSetRecord ( obj )](https://tc39.es/ecma262/#sec-getsetrecord)
///
/// The abstract operation GetSetRecord takes argument obj (an ECMAScript
/// language value) and returns either a normal completion containing a Set
/// Record or a throw completion.
fn get_set_record<'gc, 'scope>(
    agent: &mut Agent,
    obj: Value,
    mut gc: GcScope<'gc, 'scope>,
) -> JsResult<'gc, SetRecord<'scope>> {
    // 1. If obj is not an Object, throw a TypeError exception.
    let Ok(obj) = Object::try_from(obj) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The other set is not an object",
            gc.into_nogc(),
        ));
    };
    let set_object = obj.scope(agent, gc.nogc());
    // 2. Let rawSize be ? Get(obj, "size").
    let raw_size = get(
        agent,
        set_object.get(agent),
        BUILTIN_STRING_MEMORY.size.into(),
        gc.reborrow(),
    )
    .unbind()?;
    // 3. Let numSize be ? ToNumber(rawSize).
    // 4. NOTE: If rawSize is undefined, then numSize will be NaN.
    let size = to_number(agent, raw_size, gc.reborrow())
        .unbind()?
        .into_f64(agent);
    // 5. If numSize is NaN, throw a TypeError exception.
    if size.is_nan() {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The size of the other set is not a number",
            gc.into_nogc(),
        ));
    }
    // 6. Let intSize be ! ToIntegerOrInfinity(numSize).
    let size = size.trunc();
    // 7. If intSize < 0, throw a RangeError exception.
    if size < 0.0 {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::RangeError,
            "The size of the other set is negative",
            gc.into_nogc(),
        ));
    }
    // 8. Let has be ? Get(obj, "has").
    let has = get(
        agent,
        set_object.get(agent),
        BUILTIN_STRING_MEMORY.has.into(),
        gc.reborrow(),
    )
    .unbind()?;
    // 9. If IsCallable(has) is false, throw a TypeError exception.
    let Some(has) = is_callable(agent, has, gc.nogc()) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The 'has' property of the other set is not a function",
            gc.into_nogc(),
        ));
    };
    let has = has.scope(agent, gc.nogc());
    // 10. Let keys be ? Get(obj, "keys").
    let keys = get(
        agent,
        set_object.get(agent),
        BUILTIN_STRING_MEMORY.keys.into(),
        gc.reborrow(),
    )
    .unbind()?;
    // 11. If IsCallable(keys) is false, throw a TypeError exception.
    let Some(keys) = is_callable(agent, keys, gc.nogc()) else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The 'keys' property of the other set is not a function",
            gc.into_nogc(),
        ));
    };
    let keys = keys.scope(agent, gc.nogc());
    // 12. Return a new Set Record { [[SetObject]]: obj, [[Size]]: intSize,
    //     [[Has]]: has, [[Keys]]: keys }.
    Ok(SetRecord {
        set_object,
        size,
        has,
        keys,
    })
}

impl<'scope> SetRecord<'scope> {
    /// Whether the reported size is not smaller than the given one.
    fn has_at_least(&self, size: u32) -> bool {
        f64::from(size) <= self.size
    }

    /// ToBoolean(? Call(otherRec.\[\[Has]], otherRec.\[\[SetObject]], « value »))
    fn has<'gc>(
        &self,
        agent: &mut Agent,
        value: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        let has = self.has.get(agent);
        let set_object = self.set_object.get(agent);
        if let Object::Set(set) = set_object
            && is_builtin::<SetPrototypeHas>(agent, has)
        {
            return Ok(set.contains(agent, value));
        }
        call_function(
            agent,
            has,
            set_object.into(),
            Some(ArgumentsList::from_mut_value(&mut value.unbind())),
            gc,
        )
        .map(|result| to_boolean(agent, result))
    }

    /// GetIteratorFromMethod(otherRec.\[\[SetObject]], otherRec.\[\[Keys]])
    fn keys<'gc>(
        &self,
        agent: &mut Agent,
        mut gc: GcScope<'gc, 'scope>,
    ) -> JsResult<'gc, Keys<'scope>> {
        if let Some(set) = self.get_plain_set(agent, gc.nogc()) {
            return Ok(Keys::Values {
                set: set.scope(agent, gc.nogc()),
                position: 0,
            });
        }
        let iterator_record = get_iterator_from_method(
            agent,
            self.set_object.get(agent).into(),
            self.keys.get(agent),
            gc.reborrow(),
        )
        .unbind()?;
        Ok(Keys::Iterator(iterator_record.scope(agent, gc.nogc())))
    }

    /// The other object if it is a Set, and if an iterator over its keys would
    /// be one that no script has touched.
    fn get_plain_set<'gc>(&self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> Option<Set<'gc>> {
        let Object::Set(set) = self.set_object.get(agent).bind(gc) else {
            return None;
        };
        let keys = self.keys.get(agent).bind(gc);
        if !is_builtin::<SetPrototypeValues>(agent, keys) {
            return None;
        }
        let Function::BuiltinFunction(keys) = keys else {
            return None;
        };
        let prototype = agent
            .get_realm_record_by_id(keys.realm(agent))
            .intrinsics()
            .set_iterator_prototype()
            .bind(gc);
        let next = try_get(
            agent,
            prototype,
            BUILTIN_STRING_MEMORY.next.into(),
            None,
            gc,
        );
        let ControlFlow::Continue(TryGetResult::Value(Value::BuiltinFunction(next))) = next else {
            return None;
        };
        if !is_builtin::<SetIteratorPrototypeNext>(agent, next.into()) {
            return None;
        }
        let close = try_get(
            agent,
            prototype,
            BUILTIN_STRING_MEMORY.r#return.into(),
            None,
            gc,
        );
        matches!(close, ControlFlow::Continue(TryGetResult::Unset)).then_some(set)
    }
}

fn is_builtin<T: Builtin>(agent: &Agent, function: Function) -> bool {
    matches!(
        function,
        Function::BuiltinFunction(function) if function.get(agent).behaviour == T::BEHAVIOUR
    )
}

/// The iterator over the keys of a Set Record.
enum Keys<'scope> {
    /// The values of a plain Set. Nobody can see that there is no iterator.
    Values {
        set: Scoped<'scope, Set<'static>>,
        position: u64,
    },
    Iterator(ScopedIteratorRecord<'scope>),
}

impl Keys<'_> {
    /// IteratorStepValue(keysIter)
    fn next<'gc>(
        &mut self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Option<Value<'gc>>> {
        match self {
            Self::Values { set, position } => {
                // NOTE: Script doesn't run between two of these steps, so the
                // Set can only change when it is the receiver of the method,
                // and no method changes its receiver.
                let Some((value, next)) = set.get(agent).entries(agent).next(*position) else {
                    return Ok(None);
                };
                *position = next;
                Ok(Some(value.bind(gc.into_nogc())))
            }
            Self::Iterator(iterator_record) => iterator_record.get(agent).step_value(agent, gc),
        }
    }

    /// IteratorClose(keysIter, NormalCompletion(UNUSED))
    fn close<'gc>(&self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, ()> {
        match self {
            Self::Values { .. } => Ok(()),
            Self::Iterator(iterator_record) => {
                let iterator = iterator_record.get(agent).iterator;
                iterator_close_with_value(agent, iterator, Value::Undefined, gc).map(drop)
            }
        }
    }
}
