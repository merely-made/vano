// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

function assertEquals(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(`${message}: expected ${expected}, got ${actual}`);
  }
}

// The arguments object exists for every place that can name it.
assertEquals(
  (function () {
    let x;
    ({ [arguments[0]]: x } = { a: 1 });
    return x;
  })("a"),
  1,
  "computed key of an assignment pattern",
);
assertEquals(
  (function () {
    const target = {};
    ({ ...target[arguments[0]] } = { b: 2 });
    return target.a.b;
  })("a"),
  2,
  "rest target of an assignment pattern",
);
assertEquals(
  (function (...[x = arguments.length]) {
    return x;
  })(undefined, 0),
  2,
  "default value in a rest parameter",
);
assertEquals(
  (function () {
    return ((...[x = arguments[0]]) => x)();
  })(3),
  3,
  "default value in a rest parameter of an arrow function",
);
assertEquals(
  (function () {
    const [...[x = arguments[0]]] = [];
    return x;
  })(4),
  4,
  "default value in the rest element of a binding pattern",
);

// Assigning to arguments changes the function's own variable.
(function () {
  arguments = 1;
})();
(function () {
  [arguments] = [1];
})();
(function () {
  ({ arguments } = { arguments: 1 });
})();
(function () {
  ({ a: arguments } = { a: 1 });
})();
(function () {
  ({ ...arguments } = {});
})();
(function () {
  arguments++;
})();
(function () {
  for (arguments of [1]);
})();
(function () {
  for (arguments in { a: 1 });
})();
(function () {
  (() => {
    arguments = 1;
  })();
})();
assertEquals("arguments" in globalThis, false, "no global was made");
assertEquals(
  (function () {
    arguments = 4;
    return arguments;
  })(),
  4,
  "assigned value",
);

// An eval outside of a method can't use super, also not in an arrow function.
for (const source of [
  "() => super.x",
  "() => { super.x }",
  "(a = super.x) => a",
  "(...[a = super.x]) => a",
  "() => () => super.x",
  "() => super()",
]) {
  let error;
  try {
    (0, eval)(source);
  } catch (e) {
    error = e;
  }
  assertEquals(error instanceof SyntaxError, true, source);
}
