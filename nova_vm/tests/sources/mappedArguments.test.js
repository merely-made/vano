// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Outside of strict mode, the array index properties of a function's arguments
// object share their values with the function's parameters.
// https://tc39.es/ecma262/#sec-arguments-exotic-objects

function show(value) {
  if (Array.isArray(value)) {
    return `[${value.map(show).join(", ")}]`;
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

function describe(object, key) {
  const descriptor = Object.getOwnPropertyDescriptor(object, key);
  if (descriptor === undefined) {
    return "none";
  }
  const { value, writable, enumerable, configurable } = descriptor;
  const flags = (writable ? "w" : "") + (enumerable ? "e" : "") + (configurable ? "c" : "");
  return "value" in descriptor ? `${show(value)} ${flags}` : `accessor ${flags}`;
}

// Reads and writes, in both directions

assertEq((function (a) { a = 2; return arguments[0]; })(1), 2, "parameter to property");
assertEq((function (a) { arguments[0] = 2; return a; })(1), 2, "property to parameter");
assertEq((function (a) { arguments["0"] = 2; return a; })(1), 2, "string key");
assertEq((function (a) { a++; arguments[0]++; return [a, arguments[0]]; })(1), [3, 3], "updates");
assertEq(
  (function (a, b, c) { [a, b, c] = [c, a, b]; return [...arguments]; })(1, 2, 3),
  [3, 1, 2],
  "several parameters",
);
assertEq(
  (function (a) { arguments[0] = { a: 1 }; a.a = 2; return arguments[0].a; })(1),
  2,
  "objects",
);
assertEq((function (a) { var a; return [a, arguments[0]]; })(1), [1, 1], "var without a value");
assertEq((function (a) { var a = 2; return arguments[0]; })(1), 2, "var with a value");
assertEq(
  (function (a) { function a() {} return arguments[0] === a && typeof a; })(1),
  "function",
  "function with the name of a parameter",
);
assertEq((function (a) { for (a of [1, 2, 3]); return arguments[0]; })(0), 3, "for-of head");
assertEq((function (a) { ({ a } = { a: 5 }); return arguments[0]; })(0), 5, "destructuring");
assertEq((function (a) { { let a = 5; a = 6; } return arguments[0]; })(0), 0, "shadowing let");
assertEq((function (a) { a = 2; arguments = 3; return [a, arguments]; })(1), [2, 3], "assigned");

// Arguments without a parameter, and parameters without an argument

assertEq(
  (function (a, b) { arguments[1] = 2; return [b, arguments[1], arguments.length]; })(1),
  [undefined, 2, 1],
  "property without an argument",
);
assertEq(
  (function (a, b) { b = 2; return [arguments[1], 1 in arguments]; })(1),
  [undefined, false],
  "parameter without an argument",
);
assertEq(
  (function (a) { arguments[1] = 5; a = 6; return [...arguments]; })(1, 2),
  [6, 5],
  "argument without a parameter",
);
assertEq((function () { arguments[0] = 5; return arguments[0]; })(1), 5, "no parameters");
assertEq((function (a) { a = 5; return arguments.length; })(), 0, "no arguments");

// Parameters with the same name: only the last one is mapped

assertEq((function (a, a) { a = 5; return [...arguments]; })(1, 2), [1, 5], "same name");
assertEq((function (a, a) { arguments[0] = 5; return a; })(1, 2), 2, "same name, first");
assertEq((function (a, a) { arguments[1] = 5; return a; })(1, 2), 5, "same name, last");
assertEq(
  (function (a, a) { const before = a; a = 5; return [before, arguments[0]]; })(1),
  [undefined, 1],
  "same name, one argument",
);
assertEq((function (a, b, a) { a = 5; b = 6; return [...arguments]; })(1, 2, 3), [1, 6, 5], "a b a");

// Closures and eval

assertEq(
  (function (a) { (() => { arguments[0] = 2; })(); return a; })(1),
  2,
  "arguments of the function around an arrow function",
);
assertEq(
  (function (a) { const set = (value) => { a = value; }; set(2); return arguments[0]; })(1),
  2,
  "parameter in a closure",
);
{
  const { args, get, set } = (function (a) {
    return { args: arguments, get: () => a, set: (value) => { a = value; } };
  })(1);
  set(2);
  assertEq(args[0], 2, "parameter after the call");
  args[0] = 3;
  assertEq(get(), 3, "property after the call");
}
assertEq((function (a) { eval("a = 2"); return arguments[0]; })(1), 2, "eval");
assertEq((function (a) { eval("var a = 2"); return arguments[0]; })(1), 2, "eval with var");
assertEq((function (a) { eval("arguments[0] = 2"); return a; })(1), 2, "arguments in eval");
assertEq(
  (function (a) { return (function (b) { b[0] = 2; return a; })(arguments); })(1),
  2,
  "given to another function",
);
assertEq(new Function("a", "arguments[0] = 2; return a;")(1), 2, "Function constructor");

// Kinds of functions

assertEq({ f(a) { a = 2; return arguments[0]; } }.f(1), 2, "method");
assertEq(new (function (a) { a = 2; this.value = arguments[0]; })(1).value, 2, "constructor");
{
  let result;
  ({ set x(a) { a = 2; result = arguments[0]; } }).x = 1;
  assertEq(result, 2, "setter");
}
assertEq(
  [...(function* (a) { arguments[0] = 2; yield a; a = 3; yield arguments[0]; })(1)],
  [2, 3],
  "generator",
);
{
  let result;
  (async function (a) { arguments[0] = 2; result = a; })(1);
  assertEq(result, 2, "async function");
}
assertEq((function (arguments) { return arguments; })(1), 1, "parameter named arguments");

// Not mapped: strict mode, default values, destructuring, and rest parameters

for (const f of [
  function (a) { "use strict"; a = 2; return arguments; },
  function (a = 0) { a = 2; return arguments; },
  function (a, b = 0) { a = 2; return arguments; },
  function (a, { b } = {}) { a = 2; return arguments; },
  function (a, ...b) { a = 2; return arguments; },
  { f(a, [b] = []) { a = 2; return arguments; } }.f,
  class { static f(a) { a = 2; return arguments; } }.f,
]) {
  const args = f(1);
  assertEq(args[0], 1, `${f}`);
  assertThrows(TypeError, () => args.callee, `callee of ${f}`);
  assertThrows(TypeError, () => { args.callee = 1; }, `setting callee of ${f}`);
  assertEq(describe(args, "callee"), "accessor ", `callee property of ${f}`);
}

// Properties of the object

{
  const f = function (a, b) { return arguments; };
  const args = f(1, 2, 3);
  assertEq(args.callee === f, true, "callee");
  assertEq(describe(args, "length"), "3 wc", "length");
  assertEq(describe(args, 0), "1 wec", "mapped property");
  assertEq(describe(args, 2), "3 wec", "property that is not mapped");
  assertEq(
    (({ value, ...flags }) => [value === f, ...Object.values(flags)])(
      Object.getOwnPropertyDescriptor(args, "callee"),
    ),
    [true, true, false, true],
    "callee property",
  );
  assertEq(args[Symbol.iterator] === Array.prototype.values, true, "iterator");
  assertEq(
    Reflect.ownKeys(args).map(String),
    ["0", "1", "2", "length", "callee", "Symbol(Symbol.iterator)"],
    "keys",
  );
  assertEq(Object.keys(args), ["0", "1", "2"], "enumerable keys");
  assertEq(Object.prototype.toString.call(args), "[object Arguments]", "tag");
  assertEq(String(args), "[object Arguments]", "string");
  assertEq(typeof args, "object", "typeof");
  assertEq(Object.getPrototypeOf(args) === Object.prototype, true, "prototype");
  args.callee = 1;
  args.length = 2;
  assertEq([args.callee, ...args], [1, 1, 2], "callee and length can be set");
  assertEq(delete args.callee && delete args.length, true, "callee and length can be deleted");
  assertEq(Object.prototype.toString.call(function () { return arguments; }()), "[object Arguments]", "tag without parameters");
}
assertEq(
  (function (n) { return n < 2 ? 1 : n * arguments.callee(n - 1); })(5),
  120,
  "calling callee",
);
assertEq((function () { return arguments.callee; })() instanceof Function, true, "callee only");
assertEq(
  (function (a) { arguments.x = a; arguments[-1] = 4; arguments["00"] = 5; arguments[1.5] = 6; return a; })(1),
  1,
  "keys that are not an index",
);

// Uses of the whole object

assertEq((function (a) { a = 2; return Math.max(...arguments); })(1), 2, "spread");
assertEq((function (a) { a = 2; return Math.max.apply(null, arguments); })(1), 2, "apply");
assertEq((function (a) { a = 2; return Array.from(arguments); })(1), [2], "Array.from");
assertEq((function (a) { a = 2; return [].slice.call(arguments); })(1), [2], "slice");
assertEq((function (a) { a = 2; return JSON.stringify(arguments); })(1), '{"0":2}', "JSON");
assertEq((function (a) { a = 2; return Object.entries(arguments); })(1), [["0", 2]], "entries");
assertEq((function (a) { a = 2; return Object.assign({}, arguments)[0]; })(1), 2, "assign");
assertEq((function (a) { a = 2; return { ...arguments }[0]; })(1), 2, "object spread");
assertEq(
  (function (a, b) { const seen = []; for (const x of arguments) { b = 5; seen.push(x); } return seen; })(1, 2),
  [1, 5],
  "for-of",
);
assertEq((function (a, b, c) { [].reverse.call(arguments); return [a, b, c]; })(1, 2, 3), [3, 2, 1], "reverse");
assertEq((function (a, b) { [].shift.call(arguments); return [a, b, arguments.length]; })(1, 2), [2, 2, 1], "shift");

// Deleting a property ends the mapping

assertEq(
  (function (a) { delete arguments[0]; const gone = arguments[0]; a = 2; arguments[0] = 3; return [gone, a, arguments[0]]; })(1),
  [undefined, 2, 3],
  "delete",
);
assertEq(
  (function (a) { delete arguments[0]; a = 2; return 0 in arguments; })(1),
  false,
  "a deleted property stays away",
);

// Redefining a property

assertEq(
  (function (a) { Object.defineProperty(arguments, 0, { value: 2 }); const now = a; a = 3; return [now, arguments[0]]; })(1),
  [2, 3],
  "new value",
);
assertEq(
  (function (a) { Object.defineProperty(arguments, 0, { enumerable: false }); a = 2; return describe(arguments, 0); })(1),
  "2 wc",
  "enumerable",
);
assertEq(
  (function (a) {
    Object.defineProperty(arguments, 0, { configurable: false });
    a = 2;
    return [describe(arguments, 0), delete arguments[0], (a = 3, arguments[0])];
  })(1),
  ["2 we", false, 3],
  "configurable",
);
assertEq(
  (function (a) { a = 2; Object.defineProperty(arguments, 0, { writable: false }); a = 3; return describe(arguments, 0); })(1),
  "2 ec",
  "writable",
);
assertEq(
  (function (a) {
    Object.defineProperty(arguments, 0, { value: 2, writable: false });
    const now = a;
    a = 3;
    arguments[0] = 4;
    return [now, a, arguments[0]];
  })(1),
  [2, 3, 2],
  "new value, then not writable",
);
assertEq(
  (function (a) {
    Object.defineProperty(arguments, 0, { get: () => "get", configurable: true });
    const now = [a, arguments[0]];
    a = 2;
    Object.defineProperty(arguments, 0, { value: 3 });
    return [...now, a, arguments[0]];
  })(1),
  [1, "get", 2, 3],
  "accessor",
);
assertEq(
  (function (a) {
    Object.defineProperty(arguments, 0, { configurable: false });
    a = 2;
    try {
      Object.defineProperty(arguments, 0, { get() {} });
    } catch (error) {
      a = 3;
      return [error instanceof TypeError, arguments[0]];
    }
  })(1),
  [true, 3],
  "a definition that fails keeps the mapping",
);
assertEq(
  (function (a) { a = 2; Object.freeze(arguments); a = 3; arguments[0] = 4; return [a, describe(arguments, 0)]; })(1),
  [3, "2 e"],
  "freeze",
);
assertEq(
  (function (a) { Object.seal(arguments); a = 2; return describe(arguments, 0); })(1),
  "2 we",
  "seal",
);
assertEq(
  (function (a) { Object.preventExtensions(arguments); a = 2; arguments[1] = 3; return [...arguments, arguments[1]]; })(1),
  [2, undefined],
  "preventExtensions",
);

// Other receivers

assertEq(
  (function (a) { const o = Object.create(arguments); a = 2; const now = o[0]; o[0] = 3; return [now, a, o[0], arguments[0]]; })(1),
  [2, 2, 3, 2],
  "prototype",
);
assertEq(
  (function (a) { a = 2; const o = {}; return [Reflect.get(arguments, 0, o), Reflect.set(arguments, 0, 3, o), a, o[0]]; })(1),
  [2, true, 2, 3],
  "Reflect",
);
assertEq(
  (function (a) { const p = new Proxy(arguments, {}); p[0] = 2; a++; return [a, p[0]]; })(1),
  [3, 3],
  "proxy",
);

// Objects of the same shape

{
  const read = (object, key) => object[key];
  const write = (object, key, value) => { object[key] = value; };
  const strict = function (a, b) { "use strict"; a = 10; b = 20; return arguments; };
  const sloppy = function (a, b) { a = 10; b = 20; return arguments; };
  for (let i = 0; i < 4; i++) {
    for (const [f, expected] of [[strict, [1, 2]], [sloppy, [10, 20]]]) {
      const args = f(1, 2);
      assertEq([read(args, 0), read(args, "1")], expected, `${f}`);
      write(args, 0, 5);
      assertEq([read(args, 0), read(args, "1")], [5, expected[1]], `${f} after a write`);
      assertEq([Reflect.get(args, "0"), Reflect.get(args, 1)], [5, expected[1]], `Reflect ${f}`);
    }
  }
}

// The object keeps the parameters alive, and moves with them

{
  const make = (text) => (function (parameter, a) {
    return { args: arguments, get: () => [parameter, a], set: (x) => { parameter = x; } };
  })(text + " long enough for the heap", [text]);
  const kept = [];
  for (let i = 0; i < 40000; i++) {
    const made = make(`call ${i}`);
    if (i % 4000 === 0) {
      kept.push([i, made]);
    }
  }
  for (const [i, { args, get, set }] of kept) {
    assertEq(args[0], `call ${i} long enough for the heap`, "text after a collection");
    assertEq(args[1] === get()[1] && args[1][0], `call ${i}`, "object after a collection");
    set(`changed ${i}, and long enough too`);
    assertEq(args[0], `changed ${i}, and long enough too`, "parameter after a collection");
    args[1] = i;
    assertEq(get()[1], i, "property after a collection");
  }
  const keys = new WeakMap(kept.map(([i, { args }]) => [args, i]));
  assertEq(kept.map(([, { args }]) => keys.get(args)), kept.map(([i]) => i), "as a weak key");
}
