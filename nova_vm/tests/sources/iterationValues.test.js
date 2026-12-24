// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

// The property `value` of an iteration result is only read when the standard
// asks for it: not for the gaps in array patterns, and not for the last result
// of a loop.

globalThis.asyncOutcome = "still running";

let lines = [];

function assertLines(expected, message) {
  const actual = lines.join(" ");
  lines = [];
  if (actual !== expected) {
    throw new Error(`${message}: got "${actual}", expected "${expected}"`);
  }
}

function source(symbol, count, last) {
  return {
    [symbol]() {
      let index = 0;
      return {
        next() {
          const value = index++;
          lines.push("next");
          return {
            get done() {
              lines.push("done");
              return value >= count;
            },
            get value() {
              lines.push("value");
              if (value >= count && last === undefined) {
                throw new RangeError("the value of the last result");
              }
              return value >= count ? last : value;
            },
          };
        },
        return() {
          lines.push("return");
          return {};
        },
      };
    },
  };
}
const numbers = (count, last) => source(Symbol.iterator, count, last);
const promised = (count, last) => source(Symbol.asyncIterator, count, last);

// Gaps in patterns.
{
  const [, a] = numbers(3);
  assertLines("next done next done value return", "a gap in a declaration");
  const [, , b = a, ,] = numbers(3);
  assertLines(
    "next done next done next done value next done",
    "several gaps in a declaration",
  );
  if (a !== 1 || b !== 2) throw new Error(`the values: ${a}, ${b}`);

  let c;
  [, c] = numbers(3);
  assertLines("next done next done value return", "a gap in an assignment");
  [, ...[c]] = numbers(3);
  assertLines(
    "next done next done value next done value next done",
    "a gap before the rest",
  );
  if (c !== 1) throw new Error(`the first of the rest: ${c}`);
  [, , ,] = numbers(1);
  assertLines("next done next done", "gaps after the end");
  [,] = numbers(3);
  assertLines("next done return", "only a gap");

  // With a pattern inside, the simple form of array patterns isn't used.
  const [, { constructor }, , [d] = [constructor]] = numbers(3);
  assertLines(
    "next done next done value next done next done",
    "gaps beside other patterns",
  );
  if (d !== Number) throw new Error("the default value hasn't been used");
}

// Loops.
for (const value of numbers(2)) lines.push(value);
assertLines("next done value 0 next done value 1 next done", "for-of");

// The value of yield* is the value of the last result.
{
  const generator = (function* () {
    lines.push(yield* numbers(1, "end"));
  })();
  generator.next();
  generator.next();
  assertLines("next done next done value end", "yield*");
}

async function main() {
  for await (const value of promised(2)) lines.push(value);
  assertLines("next done value 0 next done value 1 next done", "for await");

  // An ordinary iterator is wrapped, and the wrapper reads all values.
  for await (const value of numbers(2, "end")) lines.push(value);
  assertLines(
    "next done value 0 next done value 1 next done value",
    "for await with an ordinary iterator",
  );

  const generator = (async function* () {
    lines.push(yield* promised(1, "end"));
  })();
  await generator.next();
  await generator.next();
  assertLines(
    "next done value next done value end",
    "yield* in an async generator",
  );

  // A return that the inner iterator answers with a last result.
  for (const make of [
    function* (inner) {
      yield* inner;
    },
    async function* (inner) {
      yield* inner;
    },
  ]) {
    const inner = {
      [Symbol.iterator]() {
        return this;
      },
      [Symbol.asyncIterator]() {
        return this;
      },
      next: () => ({ value: 1, done: false }),
      return: (value) => ({
        get done() {
          lines.push("done");
          return true;
        },
        get value() {
          lines.push("value");
          return value + 1;
        },
      }),
    };
    const outer = make(inner);
    await outer.next();
    const { value, done } = await outer.return(1);
    lines.push(value, done);
    assertLines("done value 2 true", "return in yield*");

    delete inner.return;
    const other = make(inner);
    await other.next();
    const result = await other.return(1);
    lines.push(result.value, result.done);
    assertLines("1 true", "return in yield*, without a method");
  }
}

main().then(
  () => (asyncOutcome = "done"),
  (error) => (asyncOutcome = String(error)),
);
