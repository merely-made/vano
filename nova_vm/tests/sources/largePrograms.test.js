// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Functions with more constants, variables and elements than fit into 16 bits.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const COUNT = 66000;
const LAST = COUNT - 1;
const many = (f, separator = ",") => Array.from({ length: COUNT }, (_, index) => f(index)).join(separator);

const words = new Function(`return [${many((index) => `"word${index}"`)}]`)();
equal("words", words.length, COUNT);
equal("first word", words[0], "word0");
equal("last word", words[LAST], `word${LAST}`);
equal("different words", new Set(words).size, COUNT);
for (const length of [65534, 65535, 65536]) {
  equal("ones", new Function(`return [${"1,".repeat(length)}]`)().length, length);
}

const object = new Function(`return {${many((index) => `key${index}: ${index}`)}}`)();
equal("keys", Object.keys(object).length, COUNT);
equal("last key", object[`key${LAST}`], LAST);

equal(
  "variables",
  new Function(`${many((index) => `var v${index} = ${index}`, ";")}; return v0 + v${LAST};`)(),
  LAST,
);
equal(
  "functions",
  new Function(`return [${many((index) => `() => ${index}`)}]`)()[LAST](),
  LAST,
);
equal(
  "properties",
  new Function("o", `return [${many((index) => `o.p${index}`)}]`)({ [`p${LAST}`]: "last" })[LAST],
  "last",
);
equal(
  "jumps",
  new Function("n", `switch (n) { ${many((index) => `case ${index}: return "case ${index}";`, "")} }`)(LAST),
  `case ${LAST}`,
);
equal(
  "arguments",
  new Function("f", `return f(${many((index) => index)})`)((...list) => list.length + list[LAST]),
  COUNT + LAST,
);
equal(
  "arguments with a spread",
  new Function("f", `return f(...[1, 2], ${many((index) => index)})`)((...list) => list.length + list[LAST + 2]),
  COUNT + 2 + LAST,
);

// More than 255 parameters.
for (const count of [255, 256, 300, 70000]) {
  const f = new Function(Array.from({ length: count }, (_, index) => `p${index}`).join(), `return p${count - 1};`);
  equal("length", f.length, count);
  equal("bound length", f.bind(null, 1).length, count - 1);
  equal("last parameter", f(...Array.from({ length: count }, (_, index) => index)), count - 1);
}

// Loops that leave from the middle of an iterator step, after more code than 16
// bits can count.
const long = "n += 1;".repeat(20000);
equal(
  "yield*",
  new Function(`
    function* outer() { let n = 0; ${long} n += yield* inner(); return n; }
    function* inner() { yield 1; yield 2; return 3; }
    return [...outer()].join() + "/" + outer().next().value;
  `)(),
  "1,2/1",
);
const delegate = (methods) => new Function("methods", `
  return function* () {
    let n = 0; ${long}
    n += yield* { __proto__: methods, [Symbol.iterator]() { return this; }, next: () => ({ value: n, done: false }) };
    return n;
  }();
`)(methods);
const step = (generator, method, value) => {
  equal("before", generator.next().value, 20000);
  try {
    const { value: result, done } = generator[method](value);
    return `${result} ${done}`;
  } catch (error) {
    return error.name;
  }
};
equal("return", step(delegate({}), "return", 5), "5 true");
equal("return method", step(delegate({ return: (value) => ({ value: value + 1, done: true }) }), "return", 5), "6 true");
equal("return method goes on", step(delegate({ return: (value) => ({ value, done: false }) }), "return", 5), "5 false");
equal("throw", step(delegate({}), "throw", 5), "TypeError");
equal("throw method", step(delegate({ throw: (value) => ({ value, done: true }) }), "throw", 5), "20005 true");

// The same for asynchronous iterators, also in a function with so many names
// that instructions need more room.
globalThis.asyncOutcome = "waiting";
const steps = (methods) => ({
  __proto__: methods,
  n: 0,
  [Symbol.asyncIterator]() { return this; },
  async next() { this.n += 1; return { value: this.n, done: this.n > 3 }; },
});
(async () => {
  for (const [what, before] of [["long", long], ["names", `${many((index) => `n += o.p${index}`, ";")};`]]) {
    const loop = new Function("iterator", "how", "o", `
      return (async () => {
        let n = 0;
        ${before}
        n = 0;
        for await (const value of iterator) {
          n += value;
          if (how === "break") break;
          if (how === "return") return n + 1;
        }
        return n;
      })();
    `);
    const o = new Proxy({}, { get: () => 1 });
    let closed = 0;
    const closing = { async return() { closed += 1; return {}; } };
    equal(`${what}: to the end`, await loop(steps(closing), "", o), 6);
    equal(`${what}: closed at the end`, closed, 0);
    equal(`${what}: break`, await loop(steps(closing), "break", o), 1);
    equal(`${what}: closed by a break`, closed, 1);
    equal(`${what}: break without a method`, await loop(steps(null), "break", o), 1);
    equal(`${what}: return`, await loop(steps(closing), "return", o), 2);
    equal(`${what}: closed by a return`, closed, 2);
    equal(`${what}: return without a method`, await loop(steps(null), "return", o), 2);
    equal(
      `${what}: a wrong result`,
      await loop(steps({ async return() { return 1; } }), "break", o).catch((error) => error.name),
      "TypeError",
    );
  }
  asyncOutcome = "done";
})().catch((error) => { asyncOutcome = String(error); });
