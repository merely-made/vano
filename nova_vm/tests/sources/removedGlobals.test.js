// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

"use strict";

// A script can remove every global name, or put its own object in place of one
// as polyfills do. The engine still needs the objects that were behind them.

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

const { ArrayBuffer, Error, Map, Object, Promise, Reflect, WeakRef } =
  globalThis;

for (const name of Reflect.ownKeys(globalThis)) {
  if (name !== "globalThis") Reflect.deleteProperty(globalThis, name);
}
assert(!("Iterator" in globalThis), "names are gone");
for (let i = 0; i < 3; i++) new ArrayBuffer(4_000_000);

const prototypeOf = Object.getPrototypeOf;
const nameOf = (object) => object.constructor.name;

assert([1, 2].map((x) => x * 2).join() === "2,4", "array methods");
assert(/x(y)/.exec("xy")[1] === "y", "regular expressions");
assert(prototypeOf(new Map()) === Map.prototype, "a new Map");
assert(prototypeOf(new WeakRef({})) === WeakRef.prototype, "a new WeakRef");
assert(prototypeOf(Promise.resolve()) === Promise.prototype, "a promise");

assert(nameOf([].values()) === "Iterator", "Iterator");
assert(nameOf(/x/) === "RegExp", "RegExp");
assert(nameOf(1n) === "BigInt", "BigInt");
assert(nameOf(Promise.withResolvers().resolve) === "Function", "Function");
assert(nameOf(async () => {}) === "AsyncFunction", "AsyncFunction");
assert(nameOf(function* () {}) === "GeneratorFunction", "GeneratorFunction");

const errorOf = (callback) => {
  try {
    callback();
  } catch (error) {
    return nameOf(error);
  }
  return "no error";
};
assert(errorOf(() => null.x) === "TypeError", "TypeError");
assert(errorOf(() => missing) === "ReferenceError", "ReferenceError");
assert(errorOf(() => "a".repeat(-1)) === "RangeError", "RangeError");
