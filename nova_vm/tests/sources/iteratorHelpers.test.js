// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Iterator helpers keep their iterators, functions, and values between two
// calls. Each step of the iterators and functions below allocates enough for
// the garbage collector to run in the middle of it.
// https://tc39.es/ecma262/#sec-iterator-helper-objects

function show(value) {
  if (Array.isArray(value)) {
    return `[${value.map(show).join(", ")}]`;
  }
  if (value instanceof Named) {
    return value.name;
  }
  if (typeof value === "object" && value !== null) {
    return `{${Object.keys(value).map((key) => `${key}: ${show(value[key])}`).join(", ")}}`;
  }
  return typeof value === "string" ? `"${value}"` : String(value);
}

function assertEq(actual, expected, message) {
  if (show(actual) !== show(expected)) {
    throw new Error(`${message}: expected ${show(expected)}, got ${show(actual)}`);
  }
}

function assertThrows(constructor, callback, message) {
  try {
    callback();
  } catch (error) {
    if (error instanceof constructor) {
      return;
    }
    throw new Error(`${message}: threw ${error}`);
  }
  throw new Error(`${message}: did not throw`);
}

class Named {
  constructor(name) {
    this.name = name;
  }
}

function collect() {
  new ArrayBuffer(4_000_000);
}

let log = [];

function takeLog() {
  const taken = log.join(" ");
  log = [];
  return taken;
}

// Returns an iterator that yields one object for each letter.
function letters(name, text, { onReturn } = {}) {
  let i = 0;
  return {
    __proto__: Iterator.prototype,
    next() {
      collect();
      log.push(`${name}.next`);
      if (i === text.length) {
        return { value: undefined, done: true };
      }
      return { value: new Named(text[i++]), done: false };
    },
    return() {
      collect();
      log.push(`${name}.return`);
      onReturn?.();
      return {};
    },
  };
}

function steps(iterator, count) {
  const results = [];
  for (let i = 0; i < count; i++) {
    const { value, done } = iterator.next();
    collect();
    results.push(done ? `done ${show(value)}` : value);
  }
  return results;
}

class Failure extends Error {}

function fail() {
  collect();
  throw new Failure("on purpose");
}

// Values

{
  const helper = letters("a", "xyz").map((value, i) => {
    collect();
    return [value, i];
  });
  assertEq(show(steps(helper, 5)), '[[x, 0], [y, 1], [z, 2], "done undefined", "done undefined"]', "map");
  assertEq(takeLog(), "a.next a.next a.next a.next", "map asks for one value at a time");
}

{
  const helper = letters("a", "vwxyz").filter((value, i) => {
    collect();
    return i % 2;
  });
  assertEq(show(steps(helper, 3)), '[w, y, "done undefined"]', "filter");
  assertEq(takeLog(), "a.next a.next a.next a.next a.next a.next", "filter asks until a value fits");
}

{
  const helper = letters("a", "wxyz").take(2);
  assertEq(show(steps(helper, 4)), '[w, x, "done undefined", "done undefined"]', "take");
  assertEq(takeLog(), "a.next a.next a.return", "take closes the iterator at the limit");
  assertEq(show(steps(letters("a", "yz").take(Infinity), 3)), '[y, z, "done undefined"]', "take everything");
  assertEq(show(steps(letters("a", "yz").take(0.9), 1)), '["done undefined"]', "take rounds down");
  takeLog();
}

{
  const helper = letters("a", "wxyz").drop(2);
  assertEq(show(steps(helper, 3)), '[y, z, "done undefined"]', "drop");
  assertEq(takeLog(), "a.next a.next a.next a.next a.next", "drop asks for the values it leaves out");
  assertEq(show(steps(letters("a", "yz").drop(Infinity), 2)), '["done undefined", "done undefined"]', "drop everything");
  takeLog();
}

{
  const helper = letters("a", "xy").flatMap(({ name }, i) => {
    collect();
    return letters(name, name.repeat(i + 1));
  });
  assertEq(show(steps(helper, 4)), '[x, y, y, "done undefined"]', "flatMap");
  assertEq(
    takeLog(),
    "a.next x.next x.next a.next y.next y.next y.next a.next",
    "flatMap goes through the inner iterators one after the other",
  );
  assertThrows(TypeError, () => [1].values().flatMap(() => "string").next(), "flatMap to a string");
}

{
  const helper = letters("a", "vwxyz").chunks(2);
  assertEq(show(steps(helper, 5)), '[[v, w], [x, y], [z], "done undefined", "done undefined"]', "chunks");
  assertEq(show(steps(letters("a", "yz").chunks(2), 2)), '[[y, z], "done undefined"]', "even chunks");
  takeLog();
}

{
  const helper = letters("a", "wxyz").windows(3);
  assertEq(show(steps(helper, 3)), '[[w, x, y], [x, y, z], "done undefined"]', "windows");
  assertEq(show(steps(letters("a", "yz").windows(3), 1)), '["done undefined"]', "windows only yields full ones");
  assertEq(
    show(steps(letters("a", "yz").windows(3, "allow-partial"), 2)),
    '[[y, z], "done undefined"]',
    "windows with a partial one",
  );
  assertEq(
    show(steps(letters("a", "xyz").windows(2, "allow-partial"), 3)),
    '[[x, y], [y, z], "done undefined"]',
    "windows has no partial one after full ones",
  );
  takeLog();
}

{
  const helper = Iterator.concat(
    { [Symbol.iterator]: () => letters("a", "xy") },
    [new Named("m")],
    { [Symbol.iterator]: () => letters("b", "z") },
  );
  assertEq(show(steps(helper, 5)), '[x, y, m, z, "done undefined"]', "concat");
  assertEq(takeLog(), "a.next a.next a.next b.next b.next", "concat goes through one after the other");
  assertThrows(TypeError, () => Iterator.concat([], "string"), "concat of a string");
}

{
  const zip = (options) => Iterator.zip([letters("a", "wxy"), letters("b", "z")], options);
  assertEq(show(steps(zip(), 2)), '[[w, z], "done undefined"]', "zip");
  assertEq(takeLog(), "a.next b.next a.next b.next a.return", "zip closes the longer iterator");
  assertEq(
    show(steps(zip({ mode: "longest" }), 4)),
    '[[w, z], [x, undefined], [y, undefined], "done undefined"]',
    "zip to the longest",
  );
  takeLog();
  assertEq(
    show(steps(zip({ mode: "longest", padding: [0, new Named("padding")] }), 4)),
    '[[w, z], [x, padding], [y, padding], "done undefined"]',
    "zip with padding",
  );
  takeLog();
  const strict = zip({ mode: "strict" });
  assertEq(show(steps(strict, 1)), "[[w, z]]", "strict zip");
  assertThrows(TypeError, () => strict.next(), "strict zip of different lengths");
  assertEq(takeLog(), "a.next b.next a.next b.next a.return", "strict zip closes what is left");
  assertEq(show(steps(strict, 1)), '["done undefined"]', "strict zip after the error");
}

{
  const symbol = Symbol("s");
  const iterables = { a: letters("a", "wx"), [symbol]: letters("s", "yz"), b: undefined, 1: letters("1", "uv") };
  const helper = Iterator.zipKeyed(iterables);
  const results = steps(helper, 3);
  assertEq(show(results), '[{1: u, a: w}, {1: v, a: x}, "done undefined"]', "zipKeyed");
  assertEq(show([results[0][symbol], results[1][symbol]]), "[y, z]", "zipKeyed with a symbol");
  assertEq(Object.getPrototypeOf(results[0]), null, "zipKeyed results have no prototype");
  takeLog();
}

// Methods that go through the iterator at once

{
  const values = [new Named("a"), new Named("b")];
  assertEq(values.values().includes(values[1]), true, "includes");
  assertEq(values.values().includes(values[0], 1), false, "includes skips values");
  assertEq(letters("a", "xyz").includes(1), false, "includes with other objects");
  assertEq([NaN].values().includes(NaN), true, "includes NaN");
  takeLog();
}

{
  const word = (text) => ({
    toString() {
      collect();
      return text.repeat(20);
    },
  });
  const words = [word("a"), null, undefined, word("b")];
  assertEq(
    words.values().join(word("-")),
    [words[0], "", "", words[3]].join(String(word("-"))),
    "join",
  );
  assertEq([1, 2].values().join(), "1,2", "join with commas");
}

// Closing

{
  const helper = letters("a", "xyz").map((value) => value);
  assertEq(show(helper.return()), "{value: undefined, done: true}", "return before the first value");
  assertEq(takeLog(), "a.return", "return before the first value closes the iterator");
  assertEq(show(helper.next()), "{value: undefined, done: true}", "next after return");
  helper.return();
  assertEq(takeLog(), "", "a second return does nothing");
}

{
  const helper = letters("a", "xy").flatMap(({ name }) => letters(name, "z"));
  helper.next();
  takeLog();
  helper.return();
  assertEq(takeLog(), "x.return a.return", "return closes the inner iterator first");
}

{
  const helper = Iterator.concat(letters("a", "x"), letters("b", "y"));
  helper.next();
  takeLog();
  helper.return();
  assertEq(takeLog(), "a.return", "concat only closes the iterator it has opened");
}

{
  const helper = Iterator.zip([letters("a", "x"), letters("b", "y", { onReturn: fail }), letters("c", "z")]);
  helper.next();
  takeLog();
  assertThrows(Failure, () => helper.return(), "error while closing");
  assertEq(takeLog(), "c.return b.return a.return", "zip closes all iterators from last to first");
}

{
  const helper = letters("a", "xyz").chunks(2);
  helper.next();
  helper.next();
  takeLog();
  helper.return();
  assertEq(takeLog(), "", "nothing is left to close after a partial chunk");
}

// Errors

{
  const helper = letters("a", "xyz").map(fail);
  assertThrows(Failure, () => helper.next(), "error of the function");
  assertEq(takeLog(), "a.next a.return", "an error of the function closes the iterator");
  assertEq(show(helper.next()), "{value: undefined, done: true}", "next after an error");
}

{
  assertThrows(TypeError, () => letters("a", "x").map({}), "map without a function");
  assertThrows(RangeError, () => letters("a", "x").take(-1), "take less than nothing");
  assertThrows(RangeError, () => letters("a", "x").drop(NaN), "drop NaN");
  assertThrows(Failure, () => letters("a", "x").take({ valueOf: fail }), "error of the limit");
  assertThrows(TypeError, () => letters("a", "x").chunks("1"), "chunks with a string");
  assertThrows(RangeError, () => letters("a", "x").windows(0), "windows without elements");
  assertThrows(TypeError, () => letters("a", "x").windows(1, "partial"), "windows with a wrong option");
  assertThrows(TypeError, () => letters("a", "x").includes(1, 1.5), "includes with a fraction");
  assertThrows(Failure, () => letters("a", "x").join({ toString: fail }), "error of the separator");
  assertEq(takeLog(), Array(9).fill("a.return").join(" "), "wrong arguments close the iterator");
}

{
  const next = "not a function";
  const helper = Iterator.prototype.map.call({ next }, (value) => value);
  assertThrows(TypeError, () => helper.next(), "a next method that is not callable throws when it is called");
}

{
  let helper;
  helper = letters("a", "x").map(() => helper.next());
  assertThrows(TypeError, () => helper.next(), "next inside of next");
  helper = letters("a", "x", { onReturn: () => helper.next() }).map((value) => value);
  helper.next();
  assertThrows(TypeError, () => helper.return(), "next inside of return");
  takeLog();
}

// Iterator.from

{
  const inner = { next: () => ({ value: new Named("x"), done: false }), return: () => new Named("y") };
  const wrapper = Iterator.from(inner);
  assertEq(wrapper instanceof Iterator, true, "wrapper");
  assertEq(show([wrapper.next().value, wrapper.return()]), "[x, y]", "wrapper methods");
  assertEq(show(Iterator.from("ab").toArray()), '["a", "b"]', "Iterator.from a string");
  const values = [].values();
  assertEq(Iterator.from(values) === values, true, "Iterator.from an iterator");
  const helper = values.map(() => {});
  assertThrows(TypeError, () => Reflect.getPrototypeOf(wrapper).next.call(helper), "wrapper method on a helper");
  assertThrows(TypeError, () => Reflect.getPrototypeOf(helper).next.call(wrapper), "helper method on a wrapper");
}

// Properties

assertEq(Iterator.prototype.constructor === Iterator, true, "constructor");
assertThrows(TypeError, () => {
  "use strict";
  Iterator.prototype.constructor = 1;
}, "constructor cannot be set on the prototype");
{
  const object = { __proto__: Iterator.prototype };
  object.constructor = 1;
  assertEq(Object.getOwnPropertyDescriptor(object, "constructor").enumerable, true, "constructor of another object");
}
assertEq(
  Object.prototype.toString.call([].values().take(1)),
  "[object Iterator Helper]",
  "string tag",
);
