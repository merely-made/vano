// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Numbers keep the sign of zero, and results that are Numbers don't get lost
// because a step on the way to them is too large or too small.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    const text = (value) => (Object.is(value, -0) ? "-0" : String(value));
    throw new Error(`${what}: expected ${text(expected)}, got ${text(actual)}`);
  }
};

const products = [
  [0, -1, -0],
  [-1, 0, -0],
  [0, 1, 0],
  [0, 0, 0],
  [-0, 5, -0],
  [-0, -5, 0],
  [false, -1, -0],
  [null, -5, -0],
  ["0", "-3", -0],
  [2 ** 52, 3, 13510798882111488],
  [2 ** 33, -(2 ** 33), -73786976294838206464],
];
for (const [left, right, product] of products) {
  equal(`${String(left)} * ${String(right)}`, left * right, product);
  let value = left;
  value *= right;
  equal(`${String(left)} *= ${String(right)}`, value, product);
}
equal("1 / (0 * -1)", 1 / (0 * -1), -Infinity);
equal("-5 % 5", -5 % 5, -0);
equal("0 / -5", 0 / -5, -0);
equal("-0 + 0", -0 + 0, 0);
equal("-0 - 0", -0 - 0, -0);

const lengths = [
  [[], 0],
  [[-0], 0],
  [[-3], 3],
  [[3, 4], 5],
  [[1e300], 1e300],
  [[3e200, 4e200], 5e200],
  [[3e-200, 4e-200], 5e-200],
  [[5e-324], 5e-324],
  [[NaN, Infinity], Infinity],
  [[-Infinity, NaN], Infinity],
  [[NaN, 1], NaN],
  [[0.1, 0.2, 0.3], 0.37416573867739417],
];
for (const [numbers, length] of lengths) {
  // The last digit is up to the implementation.
  const actual = Math.hypot(...numbers);
  const isClose = Math.abs(actual / length - 1) < 1e-15;
  equal(`Math.hypot(${numbers})`, isClose ? length : actual, length);
}
{
  const read = [];
  const number = (value) => ({ valueOf: () => (read.push(value), value) });
  equal("hypot reads all", Math.hypot(number(Infinity), number(NaN), number(2)), Infinity);
  equal("hypot order", read.join(), "Infinity,NaN,2");
}
