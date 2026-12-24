// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

const same = (actual, expected, about) => {
  if (!Object.is(actual, expected))
    throw new Error(`${about}: ${String(actual)}, not ${String(expected)}`);
};
const collect = () => {
  for (let i = 0; i < 4; i++) new ArrayBuffer(4_000_000);
};
const site = (strings) => strings;

// One place in the source gives one template object, whichever function runs it.
{
  const make = () => () => site`a${1}b`;
  const first = make()();
  same(make()(), first, "two closures");
  collect();
  same(make()(), first, "after a collection");
  const methods = () => ({
    method: () => site`m`,
    *generator() {
      yield site`g`;
    },
    get accessor() {
      return site`x`;
    },
  });
  const [one, two] = [methods(), methods()];
  same(one.method(), two.method(), "method");
  same(one.generator().next().value, two.generator().next().value, "generator");
  same(one.accessor, two.accessor, "accessor");
  same(one.method() === one.accessor, false, "two places");
  const classes = () =>
    class {
      field = site`f`;
      static made = site`s`;
      constructor() {
        this.own = site`c`;
      }
    };
  const [A, B] = [classes(), classes()];
  same(A.made, B.made, "static field");
  same(new A().field, new B().field, "field");
  same(new A().own, new B().own, "constructor");
  const seen = new Set();
  for (let i = 0; i < 3; i++) {
    try {
      if (i === 1) throw i;
      seen.add(site`t`);
    } catch {
      seen.add(site`u`);
    } finally {
      seen.add(site`v`);
    }
  }
  same(seen.size, 3, "a loop");
  same(site`a` === site`a`, false, "equal texts at two places");
}

// Each script has places of its own.
{
  const run = () => (0, eval)("(strings => strings)`e`");
  same(run() === run(), false, "eval");
  const made = () => new Function("tag", "return () => tag`e`")(site);
  same(made()() === made()(), false, "Function");
  const one = made();
  same(one(), one(), "one function");
}

// The template object is frozen, and is its own key in a WeakMap.
{
  const cache = new WeakMap();
  let prepared = 0;
  const mark = (strings, ...values) => {
    if (!cache.has(strings)) cache.set(strings, ++prepared);
    return `${cache.get(strings)}:${strings.raw.join("|")}:${values}`;
  };
  const row = (item) => mark`<li>${item}</li>`;
  const list = (items) => mark`<ul>${items.map((item) => row(item))}</ul>`;
  same(list([1, 2]), "2:<ul>|</ul>:1:<li>|</li>:1,1:<li>|</li>:2", "first");
  collect();
  const later = [3, 4].map((item) => ((x) => mark`<b>${x}</b>`)(item));
  same(later.join(), "3:<b>|</b>:3,3:<b>|</b>:4", "arrow in a loop");
  same(prepared, 3, "each place is prepared once");
  same(Object.isFrozen(site`z`), true, "frozen");
}

// Closures from one place share their code, but not what they close over.
{
  const adders = Array.from({ length: 50 }, (_, i) => (x) => x + i);
  same(
    adders.reduce((sum, add) => add(sum), 0),
    1225,
    "arrows",
  );
  const counters = [1, 2, 3].map((start) => {
    let count = start;
    return function () {
      return (count += arguments.length);
    };
  });
  counters[0](0, 0);
  counters[2](0);
  collect();
  same(counters.map((counter) => counter()).join(), "3,2,4", "functions");
  const recursive = (depth) => {
    const inner = () => (depth === 0 ? 0 : 1 + recursive(depth - 1));
    return inner();
  };
  same(recursive(12), 12, "recursion");
  const keyed = ["a", "b"].map((name) => ({
    [name]() {
      return super.toString === Object.prototype.toString && name;
    },
  }));
  same(keyed[0].a() + keyed[1].b(), "ab", "methods with super");
  let texts = "";
  for (const strict of [false, true])
    texts += new Function(
      `${strict ? "'use strict';" : ""} return (function () { return typeof this; })()`,
    )();
  same(texts, "objectundefined", "strictness");
}
