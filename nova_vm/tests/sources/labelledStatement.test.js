// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The end of a labelled statement can be reached with a break statement even
// if the statement itself never runs to its end.
// https://tc39.es/ecma262/#sec-labelled-statements

function assertEquals(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(
      `${message}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
}

const functionBodies = [
  // Statements that follow the labelled statement
  ["a: { break a; } return 1", 1],
  ["a: break a; return 1", 1],
  ["a: { b: { break a; } } return 1", 1],
  ["a: { b: { break b; } return 2; } return 1", 2],
  ["a: { if (n) break a; return 2; } return 1", 1],
  ["a: { if (!n) break a; return 2; } return 1", 2],
  ["a: { if (n) break a; throw 2; } return 1", 1],
  ["a: { n = 2; break a; n = 3; } n += 10; return n", 12],
  ["a: { let b = 2; n = () => b; break a; } return n()", 2],
  ["a: b: { break b; } return 1", 1],
  ["a: { try { break a; } finally { n = 2; } } return n", 2],
  ["a: { try { throw 2; } catch (e) { n = e; break a; } } return n", 2],
  ["a: { switch (n) { case 1: break a; default: return 2; } } return 1", 1],
  ["a: { return 2; } return 1", 2],
  ["a: { b: { return 2; } break a; } return 1", 2],

  // Statements around the labelled statement
  ["if (n) { a: { break a; } } else { n = 2; } return n", 1],
  ["if (!n) { n = 2; } else { a: { break a; } n = 3; } return n", 3],
  ["for (let i = 0; i < 2; i++) { a: { break a; } n++; } return n", 3],
  ["for (const x of [1, 2]) { a: { break a; } n += x; } return n", 4],
  ["for (const x in { a: 1 }) { a: { break a; } n += x; } return n", "1a"],
  ["do { a: { break a; } n++; } while (n < 5); return n", 5],
  ["try { a: { break a; } n = 2; } catch { n = 3; } return n", 2],
  ["try { a: { break a; } n = 2; } finally { n += 10; } return n", 12],
  ["switch (n) { case 1: a: { break a; } case 2: n += 10; } return n", 11],
  ["switch (n) { case 1: a: { break a; } break; default: n = 2; } return n", 1],
  ["{ { a: { break a; } } n = 2; } return n", 2],

  // Labelled loops
  ["a: for (;;) { b: { break a; } } return 1", 1],
  ["a: for (let i = 0; i < 2; i++) { b: { continue a; } n = 5; } return n", 1],
  ["a: { for (;;) { break a; } } return 1", 1],
];

for (const [body, expected] of functionBodies) {
  assertEquals(new Function("n", body)(1), expected, body);
}

{
  const results = [];
  function* generator() {
    a: { yield 1; break a; }
    yield 2;
  }
  for (const value of generator()) results.push(value);
  assertEquals(results.join(), "1,2", "generator");
}

// Completion values
assertEquals(eval("1; a: { 2; break a; }"), 2, "value of the block");
assertEquals(eval("1; a: { break a; }"), 1, "no value");
assertEquals(eval("1; a: { 2; break a; } 3;"), 3, "value after the block");

// The top level of a script
// Note: this runs as a script of its own, because a fault here would also drop
// the check that follows.
assertEquals(
  (0, eval)("let reached = false; top: { break top; } reached = true; reached"),
  true,
  "top level",
);
