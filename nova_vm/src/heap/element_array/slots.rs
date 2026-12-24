// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The memory of the values of one object or array, or of one list of property
//! keys.

use core::mem::MaybeUninit;
use std::{
    alloc::{Layout, alloc_zeroed},
    collections::TryReserveError,
};

use crate::ecmascript::{PropertyKey, Value};

/// A block of slots. Slots that aren't in use are None.
///
/// The blocks of the smaller capacity classes are arrays, which lie one after
/// the other in the memory of their class. The blocks of the larger classes
/// are vectors: each has its own memory and only the slots it was asked for,
/// since an array with 70,000 elements shouldn't take the memory of the
/// 16,777,216 that its class allows.
pub(crate) trait Slots<T>: Sized {
    fn as_slots(&self) -> &[Option<T>];
    fn as_mut_slots(&mut self) -> &mut [Option<T>];

    /// Add a block for `count` slots which starts with the given parts.
    fn push_parts(
        blocks: &mut Vec<Self>,
        count: usize,
        parts: [&[Option<T>]; 2],
    ) -> Result<(), TryReserveError>;

    /// Add a block for `count` slots which starts with the first `len` slots
    /// of the block at the given index.
    fn push_copy(
        blocks: &mut Vec<Self>,
        count: usize,
        index: usize,
        len: usize,
    ) -> Result<(), TryReserveError>;
}

impl<T: Copy, const N: usize> Slots<T> for [Option<T>; N] {
    #[inline(always)]
    fn as_slots(&self) -> &[Option<T>] {
        self
    }

    #[inline(always)]
    fn as_mut_slots(&mut self) -> &mut [Option<T>] {
        self
    }

    #[inline]
    fn push_parts(
        blocks: &mut Vec<Self>,
        count: usize,
        parts: [&[Option<T>]; 2],
    ) -> Result<(), TryReserveError> {
        debug_assert!(count <= N);
        blocks.try_reserve(1)?;
        let block = blocks.spare_capacity_mut()[0].as_mut_ptr();
        // SAFETY: an array is nothing but its items, one after the other, and
        // these may be uninitialized as MaybeUninit.
        let slots = unsafe { &mut *block.cast::<[MaybeUninit<Option<T>>; N]>() };
        let (start, rest) = slots.split_at_mut(parts[0].len());
        start.write_copy_of_slice(parts[0]);
        let (end, rest) = rest.split_at_mut(parts[1].len());
        end.write_copy_of_slice(parts[1]);
        rest.fill(MaybeUninit::new(None));
        // SAFETY: all items of the next block have been written.
        unsafe { blocks.set_len(blocks.len() + 1) };
        Ok(())
    }

    fn push_copy(
        blocks: &mut Vec<Self>,
        count: usize,
        index: usize,
        len: usize,
    ) -> Result<(), TryReserveError> {
        debug_assert!(count <= N);
        blocks.try_reserve(1)?;
        blocks.extend_from_within(index..=index);
        if let Some(block) = blocks.last_mut() {
            block[len..].fill(None);
        }
        Ok(())
    }
}

impl<T: SlotItem> Slots<T> for Vec<Option<T>> {
    #[inline(always)]
    fn as_slots(&self) -> &[Option<T>] {
        self
    }

    #[inline(always)]
    fn as_mut_slots(&mut self) -> &mut [Option<T>] {
        self
    }

    fn push_parts(
        blocks: &mut Vec<Self>,
        count: usize,
        parts: [&[Option<T>]; 2],
    ) -> Result<(), TryReserveError> {
        let block = create_vector(count, parts)?;
        blocks.try_reserve(1)?;
        blocks.push(block);
        Ok(())
    }

    fn push_copy(
        blocks: &mut Vec<Self>,
        count: usize,
        index: usize,
        len: usize,
    ) -> Result<(), TryReserveError> {
        let block = create_vector(count, [&blocks[index][..len], &[]])?;
        blocks.try_reserve(1)?;
        blocks.push(block);
        Ok(())
    }
}

/// Give a block that is a vector room for `count` slots.
pub(super) fn grow_vector<T: SlotItem>(
    block: &mut Vec<Option<T>>,
    count: usize,
) -> Result<(), TryReserveError> {
    *block = create_vector(count, [block, &[]])?;
    Ok(())
}

/// Create a vector of `count` slots which starts with the given parts.
fn create_vector<T: SlotItem>(
    count: usize,
    parts: [&[Option<T>]; 2],
) -> Result<Vec<Option<T>>, TryReserveError> {
    let mut block = T::create_empty_slots(count)?;
    let (start, rest) = block.split_at_mut(parts[0].len());
    start.copy_from_slice(parts[0]);
    rest[..parts[1].len()].copy_from_slice(parts[1]);
    Ok(block)
}

/// What slots are for.
pub(crate) trait SlotItem: Copy {
    /// Create a vector of `count` empty slots.
    fn create_empty_slots(count: usize) -> Result<Vec<Option<Self>>, TryReserveError> {
        fill_vector(count)
    }
}

impl SlotItem for PropertyKey<'static> {}

impl SlotItem for Value<'static> {
    /// The memory comes zeroed from the allocator. Operating systems supply
    /// only the parts of a large one that are written to, so an array with a
    /// single element at a high index costs little.
    fn create_empty_slots(count: usize) -> Result<Vec<Option<Self>>, TryReserveError> {
        const {
            // SAFETY: the compiler evaluates this, and refuses an invalid value.
            let zeroed = unsafe { core::mem::transmute::<u64, Option<Value>>(0) };
            assert!(zeroed.is_none());
        }
        if let Ok(layout) = Layout::array::<Option<Self>>(count)
            && layout.size() > 0
        {
            // SAFETY: the layout has a size.
            let memory = unsafe { alloc_zeroed(layout) };
            if !memory.is_null() {
                // SAFETY: the memory is from the global allocator, has the
                // layout of `count` slots, and a slot of zeroes is None.
                return Ok(unsafe { Vec::from_raw_parts(memory.cast(), count, count) });
            }
        }
        // There is nothing to allocate, or there is no memory for it. The
        // ordinary way knows the error to return.
        fill_vector(count)
    }
}

fn fill_vector<T: Copy>(count: usize) -> Result<Vec<Option<T>>, TryReserveError> {
    let mut slots = Vec::new();
    slots.try_reserve_exact(count)?;
    slots.resize(count, None);
    Ok(slots)
}
