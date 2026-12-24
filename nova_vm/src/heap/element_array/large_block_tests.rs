// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use ahash::AHashMap;

use super::{ElementArrayKey, ElementArrays, ElementDescriptor, ElementsVector};
use crate::{
    ecmascript::{PropertyKey, Value},
    heap::Heap,
};

fn slots(elements: &mut ElementArrays, vector: &ElementsVector) -> usize {
    elements
        .get_element_storage_uninit_raw(vector.elements_index, vector.cap)
        .values
        .len()
}

fn numbers(range: core::ops::Range<u32>) -> Vec<Option<Value<'static>>> {
    range.map(|number| Some(Value::from(number))).collect()
}

#[test]
fn large_blocks_have_the_slots_they_were_asked_for() {
    let mut heap = Heap::new();
    let elements = &mut heap.elements;
    for (length, class, expected) in [
        (1_000, ElementArrayKey::E10, 1_024),
        (4_096, ElementArrayKey::E12, 4_096),
        (4_097, ElementArrayKey::E16, 4_097),
        (65_536, ElementArrayKey::E16, 65_536),
        (65_537, ElementArrayKey::E24, 65_537),
        (20_000_000, ElementArrayKey::E32, 20_000_000),
    ] {
        let before = elements.allocated_bytes;
        let vector = elements.allocate_elements_with_length(length).unwrap();
        assert_eq!(vector.cap, class);
        assert_eq!(slots(elements, &vector), expected);
        assert_eq!(elements.allocated_bytes - before, expected * 8);
    }
}

#[test]
fn values_can_be_added_one_by_one() {
    let mut heap = Heap::new();
    let elements = &mut heap.elements;
    let mut vector = elements.allocate_elements_with_length(0).unwrap();
    let expected = numbers(0..100_000);
    for value in &expected {
        vector.push(elements, *value, None).unwrap();
    }
    assert_eq!(elements.get_values(&vector), expected);
    let slots = slots(elements, &vector);
    assert!((100_000..=150_000).contains(&slots), "{slots}");
}

#[test]
fn values_and_descriptors_stay_when_blocks_grow() {
    let mut heap = Heap::new();
    let elements = &mut heap.elements;
    let mut expected = numbers(0..4_000);
    let descriptors = AHashMap::from([(
        3_999,
        ElementDescriptor::ReadOnlyUnenumerableConfigurableData,
    )]);
    let mut vector = elements
        .allocate_property_storage(&expected, Some(descriptors))
        .unwrap();
    for new_len in [4_096, 4_097, 5_000, 6_000, 65_536, 65_537, 70_000] {
        vector.reserve(elements, new_len).unwrap();
        vector.len = new_len;
        expected.resize(new_len as usize, None);
        let storage = elements.get_element_storage(&vector);
        assert_eq!(storage.values, expected);
        let descriptors = storage.descriptors.unwrap();
        assert_eq!(descriptors.len(), 1);
        assert_eq!(descriptors[&3_999].is_writable(), Some(false));
    }
}

#[test]
fn values_are_removed_from_large_blocks() {
    let mut heap = Heap::new();
    let elements = &mut heap.elements;
    let descriptors = AHashMap::from([
        (100, ElementDescriptor::ReadOnlyUnenumerableConfigurableData),
        (
            4_096,
            ElementDescriptor::ReadOnlyUnenumerableConfigurableData,
        ),
    ]);
    let source = elements
        .allocate_property_storage(&numbers(0..4_097), Some(descriptors))
        .unwrap();
    let mut vector = source;
    vector.elements_index = elements
        .realloc_values_with_removal(
            source.cap,
            source.elements_index,
            ElementArrayKey::E12,
            4_097,
            100,
        )
        .unwrap();
    vector.cap = ElementArrayKey::E12;
    vector.len = 4_096;
    let storage = elements.get_element_storage(&vector);
    assert_eq!(storage.values[..100], numbers(0..100));
    assert_eq!(storage.values[100..], numbers(101..4_097));
    assert_eq!(
        storage.descriptors.unwrap().keys().collect::<Vec<_>>(),
        [&4_095]
    );
}

#[test]
fn copies_have_their_own_values() {
    let mut heap = Heap::new();
    let elements = &mut heap.elements;
    let expected = numbers(0..70_000);
    let source = elements.allocate_property_storage(&expected, None).unwrap();
    let copy = elements.shallow_clone(&source).unwrap();
    elements.get_values_mut(&source).fill(None);
    assert_eq!(elements.get_values(&copy), expected);
}

#[test]
fn keys_are_added_and_removed_in_large_blocks() {
    let mut heap = Heap::new();
    let elements = &mut heap.elements;
    let expected: Vec<_> = (0..70_000).map(PropertyKey::from).collect();
    let (mut cap, mut index) = elements.allocate_keys_with_capacity(0).unwrap();
    let mut len = 0;
    for key in &expected {
        // SAFETY: nothing else uses these keys.
        unsafe { elements.push_key(&mut cap, &mut index, &mut len, *key) }.unwrap();
    }
    assert_eq!(elements.get_keys_raw(cap, index, len), expected);

    // A shape with one more key, and one without a key.
    let added = PropertyKey::from(100_000);
    let (new_cap, new_index) = elements
        .copy_keys_with_addition(cap, index, len, added)
        .unwrap();
    let keys = elements.get_keys_raw(new_cap, new_index, len + 1);
    assert_eq!(keys[..70_000], expected);
    assert_eq!(keys[70_000], added);
    let (new_cap, new_index) = elements
        .copy_keys_with_removal(cap, index, len, 65_536)
        .unwrap();
    let keys = elements.get_keys_raw(new_cap, new_index, len - 1);
    assert_eq!(keys[..65_536], expected[..65_536]);
    assert_eq!(keys[65_536..], expected[65_537..]);

    // Room for private names in a block that is full.
    let (mut cap, mut index) = elements
        .copy_keys_with_capacity(5_000, cap, index, 5_000)
        .unwrap();
    assert_eq!(elements.get_keys_uninit_raw(cap, index).len(), 5_000);
    elements
        .reserve_keys_raw(&mut index, &mut cap, 5_000, 3)
        .unwrap();
    assert!(elements.get_keys_uninit_raw(cap, index).len() >= 5_003);
    assert_eq!(elements.get_keys_raw(cap, index, 5_000), &expected[..5_000]);
}
