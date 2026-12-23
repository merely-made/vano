// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use num_bigint::BigUint;

/// A macro which matches a radix and on a match defines a constant called
/// RADIX to the appropriate radix.
macro_rules! with_radix {
    ($radix:ident, $expr:expr) => {
        match $radix {
            2 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(2);
                $expr
            }
            3 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(3);
                $expr
            }
            4 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(4);
                $expr
            }
            5 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(5);
                $expr
            }
            6 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(6);
                $expr
            }
            7 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(7);
                $expr
            }
            8 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(8);
                $expr
            }
            9 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(9);
                $expr
            }
            10 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(10);
                $expr
            }
            11 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(11);
                $expr
            }
            12 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(12);
                $expr
            }
            13 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(13);
                $expr
            }
            14 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(14);
                $expr
            }
            15 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(15);
                $expr
            }
            16 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(16);
                $expr
            }
            17 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(17);
                $expr
            }
            18 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(18);
                $expr
            }
            19 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(19);
                $expr
            }
            20 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(20);
                $expr
            }
            21 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(21);
                $expr
            }
            22 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(22);
                $expr
            }
            23 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(23);
                $expr
            }
            24 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(24);
                $expr
            }
            25 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(25);
                $expr
            }
            26 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(26);
                $expr
            }
            27 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(27);
                $expr
            }
            28 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(28);
                $expr
            }
            29 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(29);
                $expr
            }
            30 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(30);
                $expr
            }
            31 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(31);
                $expr
            }
            32 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(32);
                $expr
            }
            33 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(33);
                $expr
            }
            34 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(34);
                $expr
            }
            35 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(35);
                $expr
            }
            36 => {
                const RADIX: u128 = lexical::NumberFormatBuilder::from_radix(36);
                $expr
            }
            _ => unreachable!(),
        }
    };
}
pub(crate) use with_radix;

/// Convert a Number to a string of digits in the given radix.
///
/// The fraction gets as many digits as it takes to tell the Number from its
/// neighbours, as in browsers. Integers that are too large to have all of their
/// digits get zeros for the last ones.
pub(crate) fn f64_to_string_with_radix(value: f64, radix: u32) -> std::string::String {
    if value.is_nan() {
        return "NaN".into();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}Infinity");
    }
    let value = value.abs();
    let mut integer = value.floor();
    let mut fraction = value - integer;
    // Half of the distance to the next Number.
    let mut delta = ((value.next_up() - value) * 0.5).max(0.0f64.next_up());
    let mut fraction_digits = Vec::new();
    let base = f64::from(radix);
    while fraction >= delta {
        fraction *= base;
        delta *= base;
        let digit = fraction as u32;
        fraction_digits.push(digit);
        fraction -= f64::from(digit);
        let rounds_up = fraction > 0.5 || (fraction == 0.5 && digit & 1 == 1);
        if rounds_up && fraction + delta > 1.0 {
            // The next higher digit is close enough to end here.
            loop {
                match fraction_digits.pop() {
                    Some(digit) if digit + 1 < radix => {
                        fraction_digits.push(digit + 1);
                        break;
                    }
                    Some(_) => {}
                    None => {
                        integer += 1.0;
                        break;
                    }
                }
            }
            break;
        }
    }
    let mut string = std::string::String::from(sign);
    // Below 2^53 every integer is a Number of its own.
    if integer < (1u64 << 53) as f64 {
        string.push_str(&BigUint::from(integer as u64).to_str_radix(radix));
    } else {
        string.push_str(&nearest_round_integer(integer, radix).to_str_radix(radix));
    }
    let to_char = |digit: &u32| char::from_digit(*digit, radix).unwrap();
    if !fraction_digits.is_empty() {
        string.push('.');
        string.extend(fraction_digits.iter().map(to_char));
    }
    string
}

/// Returns the integer with the most zeros at its end in the given radix that
/// is still read as `value`, which must be 2^53 or more.
fn nearest_round_integer(value: f64, radix: u32) -> BigUint {
    const FRACTION_BITS: u64 = 52;
    let bits = value.to_bits();
    let fraction = bits & ((1 << FRACTION_BITS) - 1);
    let exponent = (bits >> FRACTION_BITS) - 1023 - FRACTION_BITS;
    let exact = BigUint::from(fraction | (1 << FRACTION_BITS)) << exponent;
    // A quarter of the distance to the next larger Number. All distances are
    // counted four times below, so that the ones around 2^53 are integers.
    let to_larger = BigUint::from(2u32) << exponent;
    // The Numbers below a power of two lie twice as close.
    let to_smaller = if fraction == 0 {
        BigUint::from(1u32) << exponent
    } else {
        to_larger.clone()
    };
    let is_read_as_value = |integer: &BigUint| {
        let (distance, limit) = if *integer < exact {
            (&exact - integer, &to_smaller)
        } else {
            (integer - &exact, &to_larger)
        };
        let distance: BigUint = distance << 2u32;
        // Halfway between two Numbers the one with the even fraction is taken.
        distance < *limit || (distance == *limit && fraction & 1 == 0)
    };
    let mut result = exact.clone();
    let mut unit = BigUint::from(1u32);
    loop {
        unit *= radix;
        let remainder = &exact % &unit;
        let below = &exact - &remainder;
        let rounded = if &remainder + &remainder > unit {
            below + &unit
        } else {
            below
        };
        if !is_read_as_value(&rounded) {
            return result;
        }
        result = rounded;
    }
}

#[cfg(test)]
mod test {
    use super::f64_to_string_with_radix;

    #[test]
    fn large_integers_keep_the_digits_they_have() {
        let cases = [
            ((1u64 << 53) as f64, 36, "2gosa7pa2gw"),
            ((1u64 << 53) as f64, 7, "5350140446150306054"),
            (((1u64 << 53) + 2) as f64, 16, "20000000000002"),
            (
                (1u64 << 60) as f64,
                2,
                "1000000000000000000000000000000000000000000000000000000000000",
            ),
            (1e21, 16, "3635c9adc5dea00000"),
            (1e21, 10, "1000000000000000000000"),
            (1.5e300, 10, &format!("15{}", "0".repeat(299))),
            (-255.5, 16, "-ff.8"),
            (0.0, 2, "0"),
        ];
        for (value, radix, expected) in cases {
            assert_eq!(
                f64_to_string_with_radix(value, radix),
                expected,
                "{value} with radix {radix}"
            );
        }
    }

    #[test]
    fn large_integers_are_read_back_as_themselves() {
        let mut value = (1u64 << 53) as f64;
        while value.is_finite() {
            for radix in 2..=36 {
                let digits = f64_to_string_with_radix(value, radix);
                let integer = num_bigint::BigUint::parse_bytes(digits.as_bytes(), radix).unwrap();
                assert_eq!(
                    integer.to_string().parse::<f64>().unwrap(),
                    value,
                    "{digits} with radix {radix}"
                );
            }
            value = (value * 1234567.891).next_up();
        }
    }
}
