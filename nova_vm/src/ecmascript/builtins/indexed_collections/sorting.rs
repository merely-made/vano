// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::cmp::Ordering;

use crate::{
    ecmascript::{Agent, ArgumentsList, Function, JsResult, Value, call_function, to_number},
    engine::{Bindable, GcScope, Scoped},
};

/// Items up to this count are sorted by insertion.
const INSERTION_SORT_LENGTH: usize = 32;

/// Room for more items than this is only made once the items are there: an
/// object can claim any length.
pub(crate) const MAX_RESERVED_ITEMS: usize = 1 << 16;

/// Sort the items with a stable merge sort.
///
/// `is_less` is called with an item and one that is before it in the list, and
/// tells if the former must come first. It is usually JavaScript code, which
/// can answer anything: `list.sort(() => Math.random() - 0.5)` is a common way
/// to shuffle a list. The sort functions of the standard library are not usable
/// for that, because they panic if the answers do not implement a total order.
///
/// The first error stops the sort; the items are then in an unspecified order,
/// and some of them can be doubled or missing.
pub(crate) fn merge_sort<T: Clone, E>(
    items: &mut [T],
    mut is_less: impl FnMut(&T, &T) -> Result<bool, E>,
) -> Result<(), E> {
    let mut buffer = Vec::with_capacity(if items.len() > INSERTION_SORT_LENGTH {
        items.len() / 2
    } else {
        0
    });
    merge_sort_slice(items, &mut buffer, &mut is_less)
}

fn merge_sort_slice<T: Clone, E>(
    items: &mut [T],
    buffer: &mut Vec<T>,
    is_less: &mut impl FnMut(&T, &T) -> Result<bool, E>,
) -> Result<(), E> {
    if items.len() <= INSERTION_SORT_LENGTH {
        return insertion_sort(items, is_less);
    }
    let middle = items.len() / 2;
    merge_sort_slice(&mut items[..middle], buffer, is_less)?;
    merge_sort_slice(&mut items[middle..], buffer, is_less)?;
    if !is_less(&items[middle], &items[middle - 1])? {
        // The two halves are in order already.
        return Ok(());
    }
    buffer.clear();
    buffer.extend_from_slice(&items[..middle]);
    let mut left = 0;
    let mut right = middle;
    let mut index = 0;
    while left < buffer.len() && right < items.len() {
        if is_less(&items[right], &buffer[left])? {
            items[index] = items[right].clone();
            right += 1;
        } else {
            items[index] = buffer[left].clone();
            left += 1;
        }
        index += 1;
    }
    // If the right half has items left, then they are in their place already.
    let rest = &buffer[left..];
    items[index..index + rest.len()].clone_from_slice(rest);
    Ok(())
}

/// Sort the items with a binary insertion sort that begins after the longest
/// ordered or strictly descending start of the list.
fn insertion_sort<T, E>(
    items: &mut [T],
    is_less: &mut impl FnMut(&T, &T) -> Result<bool, E>,
) -> Result<(), E> {
    if items.len() < 2 {
        return Ok(());
    }
    let mut sorted = 2;
    if is_less(&items[1], &items[0])? {
        while sorted < items.len() && is_less(&items[sorted], &items[sorted - 1])? {
            sorted += 1;
        }
        items[..sorted].reverse();
    } else {
        while sorted < items.len() && !is_less(&items[sorted], &items[sorted - 1])? {
            sorted += 1;
        }
    }
    for index in sorted..items.len() {
        let mut low = 0;
        let mut high = index;
        while low < high {
            let middle = low + (high - low) / 2;
            if is_less(&items[index], &items[middle])? {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        items[low..=index].rotate_right(1);
    }
    Ok(())
}

/// Call the comparator that was given to a sort method. These are step 4 of
/// CompareArrayElements and step 2 of CompareTypedArrayElements.
pub(crate) fn compare_with_comparator<'gc>(
    agent: &mut Agent,
    comparator: &Scoped<Function>,
    x: Value,
    y: Value,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Ordering> {
    // a. Let v be ? ToNumber(? Call(comparator, undefined, « x, y »)).
    let v = call_function(
        agent,
        comparator.get(agent),
        Value::Undefined,
        Some(ArgumentsList::from_mut_slice(&mut [x, y])),
        gc.reborrow(),
    )
    .unbind()?;
    let v = to_number(agent, v, gc.reborrow())
        .unbind()?
        .into_f64_(agent);
    // b. If v is NaN, return +0𝔽.
    // c. Return v.
    Ok(v.partial_cmp(&0.0).unwrap_or(Ordering::Equal))
}

#[cfg(test)]
mod tests {
    use super::merge_sort;

    /// A small linear congruential generator, enough to vary the lists.
    fn random(seed: &mut u32) -> u32 {
        *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
        *seed >> 8
    }

    #[test]
    fn sorts_like_the_stable_sort_of_the_standard_library() {
        let mut seed = 1;
        for length in 0..200 {
            let mut items = (0..length)
                .map(|index| (random(&mut seed) % 20, index))
                .collect::<Vec<_>>();
            let mut expected = items.clone();
            expected.sort_by_key(|item| item.0);
            merge_sort(&mut items, |a, b| Ok::<_, ()>(a.0 < b.0)).unwrap();
            assert_eq!(items, expected);
        }
    }

    #[test]
    fn accepts_answers_without_an_order() {
        let mut seed = 1;
        for length in 0..200 {
            let mut items = (0..length).collect::<Vec<_>>();
            merge_sort(&mut items, |_, _| Ok::<_, ()>(random(&mut seed) & 1 == 0)).unwrap();
            items.sort();
            assert_eq!(items, (0..length).collect::<Vec<_>>());
        }
    }

    #[test]
    fn stops_at_the_first_error() {
        for limit in 0..300 {
            let mut items = (0..100).rev().map(|n| n ^ 5).collect::<Vec<_>>();
            let mut calls = 0;
            let result = merge_sort(&mut items, |a, b| {
                calls += 1;
                if calls > limit { Err(()) } else { Ok(a < b) }
            });
            assert_eq!(result, Err(()));
            assert_eq!(calls, limit + 1);
        }
    }
}
