// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Arrays that don't accept new elements can still get shorter, and the
// functions that iterate arrays take any value.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const throws = (what, type, run) => {
  let thrown;
  try {
    run();
  } catch (error) {
    thrown = error;
  }
  if (!(thrown instanceof type)) {
    throw new Error(`${what}: expected a ${type.name}, got ${String(thrown)}`);
  }
};
const text = (array) => `${array.length}:${Array.from(array, (_, i) => (i in array ? array[i] : "hole"))}`;
const closed = (...elements) => Object.preventExtensions(elements);

const changes = {
  "shift": [closed(1, 2, 3), (a) => a.shift(), 1, "2:2,3"],
  "pop": [closed(1, 2, 3), (a) => a.pop(), 3, "2:1,2"],
  "pop to the end": [closed(1), (a) => a.pop(), 1, "0:"],
  "pop nothing": [closed(), (a) => a.pop(), undefined, "0:"],
  "shift nothing": [closed(), (a) => a.shift(), undefined, "0:"],
  "remove two": [closed(1, 2, 3), (a) => a.splice(0, 2).join(), "1,2", "1:3"],
  "replace one": [closed(1, 2, 3), (a) => a.splice(1, 1, 7).join(), "2", "3:1,7,3"],
  "shorter": [closed(1, 2, 3), (a) => (a.length = 1), 1, "1:1"],
  "longer": [closed(1, 2), (a) => (a.length = 4), 4, "4:1,2,hole,hole"],
  "push nothing": [closed(1), (a) => a.push(), 1, "1:1"],
  "unshift nothing": [closed(1), (a) => a.unshift(), 1, "1:1"],
  "delete": [closed(1, 2), (a) => delete a[1], true, "2:1,hole"],
  "set an element": [closed(1, 2), (a) => Reflect.set(a, 1, 5), true, "2:1,5"],
  "set a new element": [closed(1, 2), (a) => Reflect.set(a, 2, 5), false, "2:1,2"],
  "set a far element": [closed(1, 2), (a) => Reflect.set(a, 9, 5), false, "2:1,2"],
  "define a new element": [closed(1, 2), (a) => Reflect.defineProperty(a, 2, { value: 5 }), false, "2:1,2"],
  "reverse": [closed(1, 2, 3), (a) => a.reverse().join(), "3,2,1", "3:3,2,1"],
  "sort": [closed(3, 1, 2), (a) => a.sort().join(), "1,2,3", "3:1,2,3"],
};
for (const [what, [array, change, result, after]] of Object.entries(changes)) {
  equal(`${what}: writable length`, Object.getOwnPropertyDescriptor(array, "length").writable, true);
  equal(what, change(array), result);
  equal(`${what}: after`, text(array), after);
}
for (const [what, change] of Object.entries({
  "push": (a) => a.push(4),
  "unshift": (a) => a.unshift(4),
  "add with splice": (a) => a.splice(1, 1, 5, 6),
  "fill holes": (a) => delete a[1] && a.fill(0),
})) {
  const array = closed(1, 2, 3);
  throws(what, TypeError, () => change(array));
  equal(`${what}: length`, array.length, 3);
}
{
  const array = [1, , 3];
  Object.defineProperty(array, "length", { writable: false });
  equal("fill a hole of an array with a fixed length", Reflect.set(array, 1, 2), true);
  equal("the filled array", text(array), "3:1,2,3");
  equal("make it longer", Reflect.set(array, 3, 4), false);
  throws("push to a fixed length", TypeError, () => array.push(4));
}
for (const make of [Object.freeze, Object.seal]) {
  const array = make([1, 2]);
  equal(`${make.name}: length`, Object.getOwnPropertyDescriptor(array, "length").writable, make === Object.seal);
  throws(`${make.name}: pop`, TypeError, () => array.pop());
  throws(`${make.name}: push`, TypeError, () => array.push(3));
  equal(`${make.name}: after`, text(array), "2:1,2");
}
{
  const strings = ((strings) => strings)`a${1}b`;
  for (const array of [strings, strings.raw]) {
    equal("template strings: frozen", Object.isFrozen(array), true);
    throws("template strings: push", TypeError, () => array.push("c"));
    throws("template strings: pop", TypeError, () => array.pop());
    equal("template strings: after", text(array), "2:a,b");
  }
}

equal("keys of a string", [...Array.prototype.keys.call("abc")].join(), "0,1,2");
equal("values of a string", [...Array.prototype.values.call("abc")].join(), "a,b,c");
equal("entries of a string", [...Array.prototype.entries.call("ab")].join("/"), "0,a/1,b");
equal("values of a number", [...Array.prototype.values.call(5)].length, 0);
for (const name of ["keys", "values", "entries"]) {
  throws(`${name} of null`, TypeError, () => Array.prototype[name].call(null));
  throws(`${name} of undefined`, TypeError, () => Array.prototype[name].call(undefined));
}
