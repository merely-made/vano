// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// The length and the name of functions that `bind` makes.

const check = (what, f, length, name) => {
  const descriptor = Object.getOwnPropertyDescriptor(f, "length");
  const actual = JSON.stringify([
    String(f.length), f.name, Object.getOwnPropertyNames(f),
    descriptor.writable, descriptor.enumerable, descriptor.configurable,
  ]);
  const expected = JSON.stringify([
    String(length), name, ["length", "name"], false, false, true,
  ]);
  if (actual !== expected) {
    throw new Error(`${what}: expected ${expected}, got ${actual}`);
  }
};
const withLength = (value) =>
  Object.defineProperty(function f() {}, "length", { value });

class Base { constructor(a, b, c) {} }
class Derived extends Base { constructor(a, b, c) { super(); } }

check("function", (function f(a, b) {}).bind(null, 1), 1, "bound f");
check("more arguments than parameters", (function f(a) {}).bind(null, 1, 2), 0, "bound f");
check("bound twice", (function f(a, b) {}).bind(null).bind(null, 1), 1, "bound bound f");

// These don't have %Function.prototype% as their prototype.
check("async function", (async function f(a, b) {}).bind(null, 1), 1, "bound f");
check("generator", (function* f(a, b) {}).bind(null, 1), 1, "bound f");
check("async generator", (async function* f(a, b) {}).bind(null, 1), 1, "bound f");
check("derived class", Derived.bind(null, 1), 2, "bound Derived");
check(
  "other prototype",
  Function.prototype.bind.call(Object.setPrototypeOf(function f(a, b) {}, {}), null),
  2,
  "bound f",
);

// Lengths that a function cannot have by itself.
check("300", withLength(300).bind(null, 1), 299, "bound f");
check("2 ** 31 + 0.7", withLength(2 ** 31 + 0.7).bind(null, 1), 2147483647, "bound f");
check("1e300", withLength(1e300).bind(null, 1), 1e300, "bound f");
check("Infinity", withLength(Infinity).bind(null, 1), Infinity, "bound f");
check("-Infinity", withLength(-Infinity).bind(null, 1), 0, "bound f");
check("-5.5", withLength(-5.5).bind(null, 1), 0, "bound f");
check("2.9", withLength(2.9).bind(null), 2, "bound f");
check("NaN", withLength(NaN).bind(null), 0, "bound f");
check("a string", withLength("5").bind(null), 0, "bound f");

// Getters
const steps = [];
const observed = Object.defineProperties(function f() {}, {
  length: { get() { steps.push("length"); return 7; } },
  name: { get() { steps.push("name"); return "read"; } },
});
check("getters", observed.bind(null, 1, 2), 5, "bound read");
if (steps.join() !== "length,name") throw new Error(`steps: ${steps}`);
const unnamed = Object.defineProperty(function f() {}, "name", { value: 5 });
check("a name that is no string", unnamed.bind(null), 0, "bound ");
