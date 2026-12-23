// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Comparisons that call functions of the compared objects.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const outcome = (f) => {
  try {
    return String(f());
  } catch (error) {
    return error === thrown ? "thrown" : String(error);
  }
};

const thrown = new Error("thrown");
const thrower = {
  valueOf() {
    throw thrown;
  },
};
const five = { valueOf: () => 5 };
const converted = (value) => ({ [Symbol.toPrimitive]: () => value });

for (const value of [true, false, 1, 1.5, "1", "", 1n, 2n ** 70n, Symbol()]) {
  equal(`${String(value)} == thrower`, outcome(() => value == thrower), "thrown");
  equal(`thrower == ${String(value)}`, outcome(() => thrower == value), "thrown");
  equal(`${String(value)} != thrower`, outcome(() => value != thrower), "thrown");
}
for (const value of [null, undefined, {}, [], thrower]) {
  equal("no conversion", outcome(() => value == thrower), String(value === thrower));
}
for (const [a, b, expected] of [
  [5, five, true],
  [five, "5", true],
  [5n, five, true],
  [five, 5n, true],
  [true, five, false],
  [true, converted(1), true],
  [true, converted("1"), true],
  [true, converted(1n), true],
  [false, converted(""), true],
  [false, converted(null), false],
  [null, converted(null), false],
  ["x", converted("x"), true],
  [Symbol.iterator, converted(Symbol.iterator), true],
  [2n ** 70n, converted(2 ** 70), true],
]) {
  equal(`${String(a)} == object`, a == b, expected);
  equal(`object == ${String(a)}`, b == a, expected);
}

// Both sides of an order comparison are converted, from left to right.
let log = "";
const logged = (name, value) => ({
  valueOf() {
    log += name;
    return value;
  },
});
for (const compare of [(a, b) => a < b, (a, b) => a > b, (a, b) => a <= b, (a, b) => a >= b]) {
  log = "";
  compare(logged("a", 1), logged("b", 2));
  equal("order", log, "ab");
  equal("left throws", outcome(() => compare(thrower, logged("b", 1))), "thrown");
  equal("right throws", outcome(() => compare(1, thrower)), "thrown");
}
equal("texts", converted("10") < converted("9"), true);
equal("text and number", converted("10") < converted(9), false);
