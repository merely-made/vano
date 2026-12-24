// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// In sloppy mode the head of a for-in loop can give its `var` a first value.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${what}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
};
const refused = (source) => {
  try {
    (0, eval)(source);
  } catch (error) {
    if (error instanceof SyntaxError) return;
    throw new Error(`${source}: expected SyntaxError, got ${String(error)}`);
  }
  throw new Error(`${source}: expected SyntaxError, got no error`);
};

// The loop doesn't run, the variable has the value.
(function () {
  for (var a = (1) in {});
  equal("empty object", a, 1);
  for (var b = (2) in null);
  equal("null", b, 2);
})();

// The value is set once, before the object is read.
(function () {
  const order = [];
  const note = (value) => (order.push(value), value);
  for (var a = (note("first")) in note({ x: a, y: 1 })) order.push(a);
  equal("order", order.length, 4);
  equal("the object sees the variable", order[1].x, "first");
  equal("names", order.slice(2).join(), "x,y");
  equal("last name", a, "y");
})();

// Nameless functions get the name of the variable.
(function () {
  for (var named = (() => {}) in {});
  equal("name", named.name, "named");
})();

// A variable that an inner function uses, one of the global object, and one
// of an object in a with statement.
(function () {
  const read = () => a;
  for (var a = (3) in {});
  equal("inner function", read(), 3);
})();
for (var forInGlobal = (4) in {});
equal("global", globalThis.forInGlobal, 4);
(function () {
  const object = { a: 0 };
  with (object) {
    for (var a = (5) in {});
  }
  equal("with statement", object.a, 5);
  equal("variable of the function", a, undefined);
})();

// Errors and generators.
(function () {
  let caught;
  try {
    for (var a = (null.x) in ((caught = "read"), {}));
  } catch (error) {
    caught = error;
  }
  equal("error", caught instanceof TypeError, true);
})();
(function () {
  const steps = (function* () {
    for (var a = (yield 1) in { b: 0 }) yield a;
    return a;
  })();
  equal("yield", steps.next().value, 1);
  equal("name", steps.next(6).value, "b");
  equal("end", steps.next().value, "b");
})();

// The value of the statement.
equal("value", (0, eval)("7; for (var a = 8 in {});"), undefined);
equal("value of the body", (0, eval)("7; for (var a = 8 in { x: 1 }) a;"), "x");

refused("'use strict'; for (var a = 1 in {});");
refused("for (let a = 1 in {});");
refused("for (const a = 1 in {});");
refused("for (var [a] = [1] in {});");
refused("for (var { a } = {} in {});");
refused("for (var a = 1, b in {});");
refused("for (var a = 1 of []);");
