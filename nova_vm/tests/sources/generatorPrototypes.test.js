// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

const same = (actual, expected, about) => {
  if (!Object.is(actual, expected))
    throw new Error(`${about}: ${String(actual)}, not ${String(expected)}`);
};

const Generator = Object.getPrototypeOf(function* () {}).prototype;
const AsyncGenerator = Object.getPrototypeOf(async function* () {}).prototype;
const describe = (generator) => {
  const property = Object.getOwnPropertyDescriptor(generator, "prototype");
  if (!property) return "none";
  const parent = Object.getPrototypeOf(property.value);
  return [
    parent === Generator ? "sync" : parent === AsyncGenerator ? "async" : "?",
    property.writable,
    property.enumerable,
    property.configurable,
    Reflect.ownKeys(property.value).length,
  ].join();
};

const object = {
  *a() {
    yield 1;
  },
  async *b() {},
  c: function* () {},
  d: async function* () {},
  e() {},
  async f() {},
};
class Class {
  *a() {}
  static async *b() {}
  *#c() {}
  async *#d() {}
  privates() {
    return [this.#c, this.#d];
  }
}
function* declared() {}
async function* declaredAsync() {}
const { constructor: GeneratorFunction } = declared;
const { constructor: AsyncGeneratorFunction } = declaredAsync;
const [c, d] = new Class().privates();

for (const [about, generator] of Object.entries({
  method: object.a,
  property: object.c,
  "class method": Class.prototype.a,
  "private method": c,
  declaration: declared,
  constructor: new GeneratorFunction("yield 1"),
}))
  same(describe(generator), "sync,true,false,false,0", about);
for (const [about, generator] of Object.entries({
  "async method": object.b,
  "async property": object.d,
  "async static method": Class.b,
  "async private method": d,
  "async declaration": declaredAsync,
  "async constructor": new AsyncGeneratorFunction("yield 1"),
}))
  same(describe(generator), "async,true,false,false,0", about);
same(describe(object.e), "none", "ordinary method");
same(describe(object.f), "none", "async method");

object.a.prototype.added = "added";
same(object.a().added, "added", "generator objects inherit from it");
same(object.a() instanceof object.a, true, "instanceof");
same(
  Object.getPrototypeOf(GeneratorFunction),
  Function,
  "parent of GeneratorFunction",
);
same(
  Object.getPrototypeOf(AsyncGeneratorFunction),
  Function,
  "parent of AsyncGeneratorFunction",
);
