// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Annex B.3.2: outside of strict mode a function that is declared in a block
// also gets a var binding, which receives the function when its declaration is
// evaluated. B.3.3 lets a branch of an if statement declare a function, and
// B.3.4 lets eval code reuse the name of a catch parameter around it.

function assertEquals(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(
      `${message}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
}

// Each body returns the expected value, both as a function of its own and as
// eval code in a function.
const functionBodies = [
  // The declaration gives the variable its value.
  ["{ function f() { return 1 } } return f()", 1],
  ["{ { { function f() { return 1 } } } } return f()", 1],
  ["return typeof f; { function f() {} }", "undefined"],
  [
    "var r = [typeof f]; { r.push(typeof f); function f() {} } r.push(typeof f); return r.join()",
    "undefined,function,function",
  ],
  [
    "var r = []; for (var i = 0; i < 2; i++) { r.push(typeof f); { function f() {} } } return r.join()",
    "undefined,function",
  ],
  ["l: { break l; function f() {} } return typeof f", "undefined"],
  ["{ return f(); function f() { return 1 } }", 1],
  ["var g = () => f(); { function f() { return 1 } } return g()", 1],
  ["{ function f() { return 1 } } return (() => f())()", 1],
  ["{ function f() { return 1 } var x = f } return x()", 1],

  // The block keeps a binding of its own.
  ["{ f = 5; function f() {} } return f", 5],
  ["{ function f() { return 1 } f = 5 } return f()", 1],
  ["{ function f() { return f } f = 5 } return f()", 5],
  [
    "{ function f() { return 1 } var set = (v) => { f = v }, get = () => f } f = 7; set(8); return f + get()",
    15,
  ],

  // More than one declaration.
  ["{ function f() { return 1 } } { function f() { return 2 } } return f()", 2],
  ["{ function f() { return 1 } function f() { return 2 } } return f()", 2],
  ["{ function f() {} f = 5; function f() {} } return f", 5],
  ["{ function f() { return 1 } } function f() { return 2 } return f()", 1],
  ["return f(); { function f() { return 1 } } function f() { return 2 }", 2],
  ["{ function f() { return 1 } } var f; return f()", 1],
  ["var f = 5; { function f() { return 1 } } return f()", 1],
  ["var f; { function f() { return 1 } } f = 5; return f", 5],
  ["{ function f() { return g() } function g() { return 1 } } return f()", 1],

  // An inner var declaration would be a syntax error here, so there is none.
  ["{ function f() { return 1 } { function f() { return 2 } } } return f()", 1],
  ["{ { function f() { return 2 } } function f() { return 1 } } return f()", 1],
  ["let f = 5; { function f() {} } return f", 5],
  ["const f = 5; { { function f() {} } } return f", 5],
  ["{ let f = 5; { function f() {} } } return typeof f", "undefined"],
  ["{ let f = 5; { function f() { return 1 } var r = f() } } return r", 1],
  ["{ let f = 5; { function f() {} } return f }", 5],
  ["{ class f {} { function f() {} } } return typeof f", "undefined"],
  ["{ function* f() {} { function f() {} } } return typeof f", "undefined"],
  ["for (let f of [1]) { function f() {} } return typeof f", "undefined"],
  ["for (let f in { a: 1 }) { { function f() {} } } return typeof f", "undefined"],
  [
    "for (let f = 0; f < 1; f++) { { function f() {} } } return typeof f",
    "undefined",
  ],
  ["for (let [f] of [[5]]) { { function f() { return 1 } var r = f() + 1 } } return r", 2],
  ["switch (1) { case 0: let f; case 1: { function f() {} } } return typeof f", "undefined"],
  ["try { throw [5] } catch ([f]) { { function f() {} } } return typeof f", "undefined"],
  ["for (var f of [5]) { function f() { return 1 } } return f()", 1],

  // The parameter of a catch clause is no obstacle if it is a plain name.
  ["try { throw 5 } catch (f) { { function f() { return 1 } } } return f()", 1],
  ["try { throw 5 } catch (f) { { function f() {} } return f }", 5],
  ["try { throw 5 } catch { function f() { return 1 } } return f()", 1],
  ["try { function f() { return 1 } } finally {} return f()", 1],
  ["try {} finally { function f() { return 1 } } return f()", 1],

  // Case blocks, labels, and with.
  ["switch (1) { case 1: function f() { return 1 } } return f()", 1],
  ["switch (1) { default: function f() { return 1 } } return f()", 1],
  ["switch (2) { case 1: function f() {} } return typeof f", "undefined"],
  ["switch (2) { case 1: function f() {} case 2: return typeof f }", "function"],
  ["{ l: function f() { return 1 } } return f()", 1],
  ["{ l: m: function f() { return 1 } } return f()", 1],
  ["with ({ f: 5 }) { function f() { return 1 } } return f()", 1],
  ["var o = {}; with (o) { function f() {} } return 'f' in o", false],

  // Branches of an if statement.
  ["if (1) function f() { return 1 } return f()", 1],
  ["if (0) function f() {} return typeof f", "undefined"],
  ["if (0) ; else function f() { return 1 } return f()", 1],
  [
    "if (0) function f() { return 1 } else function f() { return 2 } return f()",
    2,
  ],
  ["if (1) function f() { return typeof f } return f()", "function"],
  ["let f = 5; if (1) function f() {} return f", 5],
  ["{ let f = 5; if (1) function f() {} return f }", 5],

  // Only plain functions are part of this.
  ["{ async function f() {} } return typeof f", "undefined"],
  ["{ function* f() {} } return typeof f", "undefined"],
  ["{ async function* f() {} } return typeof f", "undefined"],
  ["{ class f {} } return typeof f", "undefined"],
  ["'use strict'; { function f() {} } return typeof f", "undefined"],

  // A function that is only used in its block.
  ["{ function f() { return 1 } return f() }", 1],
  ["{ let r = f(1); function f(n) { return n ? f(n - 1) : 5 } return r }", 5],
  ["for (var r = 0, i = 0; i < 3; i++) { function f() { return i } r += f() } return r", 3],
];
for (const [body, expected] of functionBodies) {
  assertEquals(new Function(body)(), expected, body);
}
for (const [body, expected] of functionBodies) {
  const source = `(function () { ${body} })()`;
  assertEquals((0, eval)(source), expected, source);
}

// Parameters stay as they are.
assertEquals(new Function("f", "{ function f() {} } return f")(5), 5, "parameter");
assertEquals(
  new Function("f = 5", "{ function f() {} } return f")(),
  5,
  "parameter with a default value",
);
assertEquals(
  new Function("{ f }", "{ function f() { return 1 } var r = f() } return r + f")({ f: 5 }),
  6,
  "destructured parameter",
);
assertEquals(
  new Function("x = 5", "{ function f() { return x } } return f()")(),
  5,
  "next to a parameter with a default value",
);
assertEquals(
  new Function("x = () => typeof f", "{ function f() {} } return x()")(),
  "undefined",
  "a default value does not see the variable",
);

// The name "arguments".
assertEquals(
  new Function("{ function arguments() {} } return typeof arguments")(),
  "function",
  "a function named arguments",
);
assertEquals(
  new Function("var r = arguments.length; { function arguments() {} } return r")(1, 2),
  2,
  "arguments before the block",
);

// Methods of a class are strict mode code, methods of an object are not.
assertEquals(
  new (class {
    m() {
      {
        function f() {}
      }
      return typeof f;
    }
  })().m(),
  "undefined",
  "class method",
);
assertEquals(
  {
    m() {
      {
        function f() {}
      }
      return typeof f;
    },
  }.m(),
  "function",
  "object method",
);
assertEquals(
  [
    ...(function* () {
      {
        yield typeof f;
        function f() {}
      }
      yield typeof f;
    })(),
  ].join(),
  "function,function",
  "generator",
);

// Scripts make a property of the global object.
{
  function globalFunction() {
    return 1;
  }
}
assertEquals(globalThis.globalFunction(), 1, "global object");
assertEquals(
  Object.getOwnPropertyDescriptor(globalThis, "globalFunction").configurable,
  false,
  "a script's variable cannot be deleted",
);
assertEquals(typeof laterFunction, "undefined", "before the block");
assertEquals("laterFunction" in globalThis, true, "variable exists");
{
  function laterFunction() {}
}
assertEquals(typeof laterFunction, "function", "after the block");
if (true) function branchFunction() {}
assertEquals(typeof globalThis.branchFunction, "function", "if statement");
let lexical = 5;
{
  function lexical() {}
}
assertEquals(lexical, 5, "global lexical declaration");
assertEquals("lexical" in globalThis, false, "no property either");

// Eval code.
(0, eval)("{ function indirect() { return 1 } }");
assertEquals(globalThis.indirect(), 1, "indirect eval");
assertEquals(delete globalThis.indirect, true, "eval's variable can be deleted");
(0, eval)("{ function lexical() {} }");
assertEquals(lexical, 5, "eval next to a global lexical declaration");
assertEquals(eval("1; if (true) function completion() {}"), undefined, "if value");
assertEquals(
  (function () {
    eval("{ function f() { return 1 } }");
    return f() + typeof globalThis.f;
  })(),
  "1undefined",
  "direct eval",
);
assertEquals(
  (function () {
    "use strict";
    eval("{ function f() {} }");
    return typeof f;
  })(),
  "undefined",
  "strict eval",
);
assertEquals(
  (function () {
    let f = 5;
    eval("{ function f() {} }");
    return f;
  })(),
  5,
  "direct eval next to a lexical declaration",
);
assertEquals(
  (function (f) {
    eval("{ function f() { return 1 } }");
    return f();
  })(5),
  1,
  "direct eval sets a parameter",
);
assertEquals(
  (function () {
    try {
      throw 5;
    } catch (f) {
      eval("{ function f() {} }");
      return f;
    }
  })(),
  5,
  "direct eval in a catch clause",
);

// B.3.4
for (const source of [
  "var e = 6",
  "for (var e = 6; false; ) ;",
  "for (var e of [6]) ;",
  "for (var e in { 6: 1 }) ;",
]) {
  const inner = (0, eval)(
    `(function () { try { throw 5 } catch (e) { eval(${JSON.stringify(source)}); return e } })()`,
  );
  assertEquals(Number(inner), 6, `the parameter after ${source}`);
  const outer = (0, eval)(
    `(function () { try { throw 5 } catch (e) { eval(${JSON.stringify(source)}) } return typeof e })()`,
  );
  assertEquals(outer, "undefined", `the variable after ${source}`);
}
for (const source of ["function e() {}", "async function e() {}", "function* e() {}"]) {
  const both = (0, eval)(
    `(function () { try { throw 5 } catch (e) { eval(${JSON.stringify(source)}); var r = e } return r + typeof e })()`,
  );
  assertEquals(both, "5function", source);
}
let conflict;
try {
  (function () {
    try {
      throw 5;
    } catch (e) {
      let f;
      eval("var f");
    }
  })();
} catch (error) {
  conflict = error instanceof SyntaxError;
}
assertEquals(conflict, true, "a lexical declaration in the block of a catch clause");
