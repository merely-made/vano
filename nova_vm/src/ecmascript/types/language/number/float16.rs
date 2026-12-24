// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// ### IEEE 754-2019 binary16
///
/// A 16-bit floating point number: 1 bit for the sign, 5 for the exponent and
/// 10 for the fraction. The elements of a Float16Array have this type.
///
/// Rust's own `f16` isn't stable yet. An [`f64`] holds each of these numbers
/// exactly, so everything but storing them is done with an [`f64`].
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Float16(u16);

impl Float16 {
    /// Not a number.
    pub const NAN: Self = Self(0x7e00);

    /// Convert a number to the nearest 16-bit one. If two are equally near,
    /// the one with an even fraction is taken.
    ///
    /// The number is rounded once: going through an [`f32`] would round twice,
    /// and that gives a different result for some numbers.
    pub const fn from_f64(value: f64) -> Self {
        /// Number of fraction bits that an [`f64`] has more.
        const EXTRA_BITS: i32 = 52 - 10;

        let bits = value.to_bits();
        let sign = ((bits >> 48) & 0x8000) as u16;
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1 << 52) - 1);
        if exponent == 0x7ff && fraction != 0 {
            return Self::NAN;
        }
        // The exponent field that the result has, if it is a normal number.
        let exponent = exponent - 1023 + 15;
        if exponent >= 0x1f {
            // Infinite, or greater than all 16-bit numbers.
            return Self(sign | 0x7c00);
        }
        if exponent < -10 {
            // Less than half of the smallest 16-bit number.
            return Self(sign);
        }
        // The fraction with the leading 1 that isn't stored.
        let significand = fraction | (1 << 52);
        let (shift, exponent) = if exponent > 0 {
            // The leading 1 adds one to the exponent field.
            (EXTRA_BITS, (exponent as u16 - 1) << 10)
        } else {
            // A subnormal number: the leading 1 is stored, too.
            (EXTRA_BITS + 1 - exponent, 0)
        };
        let result = exponent + (significand >> shift) as u16;
        let rest = significand & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        // Note: if all bits of the fraction are set, then rounding up carries
        // into the exponent. That is right, also when it gives infinity.
        let round_up = rest > half || (rest == half && result & 1 == 1);
        Self(sign | (result + round_up as u16))
    }

    /// Convert to an [`f64`], which can hold every 16-bit number.
    pub const fn into_f64(self) -> f64 {
        let sign = ((self.0 & 0x8000) as u64) << 48;
        let exponent = ((self.0 >> 10) & 0x1f) as u64;
        let fraction = (self.0 & 0x3ff) as u64;
        let magnitude = match exponent {
            // Zero, or a subnormal number: a multiple of 2 ** -24.
            0 => (fraction as f64 / (1 << 24) as f64).to_bits(),
            0x1f if fraction == 0 => f64::INFINITY.to_bits(),
            0x1f => return f64::NAN,
            _ => ((exponent + 1023 - 15) << 52) | (fraction << (52 - 10)),
        };
        f64::from_bits(sign | magnitude)
    }

    /// The number that is stored as these bits.
    #[inline(always)]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// The bits that the number is stored as.
    #[inline(always)]
    pub const fn to_bits(self) -> u16 {
        self.0
    }
}

impl core::fmt::Debug for Float16 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.into_f64().fmt(f)
    }
}

impl PartialEq for Float16 {
    fn eq(&self, other: &Self) -> bool {
        self.into_f64() == other.into_f64()
    }
}

impl From<Float16> for f64 {
    #[inline]
    fn from(value: Float16) -> Self {
        value.into_f64()
    }
}

#[cfg(test)]
mod tests {
    use super::Float16;

    /// Every 16-bit number comes back from an f64, and so do the numbers in
    /// the middle between it and the next one: as the one with an even
    /// fraction, or as the nearest one if something is added or taken away.
    #[test]
    fn conversion_takes_the_nearest_number() {
        for sign in [0, 0x8000] {
            for bits in 0..0x7c00 {
                let number = Float16(sign | bits).into_f64();
                assert_eq!(Float16::from_f64(number).to_bits(), sign | bits);
                // Note: the number after the last one would be 65536.
                let next = if bits == 0x7bff {
                    65536f64.copysign(number)
                } else {
                    Float16(sign | (bits + 1)).into_f64()
                };
                let middle = (number + next) / 2.0;
                let even = bits + (bits & 1);
                assert_eq!(Float16::from_f64(middle).to_bits(), sign | even);
                let towards_zero = f64::from_bits(middle.to_bits() - 1);
                assert_eq!(Float16::from_f64(towards_zero).to_bits(), sign | bits);
                let away_from_zero = f64::from_bits(middle.to_bits() + 1);
                assert_eq!(
                    Float16::from_f64(away_from_zero).to_bits(),
                    sign | (bits + 1)
                );
            }
        }
    }

    #[test]
    fn numbers_without_a_nearest_number() {
        let bits = |value| Float16::from_f64(value).to_bits();
        assert_eq!(bits(f64::INFINITY), 0x7c00);
        assert_eq!(bits(f64::NEG_INFINITY), 0xfc00);
        assert_eq!(bits(f64::MAX), 0x7c00);
        assert_eq!(bits(f64::MIN_POSITIVE), 0);
        assert_eq!(bits(-f64::from_bits(1)), 0x8000);
        assert_eq!(bits(f64::NAN), 0x7e00);
        assert_eq!(bits(-f64::NAN), 0x7e00);
        assert_eq!(Float16(0x7c00).into_f64(), f64::INFINITY);
        assert_eq!(Float16(0xfc00).into_f64(), f64::NEG_INFINITY);
        assert!(Float16(0x7c01).into_f64().is_nan());
        assert!(Float16(0xffff).into_f64().is_nan());
        assert!(Float16(0x8000).into_f64().is_sign_negative());
    }
}
