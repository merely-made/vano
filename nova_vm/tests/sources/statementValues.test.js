// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// The value of evaluated code is the value of its last statement that has one.

const cases = [
  // Declarations have no value.
  ["4; let x = 1;", 4],
  ["4; var x = 1;", 4],
  ["4; const { a, b: [c] } = { a: 1, b: [2] };", 4],
  ["4; class A {}", 4],
  ["4; class A { static { 5; let x = 1; } }", 4],
  ["4; function f() {}", 4],
  ["4; ; debugger;", 4],
  ["let x = 1;", undefined],
  ["class A {}", undefined],
  ["var x = 5; x; var y = x;", 5],
  ["void 0; let x = 1;", undefined],
  // Neither have blocks that contain nothing else.
  ["4; { let x = 1; }", 4],
  ["4; { class A {} }", 4],
  ["4; { function f() {} }", 4],
  ["4; { using x = null; }", 4],
  ["4; { 5; let x = 1; { let y = 2; } }", 5],
  ["{ 5; using x = null; }", 5],
  ["{ using x = null; }", undefined],
  ["4; { { 5; } const f = () => x; let x = 1; f(); { 6; } class A {} }", 6],
  // A statement that chooses always has one.
  ["4; if (true) { let x = 1; }", undefined],
  ["4; if (true) { class A {} }", undefined],
  ["4; if (true) { function f() {} }", undefined],
  ["4; if (false) 5;", undefined],
  ["4; if (true) { 5; let x = 1; }", 5],
  ["4; while (false);", undefined],
  ["4; do { let x = 1; } while (false)", undefined],
  ["do { 5; let x = 1; } while (false)", 5],
  ["for (let i = 0; i < 3; i++) { i; let x = 7; }", 2],
  ["for (const x of [1, 2]) { x * 2; class A {} }", 4],
  ["for (const x in { a: 1, b: 2 }) { x; const y = 1; }", "b"],
  ["4; with ({}) { let x = 1; }", undefined],
  ["4; with ({}) { 5; let x = 1; }", 5],
  ["switch (1) { case 1: 6; let x = 2; }", 6],
  ["switch (1) { case 1: 6; case 2: let x = 2; break; }", 6],
  ["switch (1) { case 1: 6; case 2: 7; let x = 2; break; }", 7],
  ["4; switch (1) { case 1: class A {} }", undefined],
  ["4; try { 5; let x = 1; } finally { 6; let y = 2; }", 5],
  ["4; try { 5; throw 1; } catch { let x = 3; }", undefined],
  ["4; try { throw 1; } catch { 7; let x = 3; }", 7],
  // Leaving statements early
  ["a: { 3; let x = 1; break a; }", 3],
  ["4; a: { let x = 1; break a; }", 4],
  ["4; a: { let x = 1; break a; 5; } let y = 2;", 4],
  ["4; a: { class A {} break a; } class B {}", 4],
  ["a: { class A {} break a; }", undefined],
  ["a: { 7; { 8; let x = 1; { class A {} break a; } } }", 8],
  ["4; a: b: { { let x = 1; break a; } }", 4],
  ["a: with ({}) { 5; let x = 1; break a; }", 5],
  ["4; a: with ({}) { let x = 1; break a; }", undefined],
  ["do { 5; let x = 1; continue; } while (false)", 5],
  ["do { 5; class A {} break; } while (true)", 5],
  ["a: do { 5; do { let x = 1; continue a; } while (true); } while (false)", undefined],
  ["do { try { 39; let x = 1; } finally { 42; let y = 1; break; } } while (false)", 42],
  ["do { try { 39; } finally { let x = 1; break; } } while (false)", undefined],
  ["4; b: { 5; using x = { [Symbol.dispose]() { return 6; } }; break b; }", 5],
  // Directives are statements with a value.
  ["'use strict'; let x = 1;", "use strict"],
  ["'one'; 'two'; function f() {}", "two"],
  ["'one'; {}", "one"],
  ["'one'; if (true) {}", undefined],
  ["'one'", "one"],
];
const wrong = [];
for (const [text, expected] of cases) {
  let value;
  try { value = (0, eval)(`{ ${text} }`); } catch (error) { value = error; }
  // A directive in a block is an ordinary statement; it changes nothing here.
  if (value !== expected) wrong.push(`{ ${text} }: ${String(value)}`);
  try { value = eval(text); } catch (error) { value = error; }
  if (value !== expected) wrong.push(`${text}: ${String(value)}`);
}
if (wrong.length > 0) throw new Error(wrong.join("\n"));
