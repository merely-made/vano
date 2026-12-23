// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// The initializers of instance fields run later than the class definition, and
// can read and write the variables around the class.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const object = { a: { b: 2 } };

equal("parameter", ((o) => new (class { field = o.a.b; })().field)(object), 2);
equal("parameter, private field", ((o) =>
  new (class { #field = o.a.b; get() { return this.#field; } })().get())(object), 2);
equal("parameter, computed field", ((o) => new (class { ["f"] = o.a.b; })().f)(object), 2);
equal("typeof", ((o) => new (class { field = typeof o; })().field)(object), "object");
equal("destructured parameter", (({ a: { b } }) => new (class { field = b; })().field)(object), 2);
equal("parameter with a default", ((o = object) => new (class { field = o.a.b; })().field)(), 2);
equal("rest parameter", ((...values) => new (class { field = values.length; })().field)(1, 2), 2);
equal("let", (() => { let v = 3; return new (class { field = v; })().field; })(), 3);
equal("const in a block", (() => { { const v = 3; return new (class { field = v; })().field; } })(), 3);
equal("var", (() => { var v = 3; return new (class { field = v; })().field; })(), 3);
equal("catch parameter", (() => {
  try { throw 3; } catch (v) { return new (class { field = v; })().field; }
})(), 3);
equal("changed later", (() => {
  let v = 3;
  const C = class { field = v; };
  v = 4;
  return new C().field;
})(), 4);
equal("written", (() => {
  let count = 0;
  class C { #first = count++; second = (count += 5); get() { return this.#first; } }
  new C();
  return [new C().get(), count].join();
})(), "6,12");
equal("loop variable", (() => {
  const classes = [];
  for (let i = 0; i < 3; i++) classes.push(class { field = i; });
  return classes.map((C) => new C().field).join();
})(), "0,1,2");
equal("loop constant", (() => {
  const classes = [];
  for (const i of [5, 6]) classes.push(class { field = i; });
  return classes.map((C) => new C().field).join();
})(), "5,6");
equal("with a constructor", ((o) =>
  new (class { field = o.a.b; constructor() { this.twice = this.field * 2; } })().twice)(object), 4);
equal("derived class", ((o) => new (class extends (class {}) { field = o.a.b; })().field)(object), 2);
equal("class in a field", ((o) =>
  new (class { field = new (class { inner = o.a.b; })().inner; })().field)(object), 2);
equal("static field in a field", ((o) =>
  new (class { field = (class { static inner = o.a.b; }).inner; })().field)(object), 2);
equal("template and object", ((o) =>
  new (class { field = { ...o.a, [`k${o.a.b}`]: 1 }; })().field.k2)(object), 1);

// The parts that are evaluated with the class.
equal("computed name", ((o) => Object.keys(new (class { [o.a.b] = 1; })()).join())(object), "2");
equal("static field", ((o) => (class { static field = o.a.b; }).field)(object), 2);
equal("static block", ((o) => {
  let v;
  (class { static { v = o.a.b; } });
  return v;
})(object), 2);
equal("heritage", ((o) => Object.getPrototypeOf(class extends (o.a.b, Array) {}))(object), Array);

// A function name and the class itself.
equal("function name", (function f() { return new (class { field = f; })().field === f; })(), true);
equal("class name", (() => { class C { field = C; } return new C().field === C; })(), true);
