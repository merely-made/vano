// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// `using` declarations dispose of their values when their scope ends.

let log = [];
const wrong = [];
/// The test runs once more with a function that collects garbage.
const collect = globalThis.collect ?? (() => {});
function check(name, expected) {
  const result = log.join(" ");
  if (result !== expected) wrong.push(`${name}: ${result} instead of ${expected}`);
  log = [];
}
/// A value that writes down when it is disposed of.
const r = (name, error) => ({
  name,
  [Symbol.dispose]() { collect(); log.push(`-${name}`); if (error) throw error; },
});
/// The errors in a SuppressedError, from the newest to the oldest.
function chain(error) {
  const names = [];
  while (error instanceof SuppressedError) { names.push(error.error); error = error.suppressed; }
  return [...names, error].map(String).join(",");
}

// The last declared value goes first, and null and undefined are skipped.
{ using a = r("a"), b = null, c = r("c"); using d = undefined, e = r("e"); log.push("body", a.name, b, d); }
check("order", "body a   -e -c -a");
{ using a = r("a"); { using b = r("b"); } log.push("between"); }
check("nested", "-b between -a");
(function () { using a = r("a"); log.push("body"); })();
check("function body", "body -a");
class Static { static { using a = r("a"); log.push("static"); } static { log.push("next"); } }
check("static block", "static -a next");

// Every way out of the scope
log.push((() => { using a = r("a"); return log.push("return"); })());
check("return", "return -a 1");
try { using a = r("a"); throw "thrown"; } catch (error) { log.push(error); }
check("throw", "-a thrown");
for (let i = 0; i < 4; i++) { using a = r(i); if (i === 1) continue; if (i === 2) break; log.push(`end ${i}`); }
check("continue and break", "end 0 -0 -1 -2");
outer: { using a = r("a"); { using b = r("b"); break outer; } }
check("labelled break", "-b -a");
(() => { try { using a = r("a"); return; } finally { log.push("finally"); } })();
check("finally", "-a finally");
(() => { using a = r("a"); try { return log.push("return"); } finally { log.push("finally"); } })();
check("finally inside", "return finally -a");
function* generate() { using a = r("a"); collect(); yield 1; collect(); yield 2; }
for (const value of generate()) { log.push(value); break; }
check("generator left early", "1 -a");
log.push(...generate());
check("generator", "-a 1 2");

// Loops
for (using a = r("a"), b = r("b"); log.length < 2; ) log.push("round");
check("for", "round round -b -a");
for (using a of [r("a"), null, r("c")]) log.push(a ? a.name : "null");
check("for-of", "a -a null c -c");
for (using a of [r("a"), r("b")]) { using c = r("c"); if (a.name === "a") continue; break; }
check("for-of with a second scope", "-c -a -c -b");
{
  const iterable = { [Symbol.iterator]() { return { next: () => ({ done: false, value: r("a") }), return() { log.push("closed"); return {}; } }; } };
  for (using a of iterable) break;
  check("the value goes before the iterator", "-a closed");
  try { for (using a of { [Symbol.iterator]() { return { next: () => ({ done: false, value: 1 }), return() { log.push("closed"); return {}; } }; } }); } catch (error) { log.push(error.name); }
  check("a value that can't be disposed of closes the iterator", "closed TypeError");
}
switch (1) { default: { using a = r("a"); log.push("case"); } }
check("switch", "case -a");
{
  const functions = [];
  for (using a of [r("a"), r("b")]) functions.push(() => a.name);
  log.push(...functions.map((f) => f()));
  check("closures", "-a -b a b");
}

// Errors: the newest one carries the others.
try { using a = r("a", "one"), b = r("b", "two"); throw "three"; } catch (error) { log.push(chain(error)); }
check("errors", "-b -a one,two,three");
try { using a = r("a", "one"), b = r("b"); } catch (error) { log.push(error); }
check("one error", "-b -a one");
for (const i of [1, 2]) { try { using a = r("a", "one"); break; } catch (error) { log.push(error, i); } }
check("an error replaces a break", "-a one 1 -a one 2");
log.push((() => { try { using a = r("a", "one"); return 1; } catch (error) { return error; } })());
check("an error replaces a return", "-a one");

// The method is read once, when the declaration is evaluated.
{
  const value = { get [Symbol.dispose]() { log.push("get"); return function () { log.push(this === value ? "call" : "wrong this value"); }; } };
  { using a = value; Object.defineProperty(value, Symbol.dispose, { value: null }); log.push("body"); }
  check("method", "get body call");
}
for (const value of [1, "text", {}, { [Symbol.dispose]: 1 }, true, Symbol()]) {
  try { using a = r("a"); using b = value; log.push("not reached"); } catch (error) { log.push(error.name); }
  check(`${String(value)} has no method`, "-a TypeError");
}
{ using a = Object.assign(() => {}, { [Symbol.dispose]() { log.push("function"); } }); }
check("functions", "function");

// The bindings are constants with a temporal dead zone.
try { using a = r("a"); a = 1; } catch (error) { log.push(error.name); }
check("constant", "-a TypeError");
try { b; using b = null; } catch (error) { log.push(error.name); }
check("before the declaration", "ReferenceError");
{ using named = Object.assign(function () {}, { [Symbol.dispose]() {} }), arrow = null; log.push(named.name); }
check("name of a function", "");

// The word is a name everywhere else.
{
  var using = [1, 2], x = 1;
  using[x] = 5; using
  let y = using; log.push(using.length, y[1]);
  for (using of [3, 4]); log.push(using);
  for (using in { key: 1 }); log.push(using);
  for (var of = 0; of < 1; of++); log.push(of);
}
check("names", "2 5 4 key 1");

// These are errors in the text.
for (const text of [
  "using a = null;", "{ using a; }", "{ using {} = null; }", "{ using [] = null; }", "{ using a = null, b; }",
  "for (using a in {}) {}", "for (using a; ;) {}", "if (true) using a = null;", "switch (1) { case 1: using a = null; }",
  "{ using a = null; let a; }", "{ using let = null; }", "function f() { await using a = null; }",
]) {
  try { new Function(text === "using a = null;" ? "" : text); if (text === "using a = null;") (0, eval)(text); log.push("no error"); } catch (error) { log.push(error.name); }
  check(text, "SyntaxError");
}

if (wrong.length > 0) throw new Error(wrong.join("\n"));
