// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// How array patterns step and close their iterator.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${expected}, got ${actual}`);
  }
};
// Runs `f` with an iterator that has `count` values, 0 and up, and compares the
// calls of its methods and the error at the end.
const steps = (what, count, expected, f, methods = {}) => {
  const log = [];
  let i = 0;
  const iterator = {
    [Symbol.iterator]() { return this; },
    next(...rest) {
      log.push("next" + (rest.length || ""));
      return { done: i >= count, value: i++ };
    },
    return(...rest) { log.push("return" + (rest.length || "")); return {}; },
  };
  for (const [name, method] of Object.entries(methods)) {
    iterator[name] = () => { log.push(name); return method(); };
  }
  try {
    f(iterator);
  } catch (error) {
    log.push(error?.name ?? error);
  }
  equal(what, log.join(), expected);
};
const fail = () => { throw "failed"; };

// A finished iterator is left alone.
steps("done at the end", 2, "next,next,return", (it) => { const [a, b] = it; });
steps("done early", 1, "next,next", (it) => { const [a, b, c, d] = it; });
steps("done early, let", 1, "next,next", (it) => { let [a, b, c, d] = it; });
steps("done early, var", 1, "next,next", (it) => { var [a, b, c, d] = it; });
steps("done early, elisions", 1, "next,next", (it) => { const [, , , d] = it; });
steps("done early, rest", 1, "next,next", (it) => {
  const [a, b, ...c] = it;
  equal("rest", c.length, 0);
});
steps("done early, defaults", 1, "next,next", (it) => { const [a, b = 1, c = 2] = it; });
steps("done early, parameters", 1, "next,next", (it) => (([a, b, c]) => {})(it));
steps("done early, assignment", 1, "next,next", (it) => { let a, b, c; [a, b, c] = it; });
steps("done early, for", 1, "next,next", (it) => { for (const [a, b, c] of [it]); });

// An error after the end doesn't close it.
steps("object pattern of undefined", 0, "next,TypeError", (it) => { const [{ a }] = it; });
steps("array pattern of undefined", 0, "next,TypeError", (it) => { const [[a]] = it; });
steps("later pattern", 0, "next,TypeError", (it) => { let [a, b, { c }] = it; });
steps("pattern in rest", 1, "next,next,TypeError", (it) => { const [...[a, { b }]] = it; });
steps("default that throws", 0, "next,failed", (it) => { const [a = fail()] = it; });

// An error before the end closes it, whatever `return` does.
steps("error before the end", 1, "next,return,TypeError", (it) => { const [{ a: { b } }] = it; });
steps("return throws after an error", 1, "next,return,TypeError",
  (it) => { const [{ a: { b } }] = it; }, { return: fail });
steps("return gives no object after an error", 1, "next,return,TypeError",
  (it) => { const [{ a: { b } }] = it; }, { return: () => 1 });

// Without an error, `return` may throw and has to give an object.
steps("return throws", 1, "next,return,failed", (it) => { const [a] = it; }, { return: fail });
steps("return gives no object", 1, "next,return,TypeError",
  (it) => { const [a] = it; }, { return: () => 1 });
steps("return gives no object, assignment", 1, "next,return,TypeError",
  (it) => { let a; [a] = it; }, { return: () => 1 });
steps("return gives no object, empty", 1, "return,TypeError",
  (it) => { const [] = it; }, { return: () => 1 });

// Errors of the iterator itself.
steps("next throws", 1, "next,failed", (it) => { const [a] = it; }, { next: fail });
steps("next gives no object", 1, "next,TypeError", (it) => { const [a] = it; }, { next: () => 1 });
steps("done throws", 1, "next,failed",
  (it) => { const [a] = it; }, { next: () => ({ get done() { fail(); } }) });
steps("value throws", 1, "next,failed",
  (it) => { const [a] = it; }, { next: () => ({ get value() { fail(); } }) });

// Patterns in patterns: each closes its own iterator.
steps("inner pattern", 1, "next,return", (it) => { const [[a], b] = [it]; });
steps("inner pattern, done", 0, "next", (it) => { const [[a, b], c] = [it]; });
steps("inner pattern, error", 1, "next,return,TypeError", (it) => { const [[{ a: { b } }]] = [it]; });
steps("inner pattern, error after the end", 0, "next,TypeError", (it) => { const [[{ a }]] = [it]; });
steps("inner pattern in an object", 1, "next,return,TypeError",
  (it) => { const { it: [{ a: { b } }] } = { it }; });
steps("inner pattern, return throws", 1, "next,return,failed",
  (it) => { const [[a]] = [it]; }, { return: fail });
{
  const log = [];
  const inner = (function* () { try { yield {}; } finally { log.push("inner closed"); } })();
  const outer = (function* () { try { yield inner; } finally { log.push("outer closed"); } })();
  try { const [[{ a: { b } }]] = outer; } catch (error) { log.push(error.name); }
  equal("all patterns around an error close", log.join(), "inner closed,outer closed,TypeError");
}

// Array iterators
const prototype = Object.getPrototypeOf([][Symbol.iterator]());
const withMethod = (name, value, f) => {
  const before = Object.getOwnPropertyDescriptor(prototype, name);
  Object.defineProperty(prototype, name, { value, configurable: true, writable: true });
  try {
    return f();
  } finally {
    if (before) Object.defineProperty(prototype, name, before);
    else delete prototype[name];
  }
};
const closed = (f) => {
  const log = [];
  withMethod("return", function () {
    log.push(Object.getPrototypeOf(this) === prototype ? "return" : "wrong this");
    log.push(this.next().value);
    return {};
  }, f);
  return log.join();
};
equal("array", closed(() => { const [a] = [1, 2]; }), "return,2");
equal("array, done", closed(() => { const [a, b, c] = [1, 2]; }), "");
equal("array, assignment", closed(() => { let a; [a] = [1, 2]; }), "return,2");
equal("array, for", closed(() => { for (const a of [1, 2, 3]) if (a > 1) break; }), "return,3");
equal("array, not called by a loop to the end", closed(() => { for (const a of [1, 2]); }), "");
equal("array, yield*", closed(() => {
  const generator = (function* () { yield* [1, 2]; })();
  generator.next();
  generator.return();
}), "return,2");
Array.prototype.return = Array.prototype.throw = () => { throw new Error("not an iterator method"); };
for (const a of [1, 2]) break;
{
  const generator = (function* () { yield* [1, 2]; })();
  generator.next();
  let name;
  try { generator.throw(5); } catch (error) { name = error.name; }
  equal("yield* without throw", name, "TypeError");
}
delete Array.prototype.return;
delete Array.prototype.throw;
equal("yield* with throw", withMethod("throw", (v) => ({ done: true, value: v + 1 }), () => {
  const generator = (function* () { return yield* [1, 2]; })();
  generator.next();
  return generator.throw(5).value;
}), 6);
const twice = () => {
  let count = 0;
  return () => ({ done: ++count > 2, value: count * 10 });
};
const changed = (f) => withMethod("next", twice(), f);
equal("changed next, pattern", changed(() => { const [a, b] = [1, 2, 3]; return a + b; }), 30);
equal("changed next, for", changed(() => {
  let sum = 0;
  for (const a of [1, 2, 3]) sum += a;
  return sum;
}), 30);
equal("changed next, spread", changed(() => [...[1, 2, 3]].join()), "10,20");
equal("changed next, call", changed(() => Math.max(...[1, 2, 3])), 20);
equal("changed next, Set", changed(() => new Set([1, 2, 3]).size), 2);
equal("changed next, Array.from", changed(() => Array.from([1, 2, 3]).join()), "10,20");
equal("afterwards", [...[1, 2, 3]].join(), "1,2,3");
