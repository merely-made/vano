// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

const same = (actual, expected, about) => {
  if (!Object.is(actual, expected))
    throw new Error(`${about}: ${String(actual)}, not ${String(expected)}`);
};
const throws = (kind, run, about) => {
  try {
    run();
  } catch (error) {
    same(error.constructor, kind, about);
    return;
  }
  throw new Error(`${about}: nothing was thrown`);
};
const own = (object, key) => Object.getOwnPropertyDescriptor(object, key);

const proto = own(Object.prototype, "__proto__");
same(proto.get.name, "get __proto__", "name of the getter");
same(proto.set.name, "set __proto__", "name of the setter");
same(proto.get.length, 0, "length of the getter");
same(proto.set.length, 1, "length of the setter");
same(proto.enumerable, false, "enumerable");
same(proto.configurable, true, "configurable");
same(Reflect.ownKeys(Object.prototype).length, 12, "nothing else");

// __proto__
{
  const base = { inherited: 1 };
  const object = {};
  object.__proto__ = base;
  same(object.inherited, 1, "the prototype is replaced");
  same(object.__proto__, base, "and read back");
  same(Object.keys(object).length, 0, "without a property of its own");
  object.__proto__ = 7;
  object.__proto__ = undefined;
  same(object.__proto__, base, "other values are ignored");
  object.__proto__ = null;
  same(Object.getPrototypeOf(object), null, "null");
  same(object.__proto__, undefined, "nothing is inherited any more");
  same((5).__proto__, Number.prototype, "a number");
  same("".__proto__, String.prototype, "a text");
  proto.set.call(5, base);
  same((5).__proto__, Number.prototype, "a number has no own prototype");
  throws(TypeError, () => proto.set.call(undefined, base), "undefined");
  throws(TypeError, () => proto.set.call(null, 7), "null");
  throws(TypeError, () => proto.get.call(undefined), "read from undefined");
  const fixed = Object.preventExtensions({});
  fixed.__proto__ = Object.prototype;
  throws(TypeError, () => (fixed.__proto__ = base), "not extensible");
  const above = {};
  const below = Object.create(above);
  throws(TypeError, () => (above.__proto__ = below), "a circle");
  const literal = { __proto__: base, ["__proto__"]: 3 };
  same(Object.getPrototypeOf(literal), base, "literal");
  same(own(literal, "__proto__").value, 3, "computed name");
  const log = [];
  const watched = new Proxy(
    {},
    {
      getPrototypeOf() {
        log.push("get");
        return base;
      },
      setPrototypeOf(_, value) {
        log.push(value === base);
        return value !== null;
      },
    },
  );
  same(watched.__proto__, base, "proxy");
  watched.__proto__ = base;
  throws(TypeError, () => (watched.__proto__ = null), "proxy that refuses");
  same(log.join(), "get,true,false", "traps");
}

// __defineGetter__ and __defineSetter__
{
  const object = { plain: 1 };
  const symbol = Symbol();
  const get = () => 5;
  const set = () => {};
  same(object.__defineGetter__("a", get), undefined, "result");
  object.__defineSetter__("a", set);
  object.__defineGetter__(symbol, get);
  object.__defineGetter__("plain", get);
  const both = own(object, "a");
  same(both.get, get, "getter");
  same(both.set, set, "setter");
  same(both.enumerable && both.configurable, true, "attributes");
  same(own(object, symbol).set, undefined, "getter only");
  same(object.plain, 5, "a value becomes a getter");
  let asked = 0;
  const key = { toString: () => (asked++, "k") };
  throws(TypeError, () => object.__defineGetter__(key, {}), "no function");
  same(asked, 0, "the function is checked before the name");
  object.__defineSetter__(key, set);
  same(asked, 1, "the name is read once");
  throws(
    TypeError,
    () => Object.freeze({}).__defineGetter__("a", get),
    "frozen",
  );
  throws(
    TypeError,
    () => Object.prototype.__defineGetter__.call(null, "a", get),
    "null",
  );
  same(object.__defineGetter__.length, 2, "length");
  same(object.__defineSetter__.name, "__defineSetter__", "name");
}

// __lookupGetter__ and __lookupSetter__
{
  const get = () => 5;
  const set = () => {};
  const base = {};
  base.__defineGetter__("a", get);
  base.__defineSetter__("a", set);
  base.__defineGetter__("hidden", get);
  const object = Object.create(Object.create(base), {
    hidden: { value: 1 },
  });
  same(object.__lookupGetter__("a"), get, "inherited getter");
  same(object.__lookupSetter__("a"), set, "inherited setter");
  same(object.__lookupGetter__("hidden"), undefined, "a value hides it");
  same(object.__lookupGetter__("missing"), undefined, "missing");
  same(object.__lookupSetter__(Symbol.iterator), undefined, "symbol");
  same(object.__lookupGetter__("__proto__"), proto.get, "of __proto__");
  same("".__lookupGetter__("length"), undefined, "a text");
  same(new Map().__lookupGetter__("size").name, "get size", "Map");
  const stopped = new Proxy(
    {},
    {
      getOwnPropertyDescriptor() {
        throw new RangeError();
      },
    },
  );
  throws(RangeError, () => stopped.__lookupGetter__("a"), "proxy");
  throws(
    TypeError,
    () => Object.prototype.__lookupGetter__.call(undefined, "a"),
    "undefined",
  );
  same(object.__lookupGetter__.length, 1, "length");
  new ArrayBuffer(4_000_000);
  const deep = Array.from({ length: 200 }).reduce(
    (inner) => Object.create(inner),
    base,
  );
  same(deep.__lookupGetter__("a"), get, "far away");
}
