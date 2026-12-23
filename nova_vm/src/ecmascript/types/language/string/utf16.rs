use wtf8::{CodePoint, Wtf8};

#[derive(Debug, Clone, Copy)]
pub(crate) enum CodeUnits<'a> {
    Ascii(&'a str),
    Utf16(&'a [u16]),
}

impl<'a> CodeUnits<'a> {
    pub(super) fn utf16(self) -> Option<&'a [u16]> {
        match self {
            Self::Ascii(_) => None,
            Self::Utf16(units) => Some(units),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Utf16View {
    units: Box<[u16]>,
    offsets: Box<[usize]>,
}

fn is_lead(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_trail(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

impl Utf16View {
    const STEP: usize = 64;

    pub(super) fn new(text: &Wtf8) -> Self {
        let mut units = Vec::with_capacity(text.len());
        units.extend(text.to_ill_formed_utf16());
        let mut view = Self {
            units: units.into_boxed_slice(),
            offsets: Box::default(),
        };
        let mut offsets = Vec::with_capacity(view.len() / Self::STEP + 2);
        let mut offset = 0;
        for index in 0..view.len() {
            if index % Self::STEP == 0 {
                offsets.push(offset);
            }
            offset += view.width(index);
        }
        offsets.push(offset);
        debug_assert_eq!(offset, text.len());
        view.offsets = offsets.into_boxed_slice();
        view
    }

    pub(super) fn units(&self) -> &[u16] {
        &self.units
    }

    pub(super) fn len(&self) -> usize {
        self.units.len()
    }

    fn splits_pair(&self, index: usize) -> bool {
        index > 0
            && self.units.get(index).copied().is_some_and(is_trail)
            && is_lead(self.units[index - 1])
    }

    fn width(&self, index: usize) -> usize {
        match self.units[index] {
            0..=0x7F => 1,
            0x80..=0x7FF => 2,
            0xD800..=0xDFFF if self.splits_pair(index) || self.splits_pair(index + 1) => 2,
            _ => 3,
        }
    }

    pub(super) fn utf8_index(&self, index: usize) -> Option<usize> {
        assert!(index <= self.len());
        if self.splits_pair(index) {
            return None;
        }
        let step = index / Self::STEP;
        let start = step * Self::STEP;
        Some(self.offsets[step] + (start..index).map(|i| self.width(i)).sum::<usize>())
    }

    pub(super) fn utf16_index(&self, offset: usize) -> usize {
        let step = self.offsets.partition_point(|start| *start <= offset) - 1;
        let mut index = (step * Self::STEP).min(self.len());
        let mut reached = self.offsets[step];
        while reached < offset {
            reached += self.width(index);
            index += 1;
        }
        assert_eq!(reached, offset);
        index
    }

    pub(super) fn code_point_at(&self, index: usize) -> CodePoint {
        let unit = u32::from(self.units[index]);
        let code = if self.splits_pair(index + 1) {
            0x10000 + ((unit - 0xD800) << 10) + (u32::from(self.units[index + 1]) - 0xDC00)
        } else {
            unit
        };
        CodePoint::from_u32(code).expect("a surrogate pair encodes a code point")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wtf8::Wtf8Buf;

    fn check(units: &[u16]) {
        let text = Wtf8Buf::from_ill_formed_utf16(units);
        let view = Utf16View::new(&text);
        assert_eq!(view.units(), units);
        let mut index = 0;
        let mut offset = 0;
        for code_point in text.code_points() {
            let code = code_point.to_u32();
            assert_eq!(view.utf8_index(index), Some(offset));
            assert_eq!(view.utf16_index(offset), index);
            assert_eq!(view.code_point_at(index), code_point);
            index += 1;
            if code > 0xFFFF {
                assert_eq!(view.utf8_index(index), None);
                assert_eq!(view.code_point_at(index).to_u32(), u32::from(units[index]));
                index += 1;
            }
            offset += match code {
                0..=0x7F => 1,
                0x80..=0x7FF => 2,
                0x800..=0xFFFF => 3,
                _ => 4,
            };
        }
        assert_eq!(view.utf8_index(index), Some(text.len()));
        assert_eq!(view.utf16_index(text.len()), index);
    }

    #[test]
    fn indices_agree_with_the_text() {
        let samples: [&[u16]; 7] = [
            &[0x61],
            &[0xE9],
            &[0x20AC],
            &[0xD83D, 0xDE00],
            &[0xD83D],
            &[0xDE00],
            &[0xDE00, 0xD83D],
        ];
        let mut state = 1usize;
        for length in 1..200 {
            let mut units = Vec::new();
            for _ in 0..length {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                units.extend_from_slice(samples[(state >> 33) % samples.len()]);
            }
            check(&units);
        }
        for lead in 60..70 {
            let mut units = vec![0x61; lead];
            units.extend([0xD83D, 0xDE00, 0xDE00, 0x20AC]);
            check(&units);
        }
    }
}
