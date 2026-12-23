// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::{cell::OnceCell, hash::Hash};
use std::borrow::Cow;

use wtf8::{CodePoint, Wtf8, Wtf8Buf};

use super::{CodeUnits, Utf16View};
use crate::heap::{CompactionLists, HeapMarkAndSweep, WorkQueues};

// HeapString marks its own bit at discovery, relying on this record having
// no outgoing GC references.
#[derive(Debug, Clone)]
pub(crate) struct StringRecord {
    pub(crate) data: StringBuffer,
    pub(crate) mapping: OnceCell<IndexMapping>,
}

impl PartialEq for StringRecord {
    fn eq(&self, other: &Self) -> bool {
        // If both strings are static, we can compare their pointers directly.
        if let (&StringBuffer::Static(self_str), &StringBuffer::Static(other_str)) =
            (&self.data, &other.data)
            && core::ptr::eq(self_str, other_str)
        {
            return true;
        }
        match (&self.data, &other.data) {
            (StringBuffer::Owned(a), StringBuffer::Owned(b)) => a == b,
            (StringBuffer::Owned(a), StringBuffer::Static(b)) => a == b,
            (StringBuffer::Static(a), StringBuffer::Owned(b)) => a == b,
            (StringBuffer::Static(a), StringBuffer::Static(b)) => a == b,
        }
    }
}
impl Eq for StringRecord {}

#[derive(Debug, Clone)]
pub(crate) enum IndexMapping {
    Ascii,
    NonAscii(Utf16View),
}

#[derive(Debug, Clone)]
pub(crate) enum StringBuffer {
    Owned(Wtf8Buf),
    Static(&'static Wtf8),
}

impl Hash for StringBuffer {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        match self {
            StringBuffer::Owned(wtf8_buf) => wtf8_buf.hash(state),
            StringBuffer::Static(wtf8) => wtf8.hash(state),
        }
    }
}

impl StringRecord {
    /// The maximum UTf-16 length of a JS string, according to the spec (2^53 - 1).
    const MAX_UTF16_LENGTH: usize = (1 << 53) - 1;

    /// The maximum UTF-8 length of a JS string.
    const MAX_UTF8_LENGTH: usize = 3 * Self::MAX_UTF16_LENGTH;

    /// Get the byte length of the string.
    pub(crate) fn len(&self) -> usize {
        match &self.data {
            StringBuffer::Owned(buf) => buf.len(),
            StringBuffer::Static(buf) => buf.len(),
        }
    }

    fn index_mapping(&self) -> &IndexMapping {
        self.mapping.get_or_init(|| {
            if self.as_bytes().is_ascii() {
                return IndexMapping::Ascii;
            }
            let view = Utf16View::new(self.as_wtf8());
            assert!(view.len() <= Self::MAX_UTF16_LENGTH, "String is too long.");
            IndexMapping::NonAscii(view)
        })
    }

    pub(crate) fn code_units(&self) -> CodeUnits<'_> {
        match self.index_mapping() {
            IndexMapping::Ascii => {
                CodeUnits::Ascii(unsafe { core::str::from_utf8_unchecked(self.as_bytes()) })
            }
            IndexMapping::NonAscii(view) => CodeUnits::Utf16(view.units()),
        }
    }

    /// Get the WTF-16 length of the string.
    pub(crate) fn utf16_len(&self) -> usize {
        match self.index_mapping() {
            IndexMapping::Ascii => self.len(),
            IndexMapping::NonAscii(view) => view.len(),
        }
    }

    /// Get the WTF-16 code unit at a given WTF-16 code unit index.
    ///
    /// This is equivalent to the JavaScript `string.charCodeAt(idx)` method.
    pub(crate) fn char_code_at(&self, idx: usize) -> CodePoint {
        let unit = match self.index_mapping() {
            IndexMapping::Ascii => u32::from(self.as_bytes()[idx]),
            IndexMapping::NonAscii(view) => u32::from(view.units()[idx]),
        };
        // SAFETY: 0..0xFFFF is always less than 0x10FFFF.
        unsafe { CodePoint::from_u32_unchecked(unit) }
    }

    pub(crate) fn utf8_index(&self, utf16_idx: usize) -> Option<usize> {
        if utf16_idx == 0 {
            return Some(0);
        }
        match self.index_mapping() {
            IndexMapping::Ascii => {
                assert!(utf16_idx <= self.len());
                Some(utf16_idx)
            }
            IndexMapping::NonAscii(view) => view.utf8_index(utf16_idx),
        }
    }

    pub(crate) fn utf16_index(&self, utf8_idx: usize) -> usize {
        assert!(utf8_idx <= self.len());
        if utf8_idx == 0 {
            return 0;
        }
        match self.index_mapping() {
            IndexMapping::Ascii => utf8_idx,
            IndexMapping::NonAscii(view) => view.utf16_index(utf8_idx),
        }
    }

    /// Get the CodePoint at a given WTF-16 code unit index.
    ///
    /// This is equivalent to the JavaScript `string.codePointAt(idx)` method.
    pub(crate) fn code_point_at(&self, utf16_idx: usize) -> CodePoint {
        match self.index_mapping() {
            // SAFETY: ASCII is all valid CodePoints.
            IndexMapping::Ascii => unsafe {
                CodePoint::from_u32_unchecked(self.as_bytes()[utf16_idx] as u32)
            },
            IndexMapping::NonAscii(view) => view.code_point_at(utf16_idx),
        }
    }

    /// Lossily convert the string to UTF-8.
    /// Return an UTF-8 `&str` slice if the contents are well-formed in UTF-8.
    ///
    /// Surrogates are replaced with `"\u{FFFD}"` (the replacement character “�”).
    ///
    /// This only copies the data if necessary (if it contains any surrogate).
    pub(crate) fn to_string_lossy(&self) -> Cow<'_, str> {
        self.as_wtf8().to_string_lossy()
    }

    /// Try to convert the string to UTF-8 and return a `&str` slice.
    ///
    /// Return `None` if the string contains surrogates.
    ///
    /// This does not copy the data.
    #[inline]
    pub(crate) fn as_str(&self) -> Option<&str> {
        self.as_wtf8().as_str()
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        let buf = self.as_wtf8();
        // SAFETY: converting to backing store data.
        unsafe { core::mem::transmute::<&Wtf8, &[u8]>(buf) }
    }

    pub(crate) fn as_wtf8(&self) -> &Wtf8 {
        match &self.data {
            StringBuffer::Owned(buf) => buf,
            StringBuffer::Static(buf) => buf,
        }
    }

    pub(crate) fn from_str(str: &str) -> Self {
        debug_assert!(str.len() > 7);
        assert!(str.len() <= Self::MAX_UTF8_LENGTH, "String is too long.");
        StringRecord {
            data: StringBuffer::Owned(Wtf8Buf::from_str(str)),
            mapping: OnceCell::new(),
        }
    }

    pub(crate) fn from_static_str(str: &'static str) -> Self {
        debug_assert!(str.len() > 7);
        assert!(str.len() <= Self::MAX_UTF8_LENGTH, "String is too long.");
        StringRecord {
            data: StringBuffer::Static(Wtf8::from_str(str)),
            mapping: OnceCell::new(),
        }
    }

    pub(crate) fn from_string(str: String) -> Self {
        debug_assert!(str.len() > 7);
        assert!(str.len() <= Self::MAX_UTF8_LENGTH, "String is too long.");
        StringRecord {
            data: StringBuffer::Owned(Wtf8Buf::from_string(str)),
            mapping: OnceCell::new(),
        }
    }

    pub(crate) fn from_wtf8_buf(str: Wtf8Buf) -> Self {
        debug_assert!(str.len() > 7);
        assert!(str.len() <= Self::MAX_UTF8_LENGTH, "String is too long.");
        StringRecord {
            data: StringBuffer::Owned(str),
            mapping: OnceCell::new(),
        }
    }
}

impl HeapMarkAndSweep for StringRecord {
    fn mark_values(&self, _queues: &mut WorkQueues) {
        let Self {
            data: _,
            mapping: _,
        } = self;
    }

    fn sweep_values(&mut self, _compactions: &CompactionLists) {
        let Self {
            data: _,
            mapping: _,
        } = self;
    }

    fn external_bytes(&self) -> usize {
        match &self.data {
            StringBuffer::Owned(buf) => buf.len(),
            StringBuffer::Static(_) => 0,
        }
    }
}
