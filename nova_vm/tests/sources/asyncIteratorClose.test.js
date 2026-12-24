// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

globalThis.asyncOutcome = "still running";

function assertSame(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(`${message}: got ${actual}, expected ${expected}`);
  }
}

const lines = [];

function source(finish) {
  let count = 0;
  return {
    [Symbol.asyncIterator]() {
      return {
        next() {
          return { value: count++, done: count > 3 };
        },
        return() {
          lines.push("return");
          return finish();
        },
      };
    },
  };
}

async function leave(finish) {
  for await (const value of source(finish)) {
    lines.push(value);
    break;
  }
  lines.push("after");
}

async function giveBack(finish) {
  for await (const value of source(finish)) {
    return "value " + value;
  }
}

async function fail(finish) {
  for await (const value of source(finish)) {
    throw new RangeError("body " + value);
  }
}

async function nested(finish) {
  outer: for (const name of ["a", "b"]) {
    for await (const value of source(finish)) {
      lines.push(name + value);
      continue outer;
    }
  }
}

async function* delegate(finish) {
  yield* source(finish);
}

const results = {
  "a plain object": () => ({}),
  "a promise": () => Promise.resolve({}),
  "a thenable": () => ({
    then(resolve) {
      lines.push("then");
      resolve({});
    },
  }),
};

const errors = {
  "a number": [() => 1, "TypeError"],
  "a promise of a number": [() => Promise.resolve(1), "TypeError"],
  "a rejected promise": [
    () => Promise.reject(new SyntaxError("close")),
    "SyntaxError",
  ],
  "a throwing function": [
    () => {
      throw new SyntaxError("close");
    },
    "SyntaxError",
  ],
  "a promise without a constructor": [
    () =>
      Object.defineProperty(Promise.resolve({}), "constructor", {
        get() {
          throw new SyntaxError("constructor");
        },
      }),
    "SyntaxError",
  ],
};

function nameOfError(error) {
  return error.name;
}

function take() {
  return lines.splice(0).join();
}

async function main() {
  for (const [name, finish] of Object.entries(results)) {
    const then = name === "a thenable" ? "return,then" : "return";
    await leave(finish);
    assertSame(take(), `0,${then},after`, `break, ${name}`);
    assertSame(await giveBack(finish), "value 0", `return, ${name}`);
    assertSame(take(), then, `return, ${name}`);
    assertSame(
      await fail(finish).catch(nameOfError),
      "RangeError",
      `throw, ${name}`,
    );
    assertSame(take(), then, `throw, ${name}`);
    await nested(finish);
    assertSame(take(), `a0,${then},b0,${then}`, `continue, ${name}`);
    const generator = delegate(finish);
    await generator.next();
    assertSame(
      await generator.throw("missing").catch(nameOfError),
      "TypeError",
      `an iterator without throw, ${name}`,
    );
    assertSame(take(), then, `an iterator without throw, ${name}`);
    assertSame(
      (await generator.next()).done,
      true,
      `the generator ends, ${name}`,
    );
  }

  for (const [name, [finish, expected]] of Object.entries(errors)) {
    assertSame(
      await leave(finish).catch(nameOfError),
      expected,
      `break, ${name}`,
    );
    assertSame(take(), "0,return", `break, ${name}`);
    assertSame(
      await giveBack(finish).catch(nameOfError),
      expected,
      `return, ${name}`,
    );
    assertSame(
      await fail(finish).catch(nameOfError),
      "RangeError",
      `throw, ${name}`,
    );
    assertSame(
      await nested(finish).catch(nameOfError),
      expected,
      `continue, ${name}`,
    );
    take();
    const generator = delegate(finish);
    await generator.next();
    assertSame(
      await generator.throw("missing").catch(nameOfError),
      expected,
      `an iterator without throw, ${name}`,
    );
    take();
  }

  await (async () => {
    for await (const value of source()) {
      if (value === 2) {
        lines.push("end");
      }
    }
  })();
  assertSame(
    take(),
    "end",
    "a loop that runs to its end doesn't close the iterator",
  );
}

main().then(
  () => {
    globalThis.asyncOutcome = "done";
  },
  (error) => {
    globalThis.asyncOutcome = String(error);
  },
);
