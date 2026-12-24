// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

// Each case has the outcome that the standard asks for, and after a "|" what
// the case has logged.
"use strict";

function show(value) {
  if (Array.isArray(value)) {
    const name = value.constructor === Array ? "" : value.constructor.name;
    return "[" + value.map(show).join() + "]" + name;
  }
  if (value instanceof Error) return value.name;
  if (typeof value === "object" && value !== null) {
    const { constructor } = value;
    if (!constructor || constructor === Object) return JSON.stringify(value);
    const entries = Object.keys(value).map((k) => k + ":" + show(value[k]));
    return constructor.name + "{" + entries + "}";
  }
  return typeof value === "string" ? JSON.stringify(value) : String(value);
}

function traced(log, name, object) {
  return new Proxy(object, {
    get(target, key) {
      log.push(name + "." + String(key).replace(/^Symbol\((.*)\)$/, "@@$1"));
      return Reflect.get(target, key);
    },
  });
}

function iterator(log, values, extra) {
  let i = 0;
  return Object.assign(
    {
      next(...args) {
        log.push("next" + (args.length ? "(" + args + ")" : ""));
        return i < values.length
          ? { done: false, value: values[i++] }
          : { done: true, value: "last" };
      },
      return(...args) {
        log.push("return" + (args.length ? "(" + args + ")" : ""));
        return {};
      },
    },
    extra,
  );
}

const cases = [
  ["no arguments", () => Array.fromAsync(), "throws TypeError"],
  ["undefined", () => Array.fromAsync(undefined), "throws TypeError"],
  ["null", () => Array.fromAsync(null), "throws TypeError"],
  ["number", () => Array.fromAsync(5), "[]"],
  ["text", () => Array.fromAsync("a😀b"), '["a","😀","b"]'],
  ["array", () => Array.fromAsync([1, 2, 3]), "[1,2,3]"],
  [
    "array of promises",
    () => Array.fromAsync([Promise.resolve(1), 2, Promise.resolve(3)]),
    "[1,2,3]",
  ],
  ["a hole", () => Array.fromAsync([1, , 3]), "[1,undefined,3]"],
  [
    "rejected promise",
    () => Array.fromAsync([1, Promise.reject(new RangeError("x")), 3]),
    "throws RangeError",
  ],
  [
    "array-like",
    () => Array.fromAsync({ length: 3, 0: "a", 1: Promise.resolve("b") }),
    '["a","b",undefined]',
  ],
  [
    "array-like with a negative length",
    () => Array.fromAsync({ length: -5, 0: 1 }),
    "[]",
  ],
  [
    "array-like with a length text",
    () => Array.fromAsync({ length: "2", 0: 1, 1: 2 }),
    "[1,2]",
  ],
  [
    "array-like, too long",
    () => Array.fromAsync({ length: 2 ** 32 }),
    "throws RangeError",
  ],
  ["mapper", () => Array.fromAsync([1, 2], (x, i) => x * 10 + i), "[10,21]"],
  [
    "async mapper",
    () => Array.fromAsync([1, 2], async (x, i) => x * 10 + i),
    "[10,21]",
  ],
  [
    "mapper gets values of promises",
    () => Array.fromAsync([Promise.resolve(4)], (x) => typeof x),
    '["number"]',
  ],
  [
    "mapper this",
    () =>
      Array.fromAsync(
        [1],
        function () {
          return this;
        },
        "t",
      ),
    '["t"]',
  ],
  ["mapper not callable", () => Array.fromAsync([1], {}), "throws TypeError"],
  ["mapper null", () => Array.fromAsync([1], null), "throws TypeError"],
  [
    "async generator",
    () =>
      Array.fromAsync(
        (async function* () {
          yield 1;
          yield Promise.resolve(2);
        })(),
      ),
    "[1,2]",
  ],
  [
    "generator of promises",
    () =>
      Array.fromAsync(
        (function* () {
          yield Promise.resolve(1);
          yield 2;
        })(),
      ),
    "[1,2]",
  ],
  [
    "async iterator with a promise as value",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () => iterator(log, [Promise.resolve(7)]),
      }).then((r) => typeof r[0].then),
    '"function" | next next',
  ],
  [
    "async iterator, mapper gets a promise",
    (log) =>
      Array.fromAsync(
        { [Symbol.asyncIterator]: () => iterator(log, [Promise.resolve(7)]) },
        (x) => typeof x.then,
      ),
    '["function"] | next next',
  ],
  [
    "order for an async iterable",
    (log) =>
      Array.fromAsync(
        traced(log, "items", {
          [Symbol.asyncIterator]() {
            return iterator(log, [1, 2]);
          },
        }),
        (x, i) => {
          log.push("map" + x + i);
          return x;
        },
      ),
    "[1,2] | items.@@Symbol.asyncIterator next map10 next map21 next",
  ],
  [
    "order for a sync iterable",
    (log) =>
      Array.fromAsync(
        traced(log, "items", {
          [Symbol.iterator]() {
            return iterator(log, [1, 2]);
          },
        }),
        (x, i) => {
          log.push("map" + x + i);
          return x;
        },
      ),
    "[1,2] | items.@@Symbol.asyncIterator items.@@Symbol.iterator next map10 next map21 next",
  ],
  [
    "order for an array-like",
    (log) =>
      Array.fromAsync(
        traced(log, "items", { length: 2, 0: 1, 1: 2 }),
        (x, i) => {
          log.push("map" + x + i);
          return x;
        },
      ),
    "[1,2] | items.@@Symbol.asyncIterator items.@@Symbol.iterator items.length items.0 map10 items.1 map21",
  ],
  [
    "mapper throws, async",
    (log) =>
      Array.fromAsync(
        { [Symbol.asyncIterator]: () => iterator(log, [1, 2]) },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "mapper throws, sync",
    (log) =>
      Array.fromAsync(
        { [Symbol.iterator]: () => iterator(log, [1, 2]) },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "mapper rejects, async",
    (log) =>
      Array.fromAsync(
        { [Symbol.asyncIterator]: () => iterator(log, [1, 2]) },
        async () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "mapper rejects, sync",
    (log) =>
      Array.fromAsync(
        { [Symbol.iterator]: () => iterator(log, [1, 2]) },
        async () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "mapper throws, array-like",
    (log) =>
      Array.fromAsync({ length: 1 }, () => {
        throw new RangeError("m");
      }),
    "throws RangeError",
  ],
  [
    "return throws",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.asyncIterator]: () =>
            iterator(log, [1, 2], {
              return() {
                log.push("return");
                throw new TypeError("r");
              },
            }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "return rejects",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.asyncIterator]: () =>
            iterator(log, [1, 2], {
              return() {
                log.push("return");
                return Promise.reject(new TypeError("r"));
              },
            }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "return getter throws",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.asyncIterator]: () =>
            Object.defineProperty(iterator(log, [1, 2]), "return", {
              get() {
                log.push("get return");
                throw new TypeError("r");
              },
            }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next get return",
  ],
  [
    "return isn't callable",
    (log) =>
      Array.fromAsync(
        { [Symbol.asyncIterator]: () => iterator(log, [1, 2], { return: 1 }) },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next",
  ],
  [
    "return gives a number",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.asyncIterator]: () =>
            iterator(log, [1, 2], {
              return() {
                log.push("return");
                return 1;
              },
            }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "no return",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.asyncIterator]: () =>
            iterator(log, [1, 2], { return: undefined }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next",
  ],
  [
    "sync return throws",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.iterator]: () =>
            iterator(log, [1, 2], {
              return() {
                log.push("return");
                throw new TypeError("r");
              },
            }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "sync return gives a number",
    (log) =>
      Array.fromAsync(
        {
          [Symbol.iterator]: () =>
            iterator(log, [1, 2], {
              return() {
                log.push("return");
                return 1;
              },
            }),
        },
        () => {
          throw new RangeError("m");
        },
      ),
    "throws RangeError | next return",
  ],
  [
    "next throws",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () =>
          iterator(log, [], {
            next() {
              throw new RangeError("n");
            },
          }),
      }),
    "throws RangeError",
  ],
  [
    "next rejects",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () =>
          iterator(log, [], {
            next() {
              return Promise.reject(new RangeError("n"));
            },
          }),
      }),
    "throws RangeError",
  ],
  [
    "next gives a number",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () =>
          iterator(log, [], {
            next() {
              return 1;
            },
          }),
      }),
    "throws TypeError",
  ],
  [
    "sync next gives a number",
    (log) =>
      Array.fromAsync({
        [Symbol.iterator]: () =>
          iterator(log, [], {
            next() {
              return 1;
            },
          }),
      }),
    "throws TypeError",
  ],
  [
    "next isn't callable",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () => iterator(log, [], { next: 1 }),
      }),
    "throws TypeError",
  ],
  [
    "next is null",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () => iterator(log, [], { next: null }),
      }),
    "throws TypeError",
  ],
  [
    "next is undefined",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () => iterator(log, [], { next: undefined }),
      }),
    "throws TypeError",
  ],
  [
    "sync next is undefined",
    (log) =>
      Array.fromAsync({
        [Symbol.iterator]: () => iterator(log, [], { next: undefined }),
      }),
    "throws TypeError",
  ],
  [
    "done throws",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () =>
          iterator(log, [], {
            next() {
              return {
                get done() {
                  throw new RangeError("d");
                },
              };
            },
          }),
      }),
    "throws RangeError",
  ],
  [
    "value throws",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () =>
          iterator(log, [], {
            next() {
              return {
                get value() {
                  throw new RangeError("d");
                },
              };
            },
          }),
      }),
    "throws RangeError",
  ],
  [
    "sync iterator gives a rejected promise",
    (log) =>
      Array.fromAsync({
        [Symbol.iterator]: () =>
          iterator(log, [Promise.reject(new RangeError("v")), 2]),
      }),
    "throws RangeError | next return",
  ],
  [
    "iterator method gives a number",
    (log) => Array.fromAsync({ [Symbol.asyncIterator]: () => 1 }),
    "throws TypeError",
  ],
  [
    "iterator method isn't callable",
    (log) => Array.fromAsync({ [Symbol.asyncIterator]: 1 }),
    "throws TypeError",
  ],
  [
    "async iterator method null",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: null,
        [Symbol.iterator]: () => iterator(log, [1]),
      }),
    "[1] | next next",
  ],
  [
    "both null",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: null,
        [Symbol.iterator]: null,
        length: 1,
        0: "x",
      }),
    '["x"]',
  ],
  [
    "constructor, iterable",
    (log) =>
      Array.fromAsync.call(
        function A(...args) {
          log.push("new " + args.length);
        },
        [1, 2],
      ),
    "A{0:1,1:2,length:2} | new 0",
  ],
  [
    "constructor, array-like",
    (log) =>
      Array.fromAsync.call(
        function A(...args) {
          log.push("new " + args.join());
        },
        { length: 2, 0: 5, 1: 6 },
      ),
    "A{0:5,1:6,length:2} | new 2",
  ],
  [
    "constructor throws",
    (log) =>
      Array.fromAsync.call(
        function A() {
          log.push("new");
          throw new RangeError("c");
        },
        traced(log, "items", {
          [Symbol.asyncIterator]() {
            log.push("method");
            return iterator(log, [1]);
          },
        }),
      ),
    "throws RangeError | items.@@Symbol.asyncIterator method new",
  ],
  [
    "constructor gives a closed object",
    (log) =>
      Array.fromAsync.call(
        function A() {
          return Object.freeze({});
        },
        { [Symbol.asyncIterator]: () => iterator(log, [1]) },
      ),
    "throws TypeError | next return",
  ],
  [
    "constructor gives a read-only length",
    (log) =>
      Array.fromAsync.call(
        function A() {
          return Object.defineProperty({}, "length", { value: 9 });
        },
        { [Symbol.asyncIterator]: () => iterator(log, [1]) },
      ),
    "throws TypeError | next next",
  ],
  [
    "this isn't a constructor",
    (log) => Array.fromAsync.call({}, [1, 2]),
    "[1,2]",
  ],
  [
    "this is an arrow function",
    (log) => Array.fromAsync.call(() => {}, [1, 2]),
    "[1,2]",
  ],
  [
    "subclass",
    (log) => class Sub extends Array {}.fromAsync([1, 2]),
    "[1,2]Sub",
  ],
  [
    "Uint8Array constructor",
    (log) =>
      Array.fromAsync
        .call(Uint8Array, { length: 2, 0: 5, 1: 6 })
        .then((r) => r.constructor.name + r.length),
    "throws TypeError",
  ],
  [
    "changes while it reads",
    (log) => {
      var a = [1, 2, 3];
      var p = Array.fromAsync(a, (x) => {
        if (x === 1) a.push(4);
        return x;
      });
      a[1] = "changed";
      return p;
    },
    '[1,"changed",3,4]',
  ],
  [
    "array-like changes while it reads",
    (log) => {
      var a = { length: 3, 0: 1, 1: 2, 2: 3 };
      var p = Array.fromAsync(a, (x) => {
        a.length = 9;
        return x;
      });
      a[1] = "changed";
      return p;
    },
    '[1,"changed",3]',
  ],
  [
    "promise constructor getter",
    (log) => {
      var p = Promise.resolve(1);
      Object.defineProperty(p, "constructor", {
        get() {
          log.push("constructor");
          throw new RangeError("g");
        },
      });
      return Array.fromAsync({ length: 1, 0: p });
    },
    "throws RangeError | constructor",
  ],
  [
    "promise constructor getter from the mapper",
    (log) => {
      var p = Promise.resolve(1);
      Object.defineProperty(p, "constructor", {
        get() {
          log.push("constructor");
          throw new RangeError("g");
        },
      });
      return Array.fromAsync(
        { [Symbol.asyncIterator]: () => iterator(log, [1]) },
        () => p,
      );
    },
    "throws RangeError | next constructor return",
  ],
  [
    "thenable values",
    (log) =>
      Array.fromAsync([
        {
          then(f) {
            log.push("then");
            f("t");
          },
        },
      ]),
    '["t"] | then',
  ],
  [
    "thenable values of an async iterator",
    (log) =>
      Array.fromAsync({
        [Symbol.asyncIterator]: () =>
          iterator(log, [
            {
              then(f) {
                log.push("then");
                f("t");
              },
              x: 1,
            },
          ]),
      }).then((r) => typeof r[0]),
    '"object" | next next',
  ],
  [
    "length getter throws",
    (log) =>
      Array.fromAsync({
        get length() {
          throw new RangeError("l");
        },
      }),
    "throws RangeError",
  ],
  [
    "element getter throws",
    (log) =>
      Array.fromAsync({
        length: 2,
        get 0() {
          throw new RangeError("e");
        },
      }),
    "throws RangeError",
  ],
  [
    "is a promise of this realm",
    (log) => {
      var p = Array.fromAsync([]);
      return [
        p instanceof Promise,
        p.constructor === Promise,
        Object.keys(p).length,
      ];
    },
    "[true,true,0]",
  ],
  [
    "doesn't use Promise.resolve or then of a promise subclass",
    (log) => {
      var then = Promise.prototype.then;
      Promise.prototype.then = function (...a) {
        log.push("then called");
        return then.apply(this, a);
      };
      var p = Array.fromAsync([1, Promise.resolve(2)]);
      Promise.prototype.then = then;
      return p;
    },
    "[1,2]",
  ],
  [
    "array iterator prototype changed",
    (log) => {
      var ip = Object.getPrototypeOf([][Symbol.iterator]());
      var next = ip.next;
      ip.next = function () {
        log.push("next");
        return next.call(this);
      };
      var p = Array.fromAsync([1, 2]);
      ip.next = next;
      return p;
    },
    "[1,2] | next next next",
  ],
  [
    "own properties",
    (log) => {
      var d = Object.getOwnPropertyDescriptor(Array, "fromAsync");
      return [
        d.writable,
        d.enumerable,
        d.configurable,
        Array.fromAsync.name,
        Array.fromAsync.length,
        "prototype" in Array.fromAsync,
      ];
    },
    '[true,false,true,"fromAsync",1,false]',
  ],
  [
    "not a constructor",
    (log) => {
      try {
        new Array.fromAsync([]);
      } catch (e) {
        return e;
      }
    },
    "TypeError",
  ],
  [
    "result is made before a job runs",
    (log) => {
      var made;
      Array.fromAsync.call(function () {
        made = true;
      }, []);
      return made;
    },
    "true",
  ],
];

// The number of jobs that run before the promise is settled: without a mapper,
// with one, with an async one, with one that throws and one that rejects.
const mappers = [
  undefined,
  (x) => x,
  async (x) => x,
  () => {
    throw 1;
  },
  () => Promise.reject(1),
];
const endless = (extra) => iterator([], [1, 2], extra);
const throwing = {
  next() {
    throw 1;
  },
};
const uncallable = { next: undefined };
const jobs = [
  ["empty array", () => [], "+2 +2 +2 +2 +2"],
  ["array of one", () => [1], "+4 +5 +5 -3 -4"],
  ["array of two", () => [1, 2], "+6 +8 +8 -3 -4"],
  ["array of a promise", () => [Promise.resolve(1)], "+4 +5 +5 -3 -4"],
  ["array-like of none", () => ({ length: 0 }), "+0 +0 +0 +0 +0"],
  ["array-like of one", () => ({ length: 1 }), "+1 +2 +2 -1 -2"],
  ["array-like of two", () => ({ length: 2 }), "+2 +4 +4 -1 -2"],
  [
    "async iterator",
    () => ({ [Symbol.asyncIterator]: () => endless() }),
    "+3 +5 +5 -2 -3",
  ],
  [
    "async iterator that throws",
    () => ({ [Symbol.asyncIterator]: () => endless(throwing) }),
    "-0 -0 -0 -0 -0",
  ],
  [
    "sync iterator that throws",
    () => ({ [Symbol.iterator]: () => endless(throwing) }),
    "-1 -1 -1 -1 -1",
  ],
  [
    "async iterator without next",
    () => ({ [Symbol.asyncIterator]: () => endless(uncallable) }),
    "-0 -0 -0 -0 -0",
  ],
  [
    "sync iterator without next",
    () => ({ [Symbol.iterator]: () => endless(uncallable) }),
    "-1 -1 -1 -1 -1",
  ],
  [
    "sync iterator of a rejected promise",
    () => ({ [Symbol.iterator]: () => iterator([], [Promise.reject(1)]) }),
    "-2 -2 -2 -2 -2",
  ],
];

// Each step makes enough garbage for a collection.
function collect() {
  return new ArrayBuffer(4_000_000).byteLength;
}
async function* slowly(count) {
  for (let i = 0; i < count; i++) {
    collect();
    yield { text: "item number " + i };
  }
}
class List extends Array {}

var asyncOutcome = "not done";
(async () => {
  const wrong = [];
  for (const [name, run, want] of cases) {
    const log = [];
    let outcome;
    try {
      const value = await run(log);
      outcome = show(value);
    } catch (error) {
      outcome = "throws " + show(error);
    }
    if (log.length) outcome += " | " + log.join(" ");
    if (outcome !== want) wrong.push(name + ": " + outcome);
  }
  for (const [name, items, want] of jobs) {
    const counts = [];
    for (const mapper of mappers) {
      let count = 0;
      let end;
      Array.fromAsync(items(), mapper).then(
        () => (end = "+" + count),
        () => (end = "-" + count),
      );
      for (; !end && count < 50; count++) await undefined;
      counts.push(end);
    }
    if (counts.join(" ") !== want) wrong.push(name + ": " + counts.join(" "));
  }
  const kept = await List.fromAsync(slowly(8), async (item, i) => {
    collect();
    return item.text + " at " + i + collect();
  });
  const texts = Array.from(
    { length: 8 },
    (_, i) => `item number ${i} at ${i}4000000`,
  );
  if (!(kept instanceof List) || kept.join() !== texts.join()) {
    wrong.push("collections: " + kept);
  }
  asyncOutcome = wrong.length ? wrong.join("\n") : "done";
})();
