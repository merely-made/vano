// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// An assignment to a pattern evaluates each target before it reads the value
// that the target gets, and the default value last.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
let log = [];
const note = (value) => (log.push(value), value);
const order = (what, f, expected) => {
  log = [];
  f();
  equal(what, log.join(), expected);
};
const source = { get a() { note("get a"); }, get b() { note("get b"); return 1; } };
const o = {};

order("static names", () => {
  ({ a: note(o).a = note("default a"), b: o[note("target b")] = note("default b") } = source);
}, "[object Object],get a,default a,target b,get b");
order("computed names", () => {
  ({ [note("a")]: o[note("target")] = note("default") } = source);
}, "a,target,get a,default");
order("nested pattern", () => {
  ({ a: { a: o[note("target")] = note("default") } = source } = source);
}, "get a,target,get a,default");
order("array pattern", () => {
  [o[note("target 0")] = note("default 0"), o[note("target 1")]] = [];
}, "target 0,default 0,target 1");
{
  let rest;
  order("with a rest target", () => {
    ({ a: o[note("target a")] = note("default a"), [note("b")]: o.b, ...rest } = {
      get a() { note("get a"); }, b: 2, c: 3, d: 4,
    });
  }, "target a,get a,default a,b");
  equal("value before the rest", o.b, 2);
  equal("rest", JSON.stringify(rest), '{"c":3,"d":4}');
}
{
  const target = {};
  ({ a: target.a, b: target.b = 5, c: target["c"] = 6, ...target.rest } = { a: 1, c: 3, d: 4 });
  equal("values", JSON.stringify(target), '{"a":1,"b":5,"c":3,"rest":{"d":4}}');
}
{
  class C extends Object {
    #p;
    assign(v) {
      ({ p: this.#p = 3, q: super.q = 4, r: this.r } = v);
      return [this.#p, this.q, this.r].join();
    }
  }
  equal("private and super targets, defaults", new C().assign({}), "3,4,");
  equal("private and super targets, values", new C().assign({ p: 1, q: 2, r: 5 }), "1,2,5");
}
{
  const target = {};
  for ({ a: target.x = 4, b: target[target.x] } of [{ b: 1 }, { a: 5, b: 2 }]);
  equal("in a loop", JSON.stringify(target), '{"4":1,"5":2,"x":5}');
}
