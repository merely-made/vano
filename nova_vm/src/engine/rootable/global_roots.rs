use super::{HeapRootData, HeapRootRef};

#[derive(Debug, Default, Clone)]
pub(crate) struct GlobalRoots {
    slots: Vec<HeapRootData>,
    free: Vec<HeapRootRef>,
}

impl GlobalRoots {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.slots.len() == self.free.len()
    }

    pub(crate) fn insert(&mut self, value: HeapRootData) -> HeapRootRef {
        if let Some(root) = self.free.pop() {
            self.slots[root.to_index()] = value;
            root
        } else {
            let root = HeapRootRef::from_index(self.slots.len());
            self.slots.push(value);
            root
        }
    }

    pub(crate) fn get(&self, root: HeapRootRef) -> HeapRootData {
        self.slots[root.to_index()]
    }

    pub(crate) fn take(&mut self, root: HeapRootRef) -> HeapRootData {
        let value = core::mem::replace(&mut self.slots[root.to_index()], HeapRootData::Empty);
        if value != HeapRootData::Empty {
            self.free.push(root);
        }
        value
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &HeapRootData> {
        self.slots
            .iter()
            .filter(|value| **value != HeapRootData::Empty)
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut HeapRootData> {
        self.slots
            .iter_mut()
            .filter(|value| **value != HeapRootData::Empty)
    }

    pub(crate) fn trim(&mut self) {
        let len = self
            .slots
            .iter()
            .rposition(|value| *value != HeapRootData::Empty)
            .map_or(0, |last| last + 1);
        self.slots.truncate(len);
        self.free.retain(|root| root.to_index() < len);
        self.free
            .sort_unstable_by_key(|root| core::cmp::Reverse(root.to_index()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ecmascript::Symbol, heap::HeapIndexHandle};

    fn symbol(index: u32) -> HeapRootData {
        HeapRootData::Symbol(Symbol::from_index_u32(index))
    }

    #[test]
    fn released_slots_are_used_again() {
        let mut roots = GlobalRoots::default();
        let first = roots.insert(symbol(1));
        let second = roots.insert(symbol(2));
        let third = roots.insert(symbol(3));
        assert_eq!(roots.take(second), symbol(2));
        assert_eq!(roots.take(second), HeapRootData::Empty);
        let fourth = roots.insert(symbol(4));
        assert_eq!(fourth.to_index(), second.to_index());
        assert_eq!(roots.insert(symbol(5)).to_index(), 3);
        assert_eq!(roots.get(first), symbol(1));
        assert_eq!(roots.get(third), symbol(3));
        assert_eq!(roots.get(fourth), symbol(4));
    }

    #[test]
    fn trimming_drops_only_the_empty_end() {
        let mut roots = GlobalRoots::default();
        let handles = (0..6).map(|i| roots.insert(symbol(i))).collect::<Vec<_>>();
        for index in [1, 5, 2, 4] {
            roots.take(handles[index]);
        }
        roots.trim();
        assert_eq!(roots.slots.len(), 4);
        assert_eq!(roots.get(handles[3]), symbol(3));
        assert_eq!(roots.insert(symbol(7)).to_index(), 1);
        assert_eq!(roots.insert(symbol(8)).to_index(), 2);
        assert_eq!(roots.insert(symbol(9)).to_index(), 4);
        assert!(!roots.is_empty());
        for index in 0..5 {
            roots.take(HeapRootRef::from_index(index));
        }
        assert!(roots.is_empty());
        roots.trim();
        assert_eq!(roots.slots.len(), 0);
        assert_eq!(roots.insert(symbol(10)).to_index(), 0);
    }
}
