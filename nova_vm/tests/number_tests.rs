// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![cfg(feature = "math")]

use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString},
    engine::Bindable,
};

fn assert_values(cases: &[(&str, &str)]) {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        for (expression, expected) in cases {
            let source = format!("(x => Object.is(x, -0) ? '-0' : String(x))({expression})");
            let source = JsString::from_string(agent, source, gc.nogc()).unbind();
            let value = agent
                .run_script(source, gc.reborrow())
                .expect("script should complete");
            let value = JsString::try_from(value).expect("script should return a string");
            assert_eq!(value.to_string_lossy(agent), *expected, "{expression}");
        }
    });
    agent.remove_realm(realm);
}

#[test]
fn a_negative_base_takes_any_integral_exponent() {
    assert_values(&[
        ("(-2) ** 2", "4"),
        ("(-1.5) ** 2", "2.25"),
        ("(-2) ** -2", "0.25"),
        ("(-1) ** 2 ** 53", "1"),
        ("(-2) ** 3", "-8"),
        ("(-2) ** 0.5", "NaN"),
        ("Math.pow(-1.5, 2)", "2.25"),
    ]);
}

#[test]
fn a_negative_infinite_exponent_takes_large_bases_to_zero() {
    assert_values(&[
        ("2 ** -Infinity", "0"),
        ("(-2) ** -Infinity", "0"),
        ("Math.pow(1.5, -Infinity)", "0"),
        ("1 ** -Infinity", "NaN"),
        ("0.5 ** -Infinity", "Infinity"),
    ]);
}

#[test]
fn math_round_takes_ties_toward_positive_infinity() {
    assert_values(&[
        ("Math.round(-1.5)", "-1"),
        ("Math.round(-2.5)", "-2"),
        ("Math.round(-1.51)", "-2"),
        ("Math.round(-0.5)", "-0"),
        ("Math.round(0.49999999999999994)", "0"),
        ("Math.round(0.5)", "1"),
        ("Math.round(2.5)", "3"),
        ("Math.round(4503599627370495.5)", "4503599627370496"),
        ("Math.round(-4503599627370495.5)", "-4503599627370495"),
    ]);
}

#[test]
fn number_min_value_is_the_smallest_subnormal() {
    assert_values(&[
        ("Number.MIN_VALUE", "5e-324"),
        ("Number.MIN_VALUE / 2", "0"),
    ]);
}

#[test]
fn to_exponential_keeps_zero_fraction_digits() {
    assert_values(&[
        ("(123.456).toExponential(0)", "1e+2"),
        ("(-0.00456).toExponential(0)", "-5e-3"),
        ("(-0).toExponential(0)", "0e+0"),
        ("(123.456).toExponential(1)", "1.2e+2"),
        ("(123.456).toExponential()", "1.23456e+2"),
        ("(123.456).toExponential(undefined)", "1.23456e+2"),
    ]);
}

#[test]
fn to_exponential_keeps_the_sign() {
    assert_values(&[
        ("(-1).toExponential()", "-1e+0"),
        ("(-0.00456).toExponential()", "-4.56e-3"),
        ("(-123456).toExponential()", "-1.23456e+5"),
        ("(-0).toExponential()", "0e+0"),
    ]);
}

#[test]
fn to_exponential_rounds_ties_away_from_zero() {
    assert_values(&[
        ("(25).toExponential(0)", "3e+1"),
        ("(-25).toExponential(0)", "-3e+1"),
        ("(35).toExponential(0)", "4e+1"),
        ("(12345).toExponential(3)", "1.235e+4"),
        ("(1.25).toExponential(1)", "1.3e+0"),
        ("(0.0009765625).toExponential(8)", "9.76562500e-4"),
        ("(0.0009765625).toExponential(5)", "9.76563e-4"),
        ("(1.005).toExponential(2)", "1.00e+0"),
        ("(245).toExponential(0)", "2e+2"),
        ("(2.5).toExponential(1)", "2.5e+0"),
    ]);
}

#[test]
fn math_pow_reaches_the_subnormal_numbers() {
    assert_values(&[
        ("Math.pow(2, -1074)", "5e-324"),
        ("Math.pow(-2, -1073)", "-1e-323"),
        ("Math.pow(2, -1023) === 2 ** -1023", "true"),
        ("Math.pow(2, -1075)", "0"),
        ("Math.pow(2, -1)", "0.5"),
        ("Math.pow(10, -2)", "0.01"),
        ("Math.pow(0, -1)", "Infinity"),
    ]);
}
