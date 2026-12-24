// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Syntax that the parser reads but that cannot be evaluated is an error.

const refused = [
  "{ await using x = null; }",
  "function f() { await using x = null; }",
  "async function f() { function g() { await using x = null; } }",
  "async function f(a = () => { await using x = null; }) {}",
  "function f() { for (await using x of []) {} }",
  "class A { async f() {} static { await using x = null; } }",
  "@((x) => x) class A {}",
  "(@((x) => x) class {})",
  "class A { @((x) => x) m() {} }",
  "class A { @((x) => x) f = 1; }",
  "class A { accessor f = 1; }",
  "class A { static accessor f = 1; }",
  "class A { private f = 1; }",
  "class A { readonly f = 1; }",
  "class A { declare f; }",
  "class A { override f = 1; }",
  "class A { f? = 1; }",
  "class A { f! = 1; }",
  "class A { private m() {} }",
  "class A { override m() {} }",
  "class A { m?() {} }",
];
for (const text of refused) {
  for (const parse of [eval, (text) => new Function(text), (text) => new Function(`"use strict"; ${text}`)]) {
    let name = "nothing";
    try { parse(text); } catch (error) { name = error.name; }
    if (name !== "SyntaxError") throw new Error(`${text}: expected a SyntaxError, got ${name}`);
  }
}

// The same words as ordinary names
const using = 1, accessor = 2, readonly = 3;
if (using + accessor + readonly !== 6) throw new Error("names of variables");
class Names {
  using = 1; accessor = 2; private = 3; readonly = 4; declare = 5; override = 6; static static = 7;
  await() { return 8; } public() { return 9; } protected() { return 10; } abstract() { return 11; }
}
const names = new Names();
const sum = names.using + names.accessor + names.private + names.readonly + names.declare +
  names.override + Names.static + names.await() + names.public() + names.protected() + names.abstract();
if (sum !== 66) throw new Error(`names of class members: ${sum}`);
