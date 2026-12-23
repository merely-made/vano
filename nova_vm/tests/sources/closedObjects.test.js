// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// An object that doesn't accept new properties stays that way, whatever
// happens to the properties that it has.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};

const changes = {
  "delete the only property": [() => ({ a: 1 }), (o) => delete o.a],
  "delete the last property": [() => ({ a: 1, b: 2 }), (o) => delete o.b],
  "delete the first property": [() => ({ a: 1, b: 2, c: 3 }), (o) => delete o.a],
  "delete all properties": [() => ({ a: 1, b: 2, c: 3 }), (o) => delete o.a && delete o.c && delete o.b],
  "make a property an accessor": [() => ({ a: 1 }), (o) => Object.defineProperty(o, "a", { get: () => 2 })],
  "make a property read-only": [() => ({ a: 1, b: 2 }), (o) => Object.defineProperty(o, "a", { writable: false })],
  "delete a property of an array": [() => Object.assign([1], { a: 1 }), (o) => delete o.a],
  "delete a property of a function": [() => Object.assign(() => {}, { a: 1 }), (o) => delete o.a],
  "delete a property of a map": [() => Object.assign(new Map(), { a: 1 }), (o) => delete o.a],
};
for (const [what, [make, change]] of Object.entries(changes)) {
  const object = Object.preventExtensions(make());
  change(object);
  equal(`${what}: extensible`, Object.isExtensible(object), false);
  equal(`${what}: define`, Reflect.defineProperty(object, "z", { value: 1 }), false);
  equal(`${what}: set`, Reflect.set(object, "z", 1), false);
  equal(`${what}: prototype`, Reflect.setPrototypeOf(object, {}), false);
  equal(`${what}: property`, "z" in object, false);

  // Another object with the same properties isn't closed by it.
  const open = make();
  change(open);
  equal(`${what}: open`, Object.isExtensible(open), true);
  open.z = 1;
  equal(`${what}: open property`, open.z, 1);
}

const frozen = Object.freeze({});
equal("empty frozen", Object.isFrozen(frozen), true);
const sealed = Object.seal({ a: 1 });
sealed.a = 2;
equal("sealed", Object.isSealed(sealed) && !Object.isFrozen(sealed) && sealed.a, 2);
const emptied = Object.preventExtensions({ a: 1 });
delete emptied.a;
equal("emptied", Object.isFrozen(emptied), true);
