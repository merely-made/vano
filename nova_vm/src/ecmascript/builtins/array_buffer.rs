// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [25.1 ArrayBuffer Objects](https://tc39.es/ecma262/#sec-arraybuffer-objects)

mod abstract_operations;
mod data;

use std::{collections::hash_map::Entry, ptr::NonNull};

pub use abstract_operations::DetachKey;
pub(crate) use abstract_operations::*;
pub(crate) use data::*;

#[cfg(feature = "shared-array-buffer")]
use super::shared_array_buffer::SharedArrayBuffer;
#[cfg(feature = "shared-array-buffer")]
use crate::ecmascript::types::SHARED_ARRAY_BUFFER_DISCRIMINANT;
use crate::{
    ecmascript::{
        Agent, JsResult, ProtoIntrinsics,
        types::{
            ARRAY_BUFFER_DISCRIMINANT, DataBlock, InternalMethods, InternalSlots, Object,
            OrdinaryObject, Value, Viewable, copy_data_block_bytes, create_byte_data_block,
        },
    },
    engine::{Bindable, HeapRootData, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapIndexHandle, HeapMarkAndSweep, HeapSweepWeakReference, WorkQueues, arena_vec_access,
    },
};

use ecmascript_atomics::Ordering;

/// ## [25.1 ArrayBuffer Objects](https://tc39.es/ecma262/#sec-arraybuffer-objects)
///
/// _ArrayBuffer_ objects are byte buffers that can be allocated and accessed
/// from JavaScript code. An [`ArrayBuffer`] cannot be shared between threads.
/// For shareable memory, see [`SharedArrayBuffer`] objects.
///
/// [`ArrayBuffer`]: ArrayBuffer
/// [`SharedArrayBuffer`]: crate::ecmascript::SharedArrayBuffer
#[derive(Debug, Copy, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct ArrayBuffer<'a>(BaseIndex<'a, ArrayBufferHeapData<'static>>);
array_buffer_handle!(ArrayBuffer);
arena_vec_access!(ArrayBuffer, 'a, ArrayBufferHeapData, array_buffers);

/// A block over embedder-owned bytes; `None` if `ptr` is not aligned to 8.
/// A zero-length block keeps an aligned `ptr`, by which a host can tell its
/// empty buffers apart, and gets an aligned dangling pointer otherwise.
///
/// ## Safety
///
/// `ptr` must be valid for reads and writes of `byte_length` bytes for as long
/// as the block is in use.
unsafe fn foreign_block(ptr: NonNull<u8>, byte_length: usize) -> Option<DataBlock> {
    let ptr = if ptr.align_offset(8) == 0 {
        ptr
    } else if byte_length == 0 {
        NonNull::<u64>::dangling().cast::<u8>()
    } else {
        return None;
    };
    // SAFETY: aligned, and valid for `byte_length` bytes by the contract.
    Some(unsafe { DataBlock::foreign(ptr, byte_length) })
}

impl<'ab> ArrayBuffer<'ab> {
    /// Allocate a new ArrayBuffer with the given byte length.
    pub fn new<'gc>(
        agent: &mut Agent,
        byte_length: usize,
        gc: NoGcScope<'gc, '_>,
    ) -> JsResult<'gc, ArrayBuffer<'gc>> {
        let data_block = create_byte_data_block(agent, byte_length as u64, gc)?;
        let block = data_block;
        let buffer: ArrayBuffer = agent
            .heap
            .create(ArrayBufferHeapData::new_fixed_length(block));
        buffer.create_backing_object(agent);
        Ok(buffer.bind(gc))
    }

    /// Make a fixed-length ArrayBuffer over `byte_length` bytes at `ptr` that
    /// the embedder owns, as WebAssembly memory is. The buffer gets `key` as
    /// its \[\[ArrayBufferDetachKey]], so script can neither transfer nor
    /// detach it; the embedder detaches it with [`detach`](Self::detach).
    ///
    /// Returns `None` if `ptr` is not aligned to 8, which typed arrays over the
    /// buffer require. A zero-length buffer never reads `ptr`, so any pointer
    /// serves for one. It keeps an aligned one, and
    /// [`as_slice`](Self::as_slice) gives it back.
    ///
    /// ## Safety
    ///
    /// `ptr` must be valid for reads and writes of `byte_length` bytes until
    /// the buffer is detached or repointed. The embedder must detach or
    /// repoint it before those bytes move or are freed, and must hold no
    /// reference to them while script runs.
    pub unsafe fn new_over_foreign<'gc>(
        agent: &mut Agent,
        ptr: NonNull<u8>,
        byte_length: usize,
        key: DetachKey,
        gc: NoGcScope<'gc, '_>,
    ) -> Option<ArrayBuffer<'gc>> {
        // SAFETY: the caller's contract.
        let block = unsafe { foreign_block(ptr, byte_length) }?;
        Some(Self::new_foreign(
            agent,
            InternalBuffer::fixed_length(block),
            key,
            gc,
        ))
    }

    /// As [`new_over_foreign`](Self::new_over_foreign), but resizable up to
    /// `max_byte_length`. Script's `resize` reaches the embedder through
    /// [`HostHooks::resize_array_buffer`]; an unhandled resize throws, since
    /// the engine cannot reallocate bytes it does not own.
    ///
    /// Returns `None` if `ptr` is not aligned to 8 or `byte_length` exceeds
    /// `max_byte_length`.
    ///
    /// ## Safety
    ///
    /// As for [`new_over_foreign`](Self::new_over_foreign).
    ///
    /// [`HostHooks::resize_array_buffer`]: crate::ecmascript::HostHooks::resize_array_buffer
    pub unsafe fn new_over_foreign_resizable<'gc>(
        agent: &mut Agent,
        ptr: NonNull<u8>,
        byte_length: usize,
        max_byte_length: usize,
        key: DetachKey,
        gc: NoGcScope<'gc, '_>,
    ) -> Option<ArrayBuffer<'gc>> {
        if byte_length > max_byte_length || max_byte_length == usize::MAX {
            return None;
        }
        // SAFETY: the caller's contract.
        let block = unsafe { foreign_block(ptr, byte_length) }?;
        let buffer = InternalBuffer::resizable(block, max_byte_length);
        Some(Self::new_foreign(agent, buffer, key, gc))
    }

    fn new_foreign<'gc>(
        agent: &mut Agent,
        buffer: InternalBuffer,
        key: DetachKey,
        gc: NoGcScope<'gc, '_>,
    ) -> ArrayBuffer<'gc> {
        let data = ArrayBufferHeapData {
            object_index: None,
            buffer,
        };
        let created: ArrayBuffer = agent.heap.create(data);
        created.create_backing_object(agent);
        created.set_detach_key(agent, key);
        created.bind(gc)
    }

    /// Point a buffer made over embedder-owned bytes at `byte_length` bytes at
    /// `ptr`, keeping its identity, as after the embedder moved or grew them.
    /// Returns `false`, changing nothing, if the buffer is detached or not
    /// over embedder-owned bytes, if `ptr` is not aligned to 8, or if a
    /// resizable buffer's maximum is exceeded.
    ///
    /// ## Safety
    ///
    /// As for [`new_over_foreign`](Self::new_over_foreign), for the new bytes.
    pub unsafe fn repoint_foreign(
        self,
        agent: &mut Agent,
        ptr: NonNull<u8>,
        byte_length: usize,
    ) -> bool {
        let data = self.get_mut(agent);
        if !data.get_data_block().is_foreign() {
            return false;
        }
        if data.is_resizable() && byte_length > data.max_byte_length() {
            return false;
        }
        // SAFETY: the caller's contract.
        let Some(block) = (unsafe { foreign_block(ptr, byte_length) }) else {
            return false;
        };
        *data.get_data_block_mut() = block;
        true
    }

    /// Whether this buffer's bytes belong to the embedder.
    pub fn is_foreign(self, agent: &Agent) -> bool {
        self.get(agent).get_data_block().is_foreign()
    }

    /// Returns `true` if this ArrayBuffer is detached.
    #[inline]
    pub fn is_detached(self, agent: &Agent) -> bool {
        self.get(agent).is_detached()
    }

    /// Returns `true` if this ArrayBuffer has the
    /// \[\[ArrayBufferMaxByteLength]] slot.
    #[inline]
    pub fn is_resizable(self, agent: &Agent) -> bool {
        self.get(agent).is_resizable()
    }

    /// Returns the \[\[ArrayBufferByteLength]] value.
    #[inline]
    pub fn byte_length(self, agent: &Agent) -> usize {
        self.get(agent).byte_length()
    }

    /// Returns the \[\[ArrayBufferMaxByteLength]] value or the
    /// \[\[ArrayBufferByteLength]] value if this ArrayBuffer is not resizable.
    #[inline]
    pub fn max_byte_length(self, agent: &Agent) -> usize {
        self.get(agent).max_byte_length()
    }

    #[inline]
    pub(crate) fn get_detach_key(self, agent: &Agent) -> Option<DetachKey> {
        agent.heap.array_buffer_detach_keys.get(&self).copied()
    }

    /// Set the detach key of an ArrayBuffer if not yet set.
    ///
    /// Attempting to override an already-set key is ignored.
    #[inline]
    pub fn set_detach_key(self, agent: &mut Agent, key: DetachKey) {
        match agent.heap.array_buffer_detach_keys.entry(self.unbind()) {
            Entry::Occupied(_) => {
                // Ignore already-set key.
            }
            Entry::Vacant(e) => {
                // Set the key.
                e.insert(key);
                agent.heap.alloc_counter += core::mem::size_of::<(ArrayBuffer, DetachKey)>();
            }
        }
    }

    /// Detach the ArrayBuffer.
    pub fn detach<'a>(
        self,
        agent: &mut Agent,
        key: Option<DetachKey>,
        gc: NoGcScope<'a, '_>,
    ) -> JsResult<'a, ()> {
        detach_array_buffer(agent, self, key, gc)
    }

    /// Resize a Resizable ArrayBuffer.
    ///
    /// `new_byte_length` must be a safe integer.
    pub(crate) fn resize(self, agent: &mut Agent, new_byte_length: usize) {
        let before = self.get(agent).owned_bytes();
        self.get_mut(agent).resize(new_byte_length);
        let after = self.get(agent).owned_bytes();
        agent.heap.alloc_counter += after.saturating_sub(before);
    }

    /// Get temporary access to an ArrayBuffer's backing data block as a slice
    /// of bytes. The access can only be held while all JavaScript is paused.
    ///
    /// ## Safety
    ///
    /// The function itself has no safety implications, but the caller should
    /// keep in mind that if JavaScript is called into the contents of the
    /// ArrayBuffer may be rewritten or reallocated.
    #[inline]
    pub fn as_slice(self, agent: &'ab Agent) -> &'ab [u8] {
        self.get(agent).get_data_block()
    }

    /// Get temporary exclusive access to an ArrayBuffer's backing data block
    /// as a slice of bytes. The access can only be held while all JavaScript
    /// is paused.
    ///
    /// ## Safety
    ///
    /// The function itself has no safety implications, but the caller should
    /// keep in mind that if JavaScript is called into the contents of the
    /// ArrayBuffer may be rewritten or reallocated.
    #[inline]
    pub fn as_mut_slice(self, agent: &'ab mut Agent) -> &'ab mut [u8] {
        self.get_mut(agent).buffer.get_data_block_mut()
    }

    /// Create a T slice from an ArrayBuffer and byte offset and length values.
    ///
    /// This method should be used when looping over items of a TypedArray.
    pub(crate) fn as_viewable_slice<T: Viewable>(
        self,
        agent: &'ab Agent,
        byte_offset: usize,
        byte_length: Option<usize>,
    ) -> &'ab [T] {
        let byte_slice = self.as_slice(agent);
        let byte_limit = byte_length.map(|byte_length| byte_offset.saturating_add(byte_length));
        if byte_limit.unwrap_or(byte_offset) > byte_slice.len() {
            return &[];
        }
        let byte_slice = if let Some(byte_limit) = byte_limit {
            &byte_slice[byte_offset..byte_limit]
        } else {
            &byte_slice[byte_offset..]
        };
        // SAFETY: All bytes in byte_slice are initialized, and all bitwise
        // combinations of T are valid values. Alignment of T's is
        // guaranteed by align_to_mut itself.
        let (head, slice, _) = unsafe { byte_slice.align_to::<T>() };
        if !head.is_empty() {
            panic!("ArrayBuffer is not properly aligned for T");
        }
        slice
    }

    /// Create a T slice from an ArrayBuffer and byte offset and length values.
    ///
    /// This method should be used when looping over items of a TypedArray.
    pub(crate) fn as_mut_viewable_slice<T: Viewable>(
        self,
        agent: &'ab mut Agent,
        byte_offset: usize,
        byte_length: Option<usize>,
    ) -> &'ab mut [T] {
        let byte_slice = self.as_mut_slice(agent);
        let byte_limit = byte_length.map(|byte_length| byte_offset.saturating_add(byte_length));
        if byte_limit.unwrap_or(byte_offset) > byte_slice.len() {
            return &mut [];
        }
        let byte_slice = if let Some(byte_limit) = byte_limit {
            &mut byte_slice[byte_offset..byte_limit]
        } else {
            &mut byte_slice[byte_offset..]
        };
        // SAFETY: All bytes in byte_slice are initialized, and all bitwise
        // combinations of T are valid values. Alignment of T's is
        // guaranteed by align_to_mut itself.
        let (head, slice, _) = unsafe { byte_slice.align_to_mut::<T>() };
        if !head.is_empty() {
            panic!("ArrayBuffer is not properly aligned for T");
        }
        slice
    }

    /// Copy data from `source` ArrayBuffer to this ArrayBuffer.
    ///
    /// `self` and `source` must be different ArrayBuffers.
    pub(crate) fn copy_array_buffer_data(
        self,
        agent: &mut Agent,
        source: ArrayBuffer,
        first: usize,
        count: usize,
    ) {
        debug_assert_ne!(self, source);
        let array_buffers = &mut *agent.heap.array_buffers;
        let (source_data, target_data) = if self.get_index() > source.get_index() {
            let (before, after) = array_buffers.split_at_mut(self.get_index());
            (&before[source.get_index()], &mut after[0])
        } else {
            let (before, after) = array_buffers.split_at_mut(source.get_index());
            (&after[0], &mut before[self.get_index()])
        };
        let source_data = source_data.buffer.get_data_block();
        let target_data = target_data.buffer.get_data_block_mut();
        copy_data_block_bytes(target_data, 0, source_data, first, count);
    }
}

impl<'a> InternalSlots<'a> for ArrayBuffer<'a> {
    const DEFAULT_PROTOTYPE: ProtoIntrinsics = ProtoIntrinsics::ArrayBuffer;

    #[inline(always)]
    fn get_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        self.get(agent).object_index.unbind()
    }

    fn set_backing_object(self, agent: &mut Agent, backing_object: OrdinaryObject<'static>) {
        assert!(
            self.get_mut(agent)
                .object_index
                .replace(backing_object.unbind())
                .is_none()
        );
    }
}

impl<'a> InternalMethods<'a> for ArrayBuffer<'a> {}

impl HeapMarkAndSweep for ArrayBuffer<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.array_buffers.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.array_buffers.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for ArrayBuffer<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions.array_buffers.shift_weak_index(self.0).map(Self)
    }
}

impl<'a> CreateHeapData<ArrayBufferHeapData<'a>, ArrayBuffer<'a>> for Heap {
    fn create(&mut self, data: ArrayBufferHeapData<'a>) -> ArrayBuffer<'a> {
        self.array_buffers.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<ArrayBufferHeapData<'static>>();
        ArrayBuffer(BaseIndex::last(&self.array_buffers))
    }
}

/// ## [25.1 ArrayBuffer Objects](https://tc39.es/ecma262/#sec-arraybuffer-objects)
///
/// An [`ArrayBuffer`] or [`SharedArrayBuffer`].
///
/// [`ArrayBuffer`]: crate::ecmascript::ArrayBuffer
/// [`SharedArrayBuffer`]: crate::ecmascript::SharedArrayBuffer
#[derive(Debug, Copy, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum AnyArrayBuffer<'a> {
    /// ## [25.1 ArrayBuffer Objects](https://tc39.es/ecma262/#sec-arraybuffer-objects)
    ArrayBuffer(ArrayBuffer<'a>) = ARRAY_BUFFER_DISCRIMINANT,
    #[cfg(feature = "shared-array-buffer")]
    /// ## [25.2 SharedArrayBuffer Objects](https://tc39.es/ecma262/#sec-sharedarraybuffer-objects)
    SharedArrayBuffer(SharedArrayBuffer<'a>) = SHARED_ARRAY_BUFFER_DISCRIMINANT,
}
bindable_handle!(AnyArrayBuffer);

impl<'ab> AnyArrayBuffer<'ab> {
    /// Returns true if the ArrayBuffer is a SharedArrayBuffer.
    #[inline(always)]
    pub fn is_shared(self) -> bool {
        match self {
            Self::ArrayBuffer(_) => false,
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(_) => true,
        }
    }

    /// Returns true if the ArrayBuffer is detached.
    #[inline(always)]
    pub fn is_detached(self, agent: &Agent) -> bool {
        match self {
            Self::ArrayBuffer(ta) => ta.is_detached(agent),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(_) => false,
        }
    }

    /// Returns true if the ArrayBuffer is resizable or growable.
    #[inline(always)]
    pub fn is_resizable(self, agent: &Agent) -> bool {
        match self {
            Self::ArrayBuffer(ta) => ta.is_resizable(agent),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(sta) => sta.is_growable(agent),
        }
    }

    /// \[\[ArrayBufferByteLength]]
    #[inline(always)]
    pub fn byte_length(self, agent: &Agent, order: Ordering) -> usize {
        #[cfg(not(feature = "shared-array-buffer"))]
        let _ = order;
        match self {
            Self::ArrayBuffer(ta) => ta.byte_length(agent),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(sta) => sta.byte_length(agent, order),
        }
    }

    /// \[\[ArrayBufferMaxByteLength]]
    #[inline(always)]
    pub fn max_byte_length(self, agent: &Agent) -> usize {
        match self {
            Self::ArrayBuffer(ta) => ta.max_byte_length(agent),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(sta) => sta.max_byte_length(agent),
        }
    }
}

impl<'a> From<AnyArrayBuffer<'a>> for Object<'a> {
    #[inline(always)]
    fn from(value: AnyArrayBuffer<'a>) -> Self {
        match value {
            AnyArrayBuffer::ArrayBuffer(dv) => Self::ArrayBuffer(dv),
            #[cfg(feature = "shared-array-buffer")]
            AnyArrayBuffer::SharedArrayBuffer(sdv) => Self::SharedArrayBuffer(sdv),
        }
    }
}

impl<'a> From<AnyArrayBuffer<'a>> for Value<'a> {
    #[inline(always)]
    fn from(value: AnyArrayBuffer<'a>) -> Self {
        match value {
            AnyArrayBuffer::ArrayBuffer(dv) => Self::ArrayBuffer(dv),
            #[cfg(feature = "shared-array-buffer")]
            AnyArrayBuffer::SharedArrayBuffer(sdv) => Self::SharedArrayBuffer(sdv),
        }
    }
}

impl<'a> From<AnyArrayBuffer<'a>> for HeapRootData {
    #[inline(always)]
    fn from(value: AnyArrayBuffer<'a>) -> Self {
        match value {
            AnyArrayBuffer::ArrayBuffer(dv) => Self::from(dv),
            #[cfg(feature = "shared-array-buffer")]
            AnyArrayBuffer::SharedArrayBuffer(sdv) => Self::from(sdv),
        }
    }
}

impl<'a> TryFrom<Object<'a>> for AnyArrayBuffer<'a> {
    type Error = ();

    fn try_from(value: Object<'a>) -> Result<Self, Self::Error> {
        match value {
            Object::ArrayBuffer(ab) => Ok(Self::ArrayBuffer(ab)),
            #[cfg(feature = "shared-array-buffer")]
            Object::SharedArrayBuffer(sab) => Ok(Self::SharedArrayBuffer(sab)),
            _ => Err(()),
        }
    }
}

impl<'a> TryFrom<Value<'a>> for AnyArrayBuffer<'a> {
    type Error = ();

    fn try_from(value: Value<'a>) -> Result<Self, Self::Error> {
        match value {
            Value::ArrayBuffer(ab) => Ok(Self::ArrayBuffer(ab)),
            #[cfg(feature = "shared-array-buffer")]
            Value::SharedArrayBuffer(sab) => Ok(Self::SharedArrayBuffer(sab)),
            _ => Err(()),
        }
    }
}

impl TryFrom<HeapRootData> for AnyArrayBuffer<'_> {
    type Error = ();

    #[inline]
    fn try_from(value: HeapRootData) -> Result<Self, Self::Error> {
        match value {
            HeapRootData::ArrayBuffer(dv) => Ok(AnyArrayBuffer::ArrayBuffer(dv)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedArrayBuffer(sdv) => Ok(AnyArrayBuffer::SharedArrayBuffer(sdv)),
            _ => Err(()),
        }
    }
}

macro_rules! array_buffer_handle {
    ($name: ident) => {
        crate::ecmascript::types::object_handle!($name);

        impl<'a> From<$name<'a>> for crate::ecmascript::builtins::array_buffer::AnyArrayBuffer<'a> {
            fn from(value: $name<'a>) -> Self {
                Self::$name(value)
            }
        }

        impl<'a> TryFrom<crate::ecmascript::builtins::array_buffer::AnyArrayBuffer<'a>>
            for $name<'a>
        {
            type Error = ();

            fn try_from(
                value: crate::ecmascript::builtins::array_buffer::AnyArrayBuffer<'a>,
            ) -> Result<Self, Self::Error> {
                match value {
                    crate::ecmascript::builtins::array_buffer::AnyArrayBuffer::$name(data) => {
                        Ok(data)
                    }
                    _ => Err(()),
                }
            }
        }
    };
}
pub(crate) use array_buffer_handle;
