// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{ElementArrayKey, PropertyKey};
use crate::heap::Heap;

// Different shapes can use different prefixes of one shared key storage.
// Branching at a prefix must leave the longer shape's keys in place.
fn check_branch(source_len: u32, prefix_len: u32, expected: ElementArrayKey) {
    let mut heap = Heap::new();
    let arrays = &mut heap.elements;
    let original: Vec<_> = (0..source_len).map(PropertyKey::from).collect();
    let (cap, index) = arrays.allocate_keys_with_capacity(original.len()).unwrap();
    for (slot, key) in arrays
        .get_keys_uninit_raw(cap, index)
        .iter_mut()
        .zip(&original)
    {
        *slot = Some(*key);
    }

    let added = PropertyKey::from(100_u32);
    let (new_cap, new_index) = arrays
        .copy_keys_with_addition(cap, index, prefix_len, added)
        .unwrap();
    assert_eq!(new_cap, expected);
    let prefix_len = prefix_len as usize;
    let copy = arrays.get_keys_uninit_raw(new_cap, new_index);
    for (slot, key) in copy[..prefix_len].iter().zip(&original) {
        assert_eq!(*slot, Some(*key));
    }
    assert_eq!(copy[prefix_len], Some(added));
    assert!(copy[prefix_len + 1..].iter().all(Option::is_none));
    copy[0] = Some(added);
    assert_eq!(arrays.get_keys_raw(cap, index, source_len), &original);
}

#[test]
fn copy_prefix_to_eight_slots() {
    check_branch(17, 5, ElementArrayKey::E3);
}

#[test]
fn copy_prefix_to_sixteen_slots() {
    check_branch(17, 9, ElementArrayKey::E4);
}

#[test]
fn copy_prefix_within_same_class() {
    check_branch(8, 5, ElementArrayKey::E3);
}

#[test]
fn copy_full_storage_to_larger_class() {
    check_branch(8, 8, ElementArrayKey::E4);
}
