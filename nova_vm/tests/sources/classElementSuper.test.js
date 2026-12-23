// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Every field initializer and static block is a method of its own: of the
// prototype object if it belongs to instances, otherwise of the class.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const throws = (what, type, f) => {
  try {
    f();
  } catch (error) {
    if (error instanceof type) return;
    throw new Error(`${what}: expected ${type.name}, got ${String(error)}`);
  }
  throw new Error(`${what}: expected ${type.name}, got no error`);
};

class Base {
  get base() { return "instance"; }
  method(value) { return [this, value]; }
  static base = "static";
  static method(value) { return [this, value]; }
}

// Instance fields, without and with a constructor.
equal("field", new (class extends Base { f = super.base; })().f, "instance");
equal("private field",
  new (class extends Base { #f = super.base; get() { return this.#f; } })().get(), "instance");
equal("computed field", new (class extends Base { ["f"] = super.base; })().f, "instance");
equal("expression key", new (class extends Base { f = super["ba" + "se"]; })().f, "instance");
equal("arrow in a field", new (class extends Base { f = () => super.base; })().f(), "instance");
equal("arrow in an arrow", new (class extends Base { f = () => () => super.base; })().f()(), "instance");
equal("with a derived constructor",
  new (class extends Base { f = super.base; constructor() { super(); } })().f, "instance");
equal("arrow with a derived constructor",
  new (class extends Base { f = () => super.base; constructor() { super(); } })().f(), "instance");
equal("with a base constructor",
  new (class { f = super.toString; constructor() {} })().f, Object.prototype.toString);
equal("arrow with a base constructor",
  new (class { f = () => super.toString; constructor() {} })().f(), Object.prototype.toString);
{
  const o = new (class extends Base { f = super.method(1); g = () => super.method(2); })();
  equal("this of a call in a field", o.f[0], o);
  equal("argument of a call in a field", o.f[1], 1);
  equal("this of a call in an arrow", o.g()[0], o);
  const written = new (class extends Base { f = (super.added = 3); })();
  equal("write through super", Object.hasOwn(written, "added") && written.added, 3);
}
{
  class C extends Base { f = () => super.base; }
  const o = new C();
  Object.setPrototypeOf(C.prototype, { base: "changed" });
  equal("super is looked up late", o.f(), "changed");
}

// Static fields and blocks.
equal("static field", (class extends Base { static f = super.base; }).f, "static");
equal("static private field",
  (class extends Base { static #f = super.base; static get() { return this.#f; } }).get(), "static");
equal("arrow in a static field", (class extends Base { static f = () => super.base; }).f(), "static");
equal("static field with a constructor",
  (class extends Base { static f = super.base; constructor() { super(); } }).f, "static");
equal("static field of a base class", (class { static f = super.toString; }).f, Function.prototype.toString);
{
  let block, arrow;
  class C extends Base {
    static { block = super.method(4); arrow = () => super.base; }
    constructor() { super(); }
  }
  equal("this of a call in a static block", block[0], C);
  equal("arrow in a static block", arrow(), "static");
}

// new.target is undefined, also in a constructor's class.
equal("new.target", new (class { f = new.target; })().f, undefined);
equal("new.target with a constructor", new (class { f = new.target; constructor() {} })().f, undefined);
equal("new.target in an arrow", new (class { f = () => new.target; constructor() {} })().f(), undefined);
equal("new.target in a static field", (class { static f = new.target; constructor() {} }).f, undefined);

// Direct eval in class elements.
throws("eval of super() in a field", SyntaxError,
  () => new (class extends Base { f = eval("super()"); })());
throws("eval of super() in a field, with a constructor", SyntaxError,
  () => new (class extends Base { f = eval("super()"); constructor() { super(); } })());
throws("eval of super() in a static field", SyntaxError,
  () => class extends Base { static f = eval("super()"); });
throws("eval of super() in a static block", SyntaxError,
  () => class extends Base { static { eval("super()"); } });
throws("eval of arguments in a field", SyntaxError, () => new (class { f = eval("arguments"); })());
throws("eval of arguments in a static field", SyntaxError, () => class { static f = eval("() => arguments"); });
throws("eval of arguments in an arrow in a field", SyntaxError,
  () => new (class { f = () => eval("arguments"); })().f());
equal("eval of arguments in a function in a field",
  new (class { f = function () { return eval("arguments").length; }; })().f(1, 2), 2);
equal("eval of a function with arguments in a field",
  new (class { f = eval("(function () { return arguments.length; })"); })().f(1, 2), 2);
equal("eval in an eval in a field", new (class { f = eval("eval('1') + 1"); })().f, 2);
