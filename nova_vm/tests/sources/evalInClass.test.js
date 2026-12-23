// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// A direct eval can use `super`, `new.target`, and private names if the code
// that calls it can.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const refused = (what, f) => {
  try {
    f();
  } catch (error) {
    if (error instanceof SyntaxError) return;
    throw new Error(`${what}: expected SyntaxError, got ${String(error)}`);
  }
  throw new Error(`${what}: expected SyntaxError, got no error`);
};
class Base {
  get base() { return "instance"; }
  static base = "static";
}

// super.name
equal("method", new (class extends Base { m() { return eval("super.base"); } })().m(), "instance");
equal("arrow in the text",
  new (class extends Base { m() { return eval("() => super.base"); } })().m()(), "instance");
equal("eval in the text",
  new (class extends Base { m() { return eval("eval('super.base')"); } })().m(), "instance");
equal("static method", (class extends Base { static m() { return eval("super.base"); } }).m(), "static");
equal("object method", ({ __proto__: { base: 1 }, m() { return eval("super.base"); } }).m(), 1);
equal("field", new (class extends Base { f = eval("super.base"); })().f, "instance");
equal("static field", (class extends Base { static f = eval("super.base"); }).f, "static");
equal("computed name in the text", Object.keys(
  new (class extends Base { m() { return eval("({ [super.base]: 1 })"); } })().m()).join(), "instance");
refused("function in the text",
  () => new (class extends Base { m() { return eval("(function () { super.base; })"); } })().m());
refused("function", () => (function () { return eval("super.base"); })());
refused("indirect eval", () => new (class extends Base { m() { return (0, eval)("super.base"); } })().m());
refused("super.name with another error",
  () => new (class extends Base { m() { return eval("super.base; let a; let a;"); } })().m());

// super()
equal("constructor", new (class extends Base {
  constructor() { eval("super()"); this.done = true; }
})().done, true);
equal("arrow in a constructor", new (class extends Base {
  constructor() { (() => eval("(() => super())()"))(); this.done = true; }
})().done, true);
refused("super() in a method", () => new (class extends Base { m() { eval("super()"); } })().m());
refused("super() in a base class", () => new (class { constructor() { eval("super()"); } })());
refused("super() in a field in the text", () => new (class extends Base {
  constructor() { eval("(class { f = super(); })"); }
})());

// new.target
{
  function F() { this.target = eval("new.target"); this.arrow = eval("() => new.target")(); }
  const o = new F();
  equal("new.target", o.target, F);
  equal("new.target in an arrow in the text", o.arrow, F);
  const G = eval("(function () { this.target = new.target; })");
  equal("new.target in a function in the text", new G().target, G);
}
equal("new.target in a field", new (class { f = eval("new.target"); })().f, undefined);
refused("new.target in an indirect eval", () => (function () { return (0, eval)("new.target"); })());

// Private names
class Names {
  #field = 1;
  #method() { return 2; }
  static #static = 3;
  read = eval("this.#field");
  get(text) { return eval(text); }
  static get(text) { return eval(text); }
}
equal("private name in a field", new Names().read, 1);
equal("private field", new Names().get("this.#field"), 1);
equal("private field, written", new Names().get("this.#field = 4; this.#field"), 4);
equal("private method", new Names().get("this.#method()"), 2);
equal("private name in", new Names().get("#field in this && !(#field in {})"), true);
equal("static private field", Names.get("this.#static"), 3);
equal("private name in a function in the text", new Names().get("(function (o) { return o.#field; })(this)"), 1);
equal("private name in a class in the text",
  new Names().get("new (class { #own = 5; add(o) { return o.#field + this.#own; } })().add(this)"), 6);
equal("private name of a class around the class", new (class {
  #outer = 7;
  m() { const o = this; return new (class { #inner = 1; m() { return eval("o.#outer + this.#inner"); } })().m(); }
})().m(), 8);
refused("undeclared private name", () => new Names().get("this.#other"));
refused("undeclared private name in a class in the text",
  () => new Names().get("(class { #own; m(o) { return o.#other; } })"));
refused("deleted private name", () => new Names().get("delete this.#field"));
refused("private name outside of a class", () => eval("({}).#field"));
refused("private name in an indirect eval",
  () => new (class { #field; m() { return (0, eval)("this.#field"); } })().m());
