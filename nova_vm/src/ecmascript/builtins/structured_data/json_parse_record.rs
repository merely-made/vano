// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [JSON Parse Record](https://tc39.es/ecma262/#sec-json-parse-record)
//!
//! What `JSON.parse` has read, for its reviver.

use core::ops::Range;

use ahash::AHashMap;
use wtf8::{CodePoint, Wtf8Buf};

use crate::{
    ecmascript::{Agent, PropertyKey, String, Value, same_value},
    engine::{NoGcScope, ScopableCollection, ScopedCollection},
};

/// The records of a text in the order in which their values end, so the
/// records of an array's elements and of an object's entries stand directly in
/// front of its own.
#[derive(Default)]
pub(super) struct ParsedValues<'gc> {
    nodes: Vec<ParseNode>,
    keys: Vec<PropertyKey<'gc>>,
    values: Vec<Value<'gc>>,
}

struct ParseNode {
    /// The place of a string, number, boolean or null in the text.
    source: Range<usize>,
    /// The number of records that belong to the value, its own included.
    records: usize,
}

impl<'gc> ParsedValues<'gc> {
    pub(super) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Add the record of a value whose elements or entries begin at the record
    /// `first`.
    pub(super) fn push(
        &mut self,
        key: PropertyKey<'gc>,
        value: Value<'gc>,
        source: Range<usize>,
        first: usize,
    ) {
        self.nodes.push(ParseNode {
            source,
            records: self.nodes.len() + 1 - first,
        });
        self.keys.push(key);
        self.values.push(value);
    }
}

/// The initial state of the values of a text.
pub(super) struct Snapshot<'scope> {
    text: Vec<u32>,
    nodes: Vec<ParseNode>,
    keys: ScopedCollection<'scope, Vec<PropertyKey<'static>>>,
    values: ScopedCollection<'scope, Vec<Value<'static>>>,
}

impl<'scope> Snapshot<'scope> {
    pub(super) fn new(
        agent: &Agent,
        text: Vec<u32>,
        parsed: ParsedValues,
        gc: NoGcScope<'_, 'scope>,
    ) -> Self {
        Self {
            text,
            nodes: parsed.nodes,
            keys: parsed.keys.scope(agent, gc),
            values: parsed.values.scope(agent, gc),
        }
    }

    /// The record of the whole text.
    pub(super) fn root(&self) -> usize {
        self.nodes.len() - 1
    }

    /// Is this still the value that the record is about?
    pub(super) fn is_unmodified(
        &self,
        agent: &Agent,
        record: usize,
        value: Value,
        gc: NoGcScope,
    ) -> bool {
        same_value(agent, self.values.get(agent, record, gc), value)
    }

    /// The source text of a string, number, boolean or null.
    pub(super) fn source_text<'gc>(
        &self,
        agent: &mut Agent,
        record: usize,
        gc: NoGcScope<'gc, '_>,
    ) -> String<'gc> {
        let source = self.nodes[record].source.clone();
        let mut text = Wtf8Buf::with_capacity(source.len());
        for point in &self.text[source] {
            // Code points of a JS string are at most U+10FFFF.
            text.push(CodePoint::from_u32(*point).unwrap());
        }
        String::from_wtf8_buf(agent, text, gc)
    }

    /// The records of an array's elements or an object's entries in the order
    /// of the text.
    pub(super) fn children(&self, record: usize) -> Vec<usize> {
        let first = record + 1 - self.nodes[record].records;
        let mut children = Vec::new();
        let mut end = record;
        while end > first {
            let child = end - 1;
            children.push(child);
            end = child + 1 - self.nodes[child].records;
        }
        children.reverse();
        children
    }

    /// The record of the entry with each of these keys.
    pub(super) fn entries(
        &self,
        agent: &Agent,
        record: usize,
        keys: &ScopedCollection<Vec<PropertyKey<'static>>>,
        gc: NoGcScope,
    ) -> Vec<Option<usize>> {
        // Of several entries with the same name, the last one has given the
        // property its value.
        let entries: AHashMap<PropertyKey, usize> = self
            .children(record)
            .into_iter()
            .map(|entry| (self.keys.get(agent, entry, gc), entry))
            .collect();
        (0..keys.len(agent))
            .map(|index| entries.get(&keys.get(agent, index, gc)).copied())
            .collect()
    }
}
