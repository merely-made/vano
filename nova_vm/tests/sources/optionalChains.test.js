// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Optional chains in all places: where a chain that ends early continues, what
// a call of its result gets as `this`, and what it leaves behind.
"use strict";

const none = undefined;
const object = {
  a: { b: 3, f() { return this === object.a; }, tag(parts, ...values) { return [this === object.a, ...values]; } },
  empty: null,
  get broken() { throw new RangeError("broken"); },
};
const pass = (value) => value;
const key = () => "a";
// Says which `this` a plain call gives. The functions below keep it in a
// variable of their own.
const plain = function () { return this === undefined ? "none" : `one with ${Object.keys(this)}`; };

const cases = [
  // The end of a chain is the end of that chain only.
  ["a fallback", () => (none?.y ?? { w: 5 })?.w, 5],
  ["a fallback that is called", () => (none?.y ?? pass)?.(6), 6],
  ["a chain in an array", () => [none?.y, 1]?.length, 2],
  ["a chain in an argument", () => String(none?.y)?.length, 9],
  ["a chain in a template", () => `${none?.y}`?.length, 9],
  ["a chain in an object", () => ({ q: none?.y, r: 4 })?.r, 4],
  ["a chain in a condition", () => (none?.y ? 1 : { t: 2 })?.t, 2],
  ["a chain in a spread", () => [...(none?.y ?? [1, 2])]?.length, 2],
  ["a chain in a class", () => (class { static { this.z = none?.y; this.w = 7; } })?.w, 7],
  ["a chain in a key", () => object?.[none?.y ?? "a"]?.b, 3],
  ["a chain in a call's arguments", () => object?.a.tag("", none?.y, object?.a.b)?.length, 3],
  ["parentheses end a chain", () => { try { return (none?.y).z; } catch (error) { return error.name; } }, "TypeError"],
  ["and a new one can start", () => { try { return (none?.y).z?.w; } catch (error) { return error.name; } }, "TypeError"],
  ["or go on", () => (none?.y)?.z, undefined],
  ["a long chain", () => object?.a.x?.y.z(none.w)[none.v], undefined],
  ["null gives undefined", () => object.empty?.x, undefined],

  // `this`
  ["a method", () => object?.a.f(), true],
  ["an optional call", () => object.a.f?.(), true],
  ["both", () => object?.a?.f?.(object.a), true],
  ["in parentheses", () => (object?.a.f)(), true],
  ["in parentheses with arguments", () => (object?.a.f)(object.a.b, object.empty), true],
  ["with a call in the key", () => (object?.[key()].f)(pass(1)), true],
  ["a call in parentheses", () => (object?.a.f())?.valueOf(), true],
  ["a template", () => (object?.a.tag)`x${object.a.b}y${object.empty}`.join(), "true,3,"],
  ["without a method", () => { try { return (none?.a.f)(object.a.b); } catch (error) { return error.name; } }, "TypeError"],
  ["without a method or arguments", () => { try { return (none?.a.f)(); } catch (error) { return error.name; } }, "TypeError"],

  // eval sees the variables around it in a direct call only.
  ["eval in parentheses", () => { const inner = 8; return (eval)("inner"); }, 8],
  ["an optional call of eval", () => { const inner = 8; return eval?.("typeof inner"); }, "undefined"],

  // delete
  ["delete", () => { const o = { x: 1, y: 2 }; return [delete o?.x, Object.keys(o)].join(); }, "true,y"],
  ["delete a computed name", () => { const o = { x: 1, y: 2 }; return [delete o?.["x"], Object.keys(o)].join(); }, "true,y"],
  ["delete further down", () => { const o = { x: { z: 1 }, y: 2 }; return [delete o?.x.z, Object.keys(o.x)].join(); }, "true,"],
  ["delete in parentheses", () => { const o = { x: 1, y: 2 }; return [delete (o?.x), Object.keys(o)].join(); }, "true,y"],
  ["delete from nothing", () => [delete none?.x, delete none?.x.y.z, delete object.empty?.[none.x]].join(), "true,true,true"],
  ["delete the result of a call", () => delete object?.a.f(), true],
  ["delete what can't be deleted", () => { try { return delete Object.freeze({ x: 1 })?.x; } catch (error) { return error.name; } }, "TypeError"],

  // Nothing is left behind for the next call or typeof.
  ...Object.entries({
    "a missing method": () => { object.a.missing?.(); },
    "a missing method with arguments": () => { object.a.missing?.(object.a.b); },
    "a missing method in a chain": () => { object?.a.missing?.(1).b.c; },
    "a method that is null": () => { object.empty?.(); object.a.none?.[1](); },
    "a value that isn't assigned": () => { object[key()] ??= 4; object.a.missing &&= 4; object.a.b ||= pass(1); },
    "a caught error of a getter": () => { try { object.broken; } catch { } },
    "a caught error of a getter in a call": () => { try { object.broken(object.a.b); } catch { } },
    "a caught error of a call": () => { try { object.a.b(1); } catch { } try { missing(1); } catch { } },
    "a caught error of an argument": () => { try { object.a.f(object.a.b, object.broken); } catch { } },
    "a caught error of an assignment": () => { try { object.empty.x = object.a; } catch { } try { object.a.x = object.broken; } catch { } },
    "a chain that is deleted": () => { delete object?.a.missing; delete none?.a; },
    "a chain in parentheses": () => { (object?.a.f)(); try { (none?.a.f)(1); } catch { } (object?.a.f, 1); },
  }).flatMap(([name, action]) => {
    // The body of `action` must run in the same function as the probe.
    const body = String(action).replace(/^\(\) => \{|\}$/g, "");
    const probe = (text) => new Function("object", "none", "pass", "key", "plain", `"use strict"; const own = plain, count = 5; ${body} return ${text};`);
    const run = (text) => () => probe(text)(object, none, pass, key, plain);
    return [
      [`${name}, then a call`, run("own()"), "none"],
      [`${name}, then a call with arguments`, run("own(count, count)"), "none"],
      [`${name}, then a template`, run("own`x`"), "none"],
      [`${name}, then typeof`, run("typeof own + typeof count"), "functionnumber"],
    ];
  }),
];

const problems = [];
for (const [name, evaluate, wanted] of cases) {
  let found;
  try { found = evaluate(); } catch (error) { found = String(error); }
  if (found !== wanted) problems.push(`${name}: ${String(found)} instead of ${String(wanted)}`);
}
if (problems.length > 0) throw new Error(`${problems.length} of ${cases.length}\n${problems.join("\n")}`);
