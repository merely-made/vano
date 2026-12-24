// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// A with statement looks names up in its object first.

const wrong = [];
function check(name, test, expected) {
  let result;
  try { result = JSON.stringify(test()); } catch (error) { result = `${error.name}`; }
  if (typeof expected !== "string") expected = JSON.stringify(expected);
  if (result !== expected) wrong.push(`${name}: ${result} instead of ${expected}`);
}

check("reading", function () { with ({ a: 1, b: 2 }) { return a + b; } }, 3);
check("writing", function () { const o = { a: 1 }; let b = 0; with (o) { a = 5; b = 6; } return [o, b]; }, [{ a: 5 }, 6]);
check("updating", function () { const o = { a: 1, b: null }; with (o) { a++; ++a; a += 5; b ??= a; } return o; }, { a: 8, b: 8 });
check("typeof and delete", function () { const o = { a: 1 }; with (o) { return [typeof a, typeof b, delete a, "a" in o]; } }, ["number", "undefined", true, false]);
check("nested", function () { with ({ a: 1, b: 1 }) with ({ b: 2 }) return [a, b]; }, [1, 2]);
check("primitives", function () { with ("abc") return [length, charAt(1)]; }, [3, "b"]);
check("null", function () { with (null) { return 1; } }, "TypeError");
check("undefined", function () { with (undefined) { return 1; } }, "TypeError");

// The object is the this value of the functions that are found in it.
check("calls", function () { const o = { f() { return this === o; } }; with (o) return [f(), f?.(), (f)(), f``]; }, [true, true, true, true]);
check("other calls", function () { "use strict"; return new Function("f", "with ({}) return f();")(function () { "use strict"; return this === undefined; }); }, true);
check("constructors", function () { with ({ C: class { a = 1; } }) return new C(); }, { a: 1 });

// Variables of the function are found behind the object.
check("var", function () { const o = { a: 1 }; with (o) { var a = 5, b = 6; } return [o, a === undefined, b]; }, [{ a: 5 }, true, 6]);
check("var without initializer", function () { const o = { a: 1 }; with (o) { var a; } return [o, a === undefined]; }, [{ a: 1 }, true]);
check("var pattern", function () { const o = { a: 1, b: 2 }; with (o) { var { a, c } = { a: 7, c: 8 }, [b] = [9]; } return [o, a === undefined, b === undefined, c]; }, [{ a: 7, b: 9 }, true, true, 8]);
check("var of a loop", function () { const o = { k: 0 }; with (o) { for (var k in { x: 1, y: 2 }); } return [o, k === undefined]; }, [{ k: "y" }, true]);
check("let", function () { const o = { a: 1 }; with (o) { let a = 5; a++; return [o, a]; } }, [{ a: 1 }, 6]);
check("parameters", function (a, b) { with ({ b: 1 }) { a = 3; b = 4; } return [a === 3, b === undefined, arguments.length]; }, [true, true, 0]);
check("arguments", function () { with ({ arguments: 5 }) return arguments; }, 5);
check("the real arguments", function () { with ({}) return arguments.length; }, 0);
check("catch parameters", function () { try { throw 1; } catch (e) { with ({ e: 2 }) return e; } }, 2);
check("uninitialized", function () { with ({}) { return x; } let x = 1; }, "ReferenceError");
check("hidden by the object", function () { with ({ x: 5 }) { return x; } let x = 1; }, 5);
check("constants", function () { const x = 1; with ({}) { x = 2; } }, "TypeError");
check("functions of a block", function () { const o = { f: 1 }; with (o) { function f() {} } return [o, typeof f]; }, [{ f: 1 }, "function"]);
check("globals", function () { with ({ Math: { PI: 3 } }) return [Math.PI, typeof Object]; }, [3, "function"]);

// So are the names of functions, classes and evaluated code inside.
check("closures", function () { const o = { a: 1 }, f = []; with (o) { f.push(() => a++, function () { "use strict"; return ++a; }); } return [f[0](), f[1](), o]; }, [1, 3, { a: 3 }]);
check("closures of a loop", function () { const f = []; for (let i = 0; i < 3; i++) with ({ j: i * 2 }) f.push(() => i + j); return f.map((g) => g()); }, [0, 3, 6]);
check("classes", function () { const o = { a: 1, B: class { get b() { return 3; } } }; with (o) { class C extends B { a = a; } return [new C().a, new C().b]; } }, [1, 3]);
check("eval", function () { const o = { a: 1 }; with (o) { eval("a = 3; var a = 4, b = 5;"); } return [o, a === undefined, b]; }, [{ a: 4 }, true, 5]);
check("generators", function () { function* g() { with ({ a: 1 }) { yield a; yield a + 1; } } return [...g()]; }, [1, 2]);
check("methods", function () { return { m() { with ({ toString: 1 }) return typeof super.toString === "function"; } }.m(); }, true);

// Leaving the statement leaves its scope.
check("exceptions", function () { const x = 1; try { with ({ x: 2 }) throw x; } catch (e) { return [e, x]; } }, [2, 1]);
check("jumps", function () { const x = 1, r = []; for (let i = 0; i < 3; i++) { with ({ x: 10 + i }) { r.push(x); if (i === 1) break; continue; } } r.push(x); return r; }, [10, 11, 1]);
check("labels", function () { const x = 1, r = []; a: with ({ x: 2 }) { r.push(x); with ({ x: 3 }) { r.push(x); break a; } } r.push(x); return r; }, [2, 3, 1]);
check("return", function () { const x = 1, r = []; (() => { try { with ({ x: 2 }) return r.push(x); } finally { r.push(x); } })(); return r; }, [2, 1]);

// Symbol.unscopables hides properties, and the lookup asks for it only when
// there is such a property.
check("unscopables", function () { const a = "outer", o = { a: 1, b: 2, [Symbol.unscopables]: { a: true } }; with (o) return [a, b]; }, ["outer", 2]);
check("arrays", function () { const keys = "outer"; with ([]) return [keys, length, typeof push]; }, ["outer", 0, "function"]);
check("order of the steps", function () {
  const log = [];
  const target = { a: 1, f() { return this === proxy; } };
  const proxy = new Proxy(target, {
    has(target, key) { log.push(`has ${String(key)}`); return key in target; },
    get(target, key) { log.push(`get ${String(key)}`); return target[key]; },
    set(target, key, value) { log.push(`set ${key}`); target[key] = value; return true; },
    deleteProperty(target, key) { log.push(`delete ${key}`); return delete target[key]; },
  });
  let result;
  with (proxy) { a; a = 2; result = f(); delete a; }
  if (result !== true) log.push("wrong this value");
  return log.map((line) => line.replace("Symbol(Symbol.unscopables)", "@@"));
}, [
  "has a", "get @@", "has a", "get a",
  "has a", "get @@", "has a", "set a",
  "has result", "has f", "get @@", "has f", "get f",
  "has a", "get @@", "delete a",
]);
// The object is chosen before the value is known.
check("deleted before it is written", function () { const o = { x: 1 }; let x = "outer"; with (o) x = (delete o.x, 2); return [o, x]; }, [{ x: 2 }, "outer"]);
check("deleted before it is written in strict mode", function () { const o = { x: 1 }; with (o) (function () { "use strict"; x = (delete o.x, 2); })(); }, "ReferenceError");

var topLevel = "outer";
with ({ topLevel: "inner" }) { var topLevel = topLevel + "!"; if (topLevel !== "inner!") wrong.push(`at the top level: ${topLevel}`); }
if (topLevel !== "outer") wrong.push(`a global variable: ${topLevel}`);

if (wrong.length > 0) throw new Error(wrong.join("\n"));
