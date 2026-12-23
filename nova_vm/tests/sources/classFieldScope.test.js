// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// The initializers of instance fields are evaluated in a scope of their own:
// they see the variables around the class, not those of its constructor, and
// belong to no other class.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const v = "outer";

// The constructor of a base class has variables of the same name.
equal("parameter",
  new (class { f = () => v; constructor(v) { this.g = () => v; } })("inner").f(), "outer");
equal("let", new (class { f = () => v; constructor() { let v = 1; this.g = () => v; } })().f(), "outer");
equal("var", new (class { f = () => v; constructor() { var v = 1; this.g = () => v; } })().f(), "outer");
equal("function", new (class { f = () => v; constructor() { function v() {} this.g = v; } })().f(), "outer");
equal("own variables of the constructor",
  new (class { f = () => v; constructor(v) { this.g = () => v; } })("inner").g(), "inner");
equal("local variable around the class", (() => {
  const v = "local";
  return new (class { f = () => v; constructor(v) { this.g = () => v; } })("inner").f();
})(), "local");
equal("method", new (class {
  f = { m() { return v; } };
  constructor(v) { this.g = () => v; }
})("inner").f.m(), "outer");
equal("generator", new (class {
  f = function* () { yield v; };
  constructor(v) { this.g = () => v; }
})("inner").f().next().value, "outer");
equal("class", new (new (class {
  f = class { value = v; };
  constructor(v) { this.g = () => v; }
})("inner").f)().value, "outer");
equal("private field", new (class {
  #f = () => v;
  constructor(v) { this.g = () => v; }
  get() { return this.#f(); }
})("inner").get(), "outer");
equal("eval", new (class { f = eval("v"); constructor(v) { this.g = () => v; } })("inner").f, "outer");
equal("arrow in an eval",
  new (class { f = eval("() => v"); constructor(v) { this.g = () => v; } })("inner").f(), "outer");
equal("undeclared", new (class {
  f = () => typeof onlyInConstructor;
  constructor() { var onlyInConstructor = 1; this.g = () => onlyInConstructor; }
})().f(), "undefined");

// `this` is the new instance in all of them.
{
  const o = new (class { f = () => this; constructor() { this.same = this.f() === this; } })();
  equal("this in a constructor", o.same, true);
  equal("this", o.f(), o);
  const other = new (class { f = () => this; constructor() { return { instance: this }; } })();
  equal("this when the constructor returns another object", other.instance.f(), other.instance);
}

// The order of a base class's fields, parameters and body.
{
  const log = [];
  const note = (value) => (log.push(value), value);
  class C {
    first = note("first");
    f = () => v;
    second = note("second");
    constructor(parameter = note("parameter")) { note("body"); }
  }
  new C();
  equal("order", log.join(), "first,second,parameter,body");
  log.length = 0;
  class Thrower {
    first = note("first");
    f = (() => { throw new RangeError("field"); })();
    second = note("second");
    constructor() { note("body"); }
  }
  let error;
  try { new Thrower(); } catch (e) { error = e; }
  equal("a field that throws", error instanceof RangeError && log.join(), "first");
  equal("code after a field that threw", new C().f(), "outer");
}

// A class inside a constructor has fields of its own.
{
  class Base {}
  class Outer extends Base {
    constructor() {
      super();
      this.inner = new (class { x = 1; })();
    }
  }
  equal("fields of a class in a derived constructor", Object.keys(new Outer()).join(), "inner");
  equal("fields of the class itself", Object.keys(new Outer().inner).join(), "x");
  class Private extends Base {
    constructor() {
      super();
      class Inner { #p = 1; static has(o) { return #p in o; } }
      this.has = Inner.has(this);
    }
  }
  equal("private fields of a class in a derived constructor", new Private().has, false);
  class Both extends Base {
    y = 2;
    constructor() {
      super();
      this.inner = new (class { x = 1; })();
    }
  }
  equal("fields of both", Object.keys(new Both()).join(), "y,inner");
}

// Neither does a class in the name of a member share its fields.
{
  class Field { [(class { x = 1; }, "k")] = 2; }
  equal("class in the name of a field", Object.keys(new Field()).join(), "k");
  class Method { [(class { x = 1; }, "k")]() {} y = 3; }
  equal("class in the name of a method", Object.keys(new Method()).join(), "y");
  class Twice {
    #p = 4;
    [new (class { x = "a"; })().x] = 1;
    [new (class { x = "b"; })().x] = 2;
    get() { return this.#p; }
  }
  equal("two classes in names", Object.keys(new Twice()).join(), "a,b");
  equal("private field next to classes in names", new Twice().get(), 4);
  class Derived extends (class { x = 1; }) { [new (class { x = "a"; })().x] = 2; }
  equal("classes in the heritage and a name", Object.keys(new Derived()).join(), "x,a");
}
