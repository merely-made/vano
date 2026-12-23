// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// A class that extends null is a derived class: its constructor has no `this`
// until `super()` returns, and its prototype has no prototype.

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
    throw new Error(`${what}: expected ${type.name}, got ${error}`);
  }
  throw new Error(`${what}: expected ${type.name}, nothing was thrown`);
};

// `super()` calls %Function.prototype%, which is not a constructor.
throws("default", TypeError, () => new (class extends null {})());
throws("default with a field", TypeError, () => new (class extends null { x = 1; })());
throws("super()", TypeError, () => new (class extends null { constructor() { super(); } })());
throws("super() with a field", TypeError, () =>
  new (class extends null { x = 1; constructor() { super(); } })());

// Without `super()` there is no `this` to return.
throws("no super()", ReferenceError, () => new (class extends null { constructor() {} })());
throws("no super() with a field", ReferenceError, () =>
  new (class extends null { x = 1; constructor() {} })());

// A constructor can return an object of its own.
const returned = {};
class Returns extends null { constructor() { return returned; } }
class ReturnsWithField extends null { x = 1; constructor() { return returned; } }
equal("returned", new Returns(), returned);
equal("returned with a field", new ReturnsWithField(), returned);
equal("the field stays out", "x" in returned, false);
class Creates extends null {
  constructor() { return Object.create(new.target.prototype); }
  method() { return "method"; }
}
equal("method", new Creates().method(), "method");
equal("no toString", "toString" in new Creates(), false);

// The parameters and the body are evaluated.
const steps = [];
throws("steps", ReferenceError, () =>
  new (class extends null {
    #field = steps.push("field");
    constructor(parameter = steps.push("parameter")) { steps.push("body"); }
  })());
equal("steps", steps.join(), "parameter,body");

class Literal extends null {}
const nothing = null;
class Evaluated extends nothing {}
for (const [what, C] of Object.entries({ Literal, Evaluated })) {
  throws(what, TypeError, () => new C());
  equal(`${what}: parent`, Object.getPrototypeOf(C), Function.prototype);
  equal(`${what}: parent of the prototype`, Object.getPrototypeOf(C.prototype), null);
  equal(`${what}: constructor`, C.prototype.constructor, C);
}

// `super()` uses the prototype that the class has when it runs.
class Parent { constructor(...values) { this.values = values; } }
class Later extends null { field = this.values.length; }
Object.setPrototypeOf(Later, Parent);
equal("a parent set later", new Later(1, 2).field, 2);
class LaterWithConstructor extends null {
  field = this.values.length;
  constructor() { super(1, 2, 3); this.last = this.field; }
}
Object.setPrototypeOf(LaterWithConstructor, Parent);
equal("a parent set later, with a constructor", new LaterWithConstructor().last, 3);
