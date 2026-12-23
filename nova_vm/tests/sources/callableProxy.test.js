// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A Proxy of a function is itself a function object: it can be called wherever
// a function can, and constructed if its target can be.
// https://tc39.es/ecma262/#sec-proxycreate

function show(value) {
  if (Array.isArray(value)) {
    return `[${value.map(show).join(", ")}]`;
  }
  return typeof value === "string" ? `"${value}"` : String(value);
}

function assertEq(actual, expected, message) {
  if (show(actual) !== show(expected)) {
    throw new Error(`${message}: expected ${show(expected)}, got ${show(actual)}`);
  }
}

function assertThrows(constructor, callback, message) {
  try {
    callback();
  } catch (error) {
    if (error instanceof constructor) {
      return;
    }
    throw new Error(`${message}: threw ${error}`);
  }
  throw new Error(`${message}: did not throw`);
}

const wrap = (target) => new Proxy(target, {});
const plain = wrap({});

// Callbacks of built-in functions
{
  const double = wrap((value) => value * 2);
  assertEq([1, 2].map(double), [2, 4], "map");
  assertEq([1, 2, 3].filter(wrap((value) => value > 1)), [2, 3], "filter");
  assertEq([1, 2, 3].reduce(wrap((sum, value) => sum + value)), 6, "reduce");
  assertEq([1, 2, 3].reduceRight(wrap((sum, value) => sum - value)), 0, "reduceRight");
  assertEq([1, 2].some(wrap((value) => value > 1)), true, "some");
  assertEq([1, 2].every(wrap((value) => value > 1)), false, "every");
  assertEq([1, 2].find(wrap((value) => value > 1)), 2, "find");
  assertEq([1, 2].findLastIndex(wrap((value) => value > 0)), 1, "findLastIndex");
  assertEq([1, 2].flatMap(wrap((value) => [value, value])), [1, 1, 2, 2], "flatMap");
  assertEq([3, 1, 2].sort(wrap((a, b) => a - b)), [1, 2, 3], "sort");
  assertEq([3, 1, 2].toSorted(wrap((a, b) => a - b)), [1, 2, 3], "toSorted");
  assertEq(Array.from([1, 2], double), [2, 4], "Array.from");
  let seen = [];
  const see = wrap((...values) => {
    seen.push(...values.slice(0, 2));
  });
  [5].forEach(see);
  new Map([["key", 6]]).forEach(see);
  new Set([7]).forEach(see);
  assertEq(seen, [5, 0, 6, "key", 7, 7], "forEach");
  assertEq("abc".replace("b", wrap((match) => match + match)), "abbc", "replace");
  assertEq("abc".replace(/b/, wrap((match) => match + match)), "abbc", "replace with a RegExp");
  assertEq("abab".replaceAll("b", wrap(() => "c")), "acac", "replaceAll");
  assertEq(JSON.parse("[1]", wrap((key, value) => (key === "0" ? 2 : value))), [2], "reviver");
  assertEq(JSON.stringify([1], wrap((key, value) => (key === "0" ? 2 : value))), "[2]", "replacer");
  assertEq(JSON.stringify({ toJSON: wrap(() => 1) }), "1", "toJSON");
  assertEq(JSON.stringify({ callable: double, object: plain }), '{"object":{}}', "JSON of a Proxy");
  assertEq(Object.keys(Object.groupBy([1, 2], wrap((value) => `k${value}`))), ["k1", "k2"], "groupBy");
  assertEq([...Map.groupBy([1, 2], double).keys()], [2, 4], "Map.groupBy");
  assertThrows(TypeError, () => [1].map(plain), "map with a Proxy that can't be called");
  assertThrows(TypeError, () => [1].sort(plain), "sort with a Proxy that can't be called");
}

// Methods that the language looks up
{
  assertEq(`${{ toString: wrap(() => "text") }}`, "text", "toString");
  assertEq(+{ valueOf: wrap(() => 3) }, 3, "valueOf");
  assertEq(+{ [Symbol.toPrimitive]: wrap((hint) => hint.length) }, 6, "Symbol.toPrimitive");
  assertEq(
    [...{ [Symbol.iterator]: wrap(() => [1, 2][Symbol.iterator]()) }],
    [1, 2],
    "Symbol.iterator",
  );
  let count = 0;
  const iterator = {
    next: wrap(() => ({ value: count++, done: count > 3 })),
    return: wrap(() => {
      count = "closed";
      return {};
    }),
    [Symbol.iterator]: wrap(() => iterator),
  };
  assertEq([...iterator], [0, 1, 2], "next");
  count = 0;
  for (const value of iterator) {
    if (value === 1) {
      break;
    }
  }
  assertEq(count, "closed", "return");
  assertEq({} instanceof { [Symbol.hasInstance]: wrap(() => true) }, true, "Symbol.hasInstance");
  let stored;
  const object = Object.defineProperty({}, "key", {
    get: wrap(() => stored),
    set: wrap((value) => {
      stored = value;
    }),
  });
  object.key = 4;
  assertEq(object.key, 4, "accessors");
  assertEq(typeof Object.getOwnPropertyDescriptor(object, "key").get, "function", "descriptor");
  assertThrows(TypeError, () => Object.defineProperty({}, "key", { get: plain }), "getter");
}

// Functions on functions
{
  const add = wrap(function (a, b) {
    return [this?.name, a, b];
  });
  const self = { name: "self" };
  assertEq(add.call(self, 1, 2), ["self", 1, 2], "call");
  assertEq(add.apply(self, [1, 2]), ["self", 1, 2], "apply");
  assertEq(Reflect.apply(add, self, [1, 2]), ["self", 1, 2], "Reflect.apply");
  const bound = add.bind(self, 1);
  assertEq(bound(2), ["self", 1, 2], "bind");
  assertEq(bound.length, 1, "length of a bound Proxy");
  assertEq(wrap(function named() {}).bind().name, "bound named", "name of a bound Proxy");
  assertEq(
    Function.prototype.toString.call(add).replace(/\s+/g, ""),
    "function(){[nativecode]}",
    "Function.prototype.toString",
  );
  assertThrows(TypeError, () => Function.prototype.toString.call(plain), "toString of a plain Proxy");
  assertThrows(TypeError, () => Function.prototype.bind.call(plain), "bind of a plain Proxy");
  assertThrows(TypeError, () => Function.prototype.call.call(plain), "call of a plain Proxy");
  assertThrows(TypeError, () => plain(), "calling a plain Proxy");
  assertEq(typeof add, "function", "typeof");
  assertEq(Object.prototype.toString.call(add), "[object Function]", "Object.prototype.toString");

  const steps = [];
  const watched = new Proxy(function target(a, b) {}, {
    getPrototypeOf: (target) => (steps.push("getPrototypeOf"), Array.prototype),
    getOwnPropertyDescriptor: (target, key) => (
      steps.push(`has ${String(key)}`), Reflect.getOwnPropertyDescriptor(target, key)
    ),
    get: (target, key) => (steps.push(`get ${String(key)}`), Reflect.get(target, key)),
  });
  const strange = Function.prototype.bind.call(watched, null, 1);
  assertEq(steps, ["getPrototypeOf", "has length", "get length", "get name"], "steps of bind");
  assertEq(Object.getPrototypeOf(strange) === Array.prototype, true, "prototype from the trap");
  assertEq([strange.length, strange.name], [1, "bound target"], "length and name from the traps");
}

// Constructing
{
  class Base {
    constructor(value) {
      this.value = value;
      this.target = new.target;
    }
    method() {
      return this.value;
    }
  }
  const Wrapped = wrap(Base);
  assertEq(new Wrapped(1).value, 1, "new");
  assertEq(new Wrapped(1).target === Wrapped, true, "new.target is the Proxy");
  assertEq(new Wrapped(1).method(), 1, "prototype");
  assertEq(new Wrapped(1) instanceof Wrapped, true, "instanceof");
  assertEq([] instanceof wrap(Array), true, "instanceof a built-in");
  assertEq(new (Wrapped.bind(null, 5))().value, 5, "new of a bound Proxy");
  assertEq(new (Wrapped.bind(null, 5))().target === Wrapped, true, "new.target through bind");
  assertEq(new (wrap(wrap(Base)))(2).value, 2, "Proxy of a Proxy");
  assertThrows(TypeError, () => Wrapped(), "calling a class");
  assertThrows(TypeError, () => new (wrap(() => {}))(), "new of an arrow function");
  assertThrows(TypeError, () => new plain(), "new of a plain Proxy");

  class Derived extends Wrapped {
    constructor() {
      super(3);
    }
  }
  assertEq(new Derived().value, 3, "extends");
  assertEq(new Derived() instanceof Base, true, "extends keeps the prototype chain");
  class Implicit extends Wrapped {}
  assertEq(new Implicit(4).value, 4, "extends without a constructor");
  assertEq(new (wrap(Derived))().target === Derived, false, "new.target of a derived class");
  assertEq(new (wrap(class { field = 6 }))().field, 6, "class without a constructor");
  assertThrows(TypeError, () => class extends wrap(() => {}) {}, "extends an arrow function");

  assertEq(Reflect.construct(Wrapped, [7]).value, 7, "Reflect.construct");
  assertEq(Reflect.construct(Base, [], Wrapped).target === Wrapped, true, "Reflect.construct new.target");
  assertThrows(TypeError, () => Reflect.construct(Base, [], wrap(() => {})), "no constructor");

  // Built-in constructors get their prototype from the Proxy.
  const prototype = { marked: true };
  const marked = new Proxy(function () {}, {
    get: (target, key) => (key === "prototype" ? prototype : Reflect.get(target, key)),
  });
  const constructors = [
    [Array, []], [ArrayBuffer, [1]], [Boolean, []], [DataView, [new ArrayBuffer(1)]], [Date, []],
    [Error, []], [TypeError, []], [Function, []], [Map, []], [Number, []], [Object, []],
    [Set, []], [String, []], [Uint8Array, []], [WeakMap, []], [WeakSet, []], [RegExp, []],
    [WeakRef, [{}]], [FinalizationRegistry, [() => {}]],
  ];
  for (const [constructor, args] of constructors) {
    const { name } = constructor;
    assertEq(Reflect.construct(constructor, args, marked).marked, true, `${name} new.target`);
    const object = new (wrap(constructor))(...args);
    assertEq(Object.getPrototypeOf(object) === constructor.prototype, true, `${name} prototype`);
  }

  class Species extends Array {
    static get [Symbol.species]() {
      return wrap(Array);
    }
  }
  assertEq(new Species(1, 2).map((value) => value).constructor === Array, true, "species");
}

// Traps
{
  const log = [];
  const handler = {
    apply(target, self, args) {
      log.push(["apply", typeof target, self, args]);
      return "applied";
    },
    construct(target, args, newTarget) {
      log.push(["construct", typeof target, args, newTarget === proxy]);
      return { constructed: true };
    },
  };
  const proxy = new Proxy(class {}, handler);
  assertEq(proxy(1), "applied", "apply trap");
  assertEq([2].map(proxy), ["applied"], "apply trap from map");
  assertEq(new proxy(3).constructed, true, "construct trap");
  assertEq(
    log,
    [
      ["apply", "function", undefined, [1]],
      ["apply", "function", undefined, [2, 0, [2]]],
      ["construct", "function", [3], true],
    ],
    "arguments of the traps",
  );
  assertThrows(TypeError, () => new (new Proxy(class {}, { construct: () => 1 }))(), "construct result");
  assertThrows(TypeError, () => new Proxy(() => {}, { apply: 1 })(), "apply is not a function");
  assertThrows(TypeError, () => new (new Proxy(() => {}, handler))(), "construct trap on an arrow function");
  assertEq(new Proxy(() => 1, { apply: undefined })(), 1, "undefined trap");
  assertEq(new Proxy(() => 1, { apply: wrap(() => 2) })(), 2, "a trap that is a Proxy");
}

// Proxy.revocable
{
  assertEq(Proxy.revocable.length, 2, "length of Proxy.revocable");
  const { proxy, revoke, ...rest } = Proxy.revocable({ key: 1 }, {});
  assertEq(Object.keys(rest), [], "nothing else");
  assertEq(proxy.key, 1, "before");
  assertEq([typeof revoke, revoke.length, revoke.name], ["function", 0, ""], "revoke");
  assertThrows(TypeError, () => new revoke(), "revoke is no constructor");
  assertEq(revoke(), undefined, "result of revoke");
  assertEq(revoke(), undefined, "revoking twice");
  for (const [name, use] of Object.entries({
    get: () => proxy.key,
    set: () => {
      proxy.key = 1;
    },
    has: () => "key" in proxy,
    delete: () => delete proxy.key,
    keys: () => Object.keys(proxy),
    getPrototypeOf: () => Object.getPrototypeOf(proxy),
    setPrototypeOf: () => Object.setPrototypeOf(proxy, null),
    isExtensible: () => Object.isExtensible(proxy),
    preventExtensions: () => Object.preventExtensions(proxy),
    defineProperty: () => Object.defineProperty(proxy, "key", {}),
    getOwnPropertyDescriptor: () => Object.getOwnPropertyDescriptor(proxy, "key"),
    isArray: () => Array.isArray(proxy),
  })) {
    assertThrows(TypeError, use, `${name} after revoking`);
  }
  assertEq(typeof proxy, "object", "typeof after revoking");
  assertEq(new Proxy(proxy, {}) === proxy, false, "Proxy of a revoked Proxy");
  assertThrows(TypeError, () => Proxy.revocable(1, {}), "target");
  assertThrows(TypeError, () => Proxy.revocable({}, 1), "handler");

  const callable = Proxy.revocable(class {}, {});
  callable.revoke();
  assertEq(typeof callable.proxy, "function", "typeof of a revoked function");
  assertThrows(TypeError, () => callable.proxy(), "call after revoking");
  assertThrows(TypeError, () => new callable.proxy(), "new after revoking");
  assertEq(typeof wrap(callable.proxy), "function", "Proxy of a revoked function");

  // Revoked while its own trap runs: the operation has its target and handler.
  const during = Proxy.revocable({ key: 1 }, {
    get(target, key) {
      during.revoke();
      return target[key];
    },
  });
  assertEq(during.proxy.key, 1, "revoked by its trap");
  assertThrows(TypeError, () => during.proxy.key, "after that");

  const other = Proxy.revocable({}, {});
  other.revoke.extra = other.proxy;
  assertEq(Object.keys(other.revoke), ["extra"], "properties of revoke");
}

// Many of them, so that the collector moves some
{
  const kept = [];
  for (let i = 0; i < 20000; i++) {
    const revocable = Proxy.revocable((value) => value + i, {});
    if (i % 100 === 0) {
      kept.push([i, revocable]);
    }
  }
  let sum = 0;
  for (const [i, { proxy, revoke }] of kept) {
    sum += [1].map(proxy)[0] - i;
    revoke();
    assertThrows(TypeError, proxy, "kept and revoked");
  }
  assertEq(sum, 200, "kept Proxies");
}
