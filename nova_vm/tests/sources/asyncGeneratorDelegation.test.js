// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

// What `return` does to an async generator that is waiting in `yield*`.

globalThis.asyncOutcome = "still running";

function equal(what, actual, expected) {
  if (actual !== expected) {
    throw new Error(`${what}: ${actual} instead of ${expected}`);
  }
}

// An async generator that waits in `yield*` for an iterator with the given
// methods.
async function start(methods) {
  const iterator = {
    [Symbol.asyncIterator]() {
      return this;
    },
    next: () => ({ value: "first", done: false }),
  };
  Object.defineProperties(iterator, Object.getOwnPropertyDescriptors(methods));
  const generator = (async function* () {
    yield* iterator;
  })();
  equal("first value", (await generator.next()).value, "first");
  return generator;
}

async function outcome(promise) {
  try {
    const { value, done } = await promise;
    const kind = value instanceof Promise ? "promise of " : "";
    return `${kind}${await value} ${done}`;
  } catch (error) {
    return `threw ${error instanceof Error ? error.name : error}`;
  }
}

async function test() {
  // The value is awaited once for the generator, and a second time if the
  // iterator has no `return`.
  const events = [];
  const waiting = await start({
    get return() {
      events.push("get return");
      return undefined;
    },
  });
  waiting.return({
    get then() {
      events.push("get then");
      return undefined;
    },
  });
  events.push("later");
  await undefined;
  equal("order", events.join(), "get then,later,get return,get then");

  // The iterator gets the value that was awaited. What it returns is handed
  // on as it is.
  let received;
  let generator = await start({
    return(value) {
      received = value;
      return { value: Promise.resolve("inner"), done: true };
    },
  });
  equal(
    "returned promise",
    await outcome(generator.return(Promise.resolve("outer"))),
    "promise of inner true",
  );
  equal("received value", received, "outer");
  equal("afterwards", await outcome(generator.next()), "undefined true");

  // The iterator may go on.
  generator = await start({
    return: (value) => ({ value: `not ${value}`, done: false }),
  });
  equal(
    "refused return",
    await outcome(generator.return(Promise.resolve("yet"))),
    "not yet false",
  );
  equal("next value", await outcome(generator.next()), "first false");

  // A promise that is rejected turns the return into a throw.
  generator = await start({
    return: () => ({ value: "return", done: true }),
    throw: (error) => ({ value: `caught ${error}`, done: false }),
  });
  equal(
    "rejected promise",
    await outcome(generator.return(Promise.reject("reason"))),
    "caught reason false",
  );
  equal("after the throw", await outcome(generator.next()), "first false");
  let closed = 0;
  generator = await start({
    return() {
      closed++;
      return {};
    },
  });
  equal(
    "rejected promise without throw",
    await outcome(generator.return(Promise.reject("reason"))),
    "threw TypeError",
  );
  equal("closed", closed, 1);

  // Iterators that aren't async.
  const numbers = (async function* () {
    try {
      yield* [1, 2, 3];
    } finally {
      yield "finally";
    }
  })();
  const results = [
    await outcome(numbers.next()),
    await outcome(numbers.return(Promise.resolve("early"))),
    await outcome(numbers.next()),
    await outcome(numbers.next()),
  ];
  equal(
    "array",
    results.join(),
    "1 false,finally false,early true,undefined true",
  );
}

test().then(
  () => (asyncOutcome = "done"),
  (error) => (asyncOutcome = String(error)),
);
