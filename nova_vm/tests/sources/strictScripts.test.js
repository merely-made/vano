// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Code that is strict because the code around it is strict is still a script:
// what holds for modules only doesn't hold for it.

"use strict";

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${what}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
};
const direct = (source) => eval(source);
const gives = (source, expected) => equal(source, direct(source), expected);
const refused = (source, errorType = SyntaxError) => {
  let value;
  try {
    value = direct(source);
  } catch (error) {
    if (error instanceof errorType) return;
    throw new Error(
      `${source}: expected ${errorType.name}, got ${String(error)}`,
    );
  }
  throw new Error(
    `${source}: expected ${errorType.name}, got ${String(value)}`,
  );
};

// `await` is a name in scripts.
gives("var await = 1; await", 1);
gives("let await = 2; await + 1", 3);
gives("await: 5", 5);
gives("(function await() { return typeof await; })()", "function");
gives("class await {} typeof await", "function");
refused("await 1");
refused("for await (const x of []) {}");
refused("async () => { var await; }");
refused("class C { static { var await; } }");

// Comments that look like HTML.
gives("<!-- x\n7", 7);
gives("1\n--> y", 1);
gives("1 <!-- z", 1);
gives("/*\n*/--> q\n3", 3);

// Functions at the top of a script can be declared again.
gives("function f() { return 1; } function f() { return 2; } f()", 2);
refused("{ function f() {} function f() {} }");
refused("let f; function f() {}");

// Nothing of a module can be used.
refused("import.meta");
refused("import 'x'");
refused("export default 1");
refused("export {}");

// The rules of strict mode hold.
refused("with ({}) 1");
refused("010");
refused("'\\01'");
refused("var let = 1");
refused("var yield = 1");
refused("var static = 1");
refused("eval = 1");
refused("arguments = 1");
refused("var x; delete x");
refused("(function (a, a) {})");
refused("if (true) function f() {}");
refused("label: function f() {}");
refused("undeclared = 1", ReferenceError);
gives("(function () { return this; })()", undefined);
gives("var hidden = 1; hidden", 1);
equal("variables of strict code", typeof hidden, "undefined");

// The value of the text is not changed by its strictness.
gives("", undefined);
gives("var a = 1", undefined);
gives("if (false) 1", undefined);
gives("'a'", "a");
gives("'a'; 'b'", "b");
gives("'a'; var b = 1", "a");
gives("'use strict'; var b = 1", "use strict");
gives("1; var b = 1", 1);
gives("String(function  f( a )  { })", "function  f( a )  { }");
