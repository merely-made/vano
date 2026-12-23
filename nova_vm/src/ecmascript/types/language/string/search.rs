use core::{cmp::Ordering, ops::Range};
use std::borrow::Cow;

use memchr::memmem;
use wtf8::{Wtf8, Wtf8Buf};

use super::{CodeUnits, String};
use crate::{
    ecmascript::Agent,
    engine::{Bindable, NoGcScope},
    heap::{ArenaAccess, StringHeapAccess},
};

fn can_split_a_pair(needle: &[u8]) -> bool {
    matches!(needle, [0xED, 0xB0..=0xBF, ..]) || matches!(needle, [.., 0xED, 0xA0..=0xAF, _])
}

fn first_difference(left: &[u8], right: &[u8]) -> Option<usize> {
    const STEP: usize = 32;
    let equal_steps = left
        .chunks(STEP)
        .zip(right.chunks(STEP))
        .take_while(|(left, right)| left == right)
        .count();
    let start = equal_steps * STEP;
    left.get(start..)?
        .iter()
        .zip(right.get(start..)?)
        .position(|(left, right)| left != right)
        .map(|found| start + found)
}

impl String<'_> {
    pub(crate) fn code_units_<'a>(
        &'a self,
        agent: &'a impl StringHeapAccess,
        buffer: &'a mut [u16; 7],
    ) -> CodeUnits<'a> {
        match self {
            String::String(s) => s.get(agent).code_units(),
            String::SmallString(s) => {
                if s.is_ascii()
                    && let Some(text) = s.as_str()
                {
                    return CodeUnits::Ascii(text);
                }
                let mut len = 0;
                for unit in s.as_wtf8().to_ill_formed_utf16() {
                    buffer[len] = unit;
                    len += 1;
                }
                CodeUnits::Utf16(&buffer[..len])
            }
        }
    }

    fn code_units_with_<'a>(
        &'a self,
        agent: &'a impl StringHeapAccess,
        needle: &'a String,
        buffers: &'a mut [[u16; 7]; 2],
    ) -> Option<(&'a [u16], &'a [u16])> {
        let [text, pattern] = buffers;
        let text = self.code_units_(agent, text).utf16()?;
        let pattern = needle.code_units_(agent, pattern).utf16()?;
        Some((text, pattern))
    }

    pub(crate) fn compare_(self, agent: &impl StringHeapAccess, other: String) -> Ordering {
        let (left, right) = (self.as_bytes_(agent), other.as_bytes_(agent));
        let Some(index) = first_difference(left, right) else {
            return left.len().cmp(&right.len());
        };
        if left[index].max(right[index]) < 0xF0 {
            return left[index].cmp(&right[index]);
        }
        let left = self.as_wtf8_(agent).slice_from(index);
        let right = other.as_wtf8_(agent).slice_from(index);
        left.to_ill_formed_utf16().cmp(right.to_ill_formed_utf16())
    }

    fn boundary_from(self, agent: &impl StringHeapAccess, index: usize) -> usize {
        self.utf8_index_(agent, index)
            .or_else(|| self.utf8_index_(agent, index + 1))
            .expect("a surrogate pair ends at a character boundary")
    }

    fn boundary_until(self, agent: &impl StringHeapAccess, index: usize) -> usize {
        self.utf8_index_(agent, index)
            .or_else(|| self.utf8_index_(agent, index - 1))
            .expect("a surrogate pair starts at a character boundary")
    }

    pub(crate) fn find_(
        self,
        agent: &impl StringHeapAccess,
        needle: String,
        from: usize,
    ) -> Option<usize> {
        let from = if from == 0 {
            0
        } else {
            from.min(self.utf16_len_(agent))
        };
        let pattern = needle.as_bytes_(agent);
        if pattern.is_empty() {
            return Some(from);
        }
        if can_split_a_pair(pattern) {
            let mut buffers = [[0; 7]; 2];
            let (units, pattern) = self.code_units_with_(agent, &needle, &mut buffers)?;
            return units[from..]
                .windows(pattern.len())
                .position(|window| window == pattern)
                .map(|found| from + found);
        }
        let start = self.boundary_from(agent, from);
        memmem::find(&self.as_bytes_(agent)[start..], pattern)
            .map(|found| self.utf16_index_(agent, start + found))
    }

    pub(crate) fn find_last_(
        self,
        agent: &impl StringHeapAccess,
        needle: String,
        from: usize,
    ) -> Option<usize> {
        let pattern = needle.as_bytes_(agent);
        if pattern.is_empty() {
            return Some(from.min(self.utf16_len_(agent)));
        }
        if can_split_a_pair(pattern) {
            let mut buffers = [[0; 7]; 2];
            let (units, pattern) = self.code_units_with_(agent, &needle, &mut buffers)?;
            return units
                .windows(pattern.len())
                .take(from.saturating_add(1))
                .rposition(|window| window == pattern);
        }
        let text = self.as_bytes_(agent);
        let end = if from >= text.len() {
            text.len()
        } else {
            let from = from.min(self.utf16_len_(agent));
            text.len()
                .min(self.boundary_until(agent, from) + pattern.len())
        };
        memmem::rfind(&text[..end], pattern).map(|found| self.utf16_index_(agent, found))
    }

    pub(crate) fn find_all_(
        self,
        agent: &impl StringHeapAccess,
        needle: String,
        from: usize,
        limit: usize,
    ) -> Vec<usize> {
        let length = self.utf16_len_(agent);
        let pattern = needle.as_bytes_(agent);
        if pattern.is_empty() {
            return (from..=length).take(limit).collect();
        }
        let mut found = Vec::new();
        if from > length {
            return found;
        }
        if !can_split_a_pair(pattern) {
            let start = self.boundary_from(agent, from);
            found.extend(
                memmem::find_iter(&self.as_bytes_(agent)[start..], pattern)
                    .take(limit)
                    .map(|found| self.utf16_index_(agent, start + found)),
            );
            return found;
        }
        let mut buffers = [[0; 7]; 2];
        let Some((units, pattern)) = self.code_units_with_(agent, &needle, &mut buffers) else {
            return found;
        };
        let mut index = from;
        while found.len() < limit && index + pattern.len() <= units.len() {
            if units[index..].starts_with(pattern) {
                found.push(index);
                index += pattern.len();
            } else {
                index += 1;
            }
        }
        found
    }

    pub(crate) fn starts_with_at_(
        self,
        agent: &impl StringHeapAccess,
        needle: String,
        start: usize,
    ) -> bool {
        let pattern = needle.as_bytes_(agent);
        if pattern.is_empty() {
            return true;
        }
        let start = if start == 0 {
            0
        } else {
            start.min(self.utf16_len_(agent))
        };
        if can_split_a_pair(pattern) {
            return self
                .code_units_with_(agent, &needle, &mut [[0; 7]; 2])
                .is_some_and(|(units, pattern)| units[start..].starts_with(pattern));
        }
        self.utf8_index_(agent, start)
            .is_some_and(|start| self.as_bytes_(agent)[start..].starts_with(pattern))
    }

    pub(crate) fn ends_with_at_(
        self,
        agent: &impl StringHeapAccess,
        needle: String,
        end: usize,
    ) -> bool {
        let pattern = needle.as_bytes_(agent);
        if pattern.is_empty() {
            return true;
        }
        if can_split_a_pair(pattern) {
            return self
                .code_units_with_(agent, &needle, &mut [[0; 7]; 2])
                .is_some_and(|(units, pattern)| units[..end.min(units.len())].ends_with(pattern));
        }
        let text = self.as_bytes_(agent);
        if end >= text.len() {
            return text.ends_with(pattern);
        }
        self.utf8_index_(agent, end.min(self.utf16_len_(agent)))
            .is_some_and(|end| text[..end].ends_with(pattern))
    }

    pub(crate) fn push_range_(
        self,
        agent: &impl StringHeapAccess,
        buffer: &mut Wtf8Buf,
        range: Range<usize>,
    ) {
        if range.is_empty() {
            return;
        }
        let start = match self.utf8_index_(agent, range.start) {
            Some(start) => start,
            None => {
                buffer.push(self.char_code_at_(agent, range.start));
                self.boundary_from(agent, range.start)
            }
        };
        let end = self.boundary_until(agent, range.end);
        if start < end {
            buffer.push_wtf8(self.as_wtf8_(agent).slice(start, end));
        }
        if self.utf8_index_(agent, range.end).is_none() {
            buffer.push(self.char_code_at_(agent, range.end - 1));
        }
    }

    pub(crate) fn substring_<'gc>(
        self,
        agent: &mut Agent,
        range: Range<usize>,
        gc: NoGcScope<'gc, '_>,
    ) -> String<'gc> {
        if range.start == 0 && range.end == self.utf16_len_(agent) {
            return self.bind(gc);
        }
        let mut buffer = Wtf8Buf::with_capacity(range.len());
        self.push_range_(agent, &mut buffer, range);
        String::from_wtf8_buf(agent, buffer, gc)
    }
}

pub(crate) fn map_scalar_text(
    text: &Wtf8,
    mut convert: impl for<'a> FnMut(&'a str) -> Cow<'a, str>,
) -> Wtf8Buf {
    let mut result = Wtf8Buf::with_capacity(text.len());
    let mut rest = text;
    while rest.len() > 0 {
        if let Some(text) = rest.as_str() {
            result.push_str(&convert(text));
            break;
        }
        let mut length = 0;
        let mut surrogate = None;
        for code_point in rest.code_points() {
            let Some(character) = code_point.to_char() else {
                surrogate = Some(code_point);
                break;
            };
            length += character.len_utf8();
        }
        if let Some(text) = rest.slice_to(length).as_str() {
            result.push_str(&convert(text));
        }
        let Some(surrogate) = surrogate else {
            break;
        };
        result.push(surrogate);
        rest = rest.slice_from(length + 3);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecmascript::{AgentOptions, DefaultHostHooks};
    use crate::engine::GcScope;

    fn code_units(text: &Wtf8) -> Vec<u16> {
        text.to_ill_formed_utf16().collect()
    }

    fn random_units(state: &mut u64, alphabet: &[u16], length: usize) -> Vec<u16> {
        (0..length)
            .map(|_| {
                *state ^= *state << 13;
                *state ^= *state >> 7;
                *state ^= *state << 17;
                alphabet[*state as usize % alphabet.len()]
            })
            .collect()
    }

    #[test]
    fn strings_are_ordered_by_code_units() {
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let gc = GcScope::new(&mut gc, &mut scope);
        let gc = gc.into_nogc();
        let alphabet = [
            0x61, 0xE9, 0x1234, 0xD7FF, 0xD800, 0xD83D, 0xDC00, 0xDE00, 0xE000, 0xFFFF,
        ];
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for round in 0..20_000 {
            let shared = random_units(&mut state, &alphabet, round % 70);
            let [left, right] = [round % 3, round % 4].map(|length| {
                let mut units = shared.clone();
                units.extend(random_units(&mut state, &alphabet, length));
                units
            });
            let mut string = |units: &[u16]| {
                String::from_wtf8_buf(&mut agent, Wtf8Buf::from_ill_formed_utf16(units), gc)
            };
            let (left_string, right_string) = (string(&left), string(&right));
            assert_eq!(
                left_string.compare_(&agent, right_string),
                left.cmp(&right),
                "{left:x?} {right:x?}"
            );
        }
    }

    #[test]
    fn searches_agree_with_code_units() {
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let gc = GcScope::new(&mut gc, &mut scope);
        let gc = gc.into_nogc();
        let alphabet = [0x61, 0x62, 0xE9, 0xD83D, 0xDE00];
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for round in 0..4000 {
            let units = random_units(&mut state, &alphabet, round % 23);
            let pattern = random_units(&mut state, &alphabet, round % 4);
            let text =
                String::from_wtf8_buf(&mut agent, Wtf8Buf::from_ill_formed_utf16(&units), gc);
            let needle =
                String::from_wtf8_buf(&mut agent, Wtf8Buf::from_ill_formed_utf16(&pattern), gc);
            let at = |start: usize| units[start..].starts_with(&pattern);
            for from in 0..=units.len() + 1 {
                let clamped = from.min(units.len());
                let first = (clamped..=units.len()).find(|start| at(*start));
                let last = (0..=clamped).rev().find(|start| at(*start));
                assert_eq!(text.find_(&agent, needle, from), first, "{units:x?}");
                assert_eq!(text.find_last_(&agent, needle, from), last, "{units:x?}");
                assert_eq!(text.starts_with_at_(&agent, needle, from), at(clamped));
                assert_eq!(
                    text.ends_with_at_(&agent, needle, from),
                    units[..clamped].ends_with(&pattern)
                );
                for end in clamped..=units.len() {
                    let part = text.substring_(&mut agent, clamped..end, gc);
                    assert_eq!(code_units(part.as_wtf8_(&agent)), &units[clamped..end]);
                }
            }
            for from in 0..=units.len() + 1 {
                let mut all = Vec::new();
                let mut start = from;
                while let Some(found) = (start..=units.len()).find(|start| at(*start)) {
                    all.push(found);
                    start = found + pattern.len().max(1);
                }
                for limit in [0, 1, 2, usize::MAX] {
                    assert_eq!(
                        text.find_all_(&agent, needle, from, limit),
                        all[..all.len().min(limit)],
                        "{units:x?} {pattern:x?} from {from}"
                    );
                }
            }
            let mut buffer = [0; 7];
            match text.code_units_(&agent, &mut buffer) {
                CodeUnits::Ascii(text) => {
                    assert_eq!(text.encode_utf16().collect::<Vec<_>>(), units);
                }
                CodeUnits::Utf16(text) => assert_eq!(text, units),
            }
        }
    }

    #[test]
    fn conversions_keep_lone_surrogates() {
        let units = [0x41, 0xD83D, 0xC9, 0xDE00, 0xD83D, 0xDE00, 0x42];
        let text = Wtf8Buf::from_ill_formed_utf16(&units);
        let lower = map_scalar_text(&text, |text| text.to_lowercase().into());
        assert_eq!(
            code_units(&lower),
            [0x61, 0xD83D, 0xE9, 0xDE00, 0xD83D, 0xDE00, 0x62]
        );
        assert_eq!(
            code_units(&map_scalar_text(&text, |text| text.into())),
            units
        );
    }
}
