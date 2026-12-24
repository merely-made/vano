// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// An expression keeps its first values while it evaluates the others. A static
// block of a class is evaluated in between and has everything that statements
// have: variables, loops and caught errors. Each of the following programs is
// evaluated with such a class and with a plain string in the place of K.

const inner = `(class { static {
  let sum = 0;
  for (const value of [1, 2]) sum += value;
  try { other[sum] = list(sum, other.x, thrower()); } catch (error) { this.key = error; }
} }).key`;

const programs = {
  "a property": "o.x = K; return o;",
  "a computed property": "o[K] = [K, K]; return o;",
  "an assignment with an operator": "o.s += K; o[K] ??= K; o[K] &&= [K]; return o;",
  "an update": "o[K] = 1; o[K]++; --o[K]; return [o, o[K]--];",
  "operands": "return [1 + K + (K + 2), K === K, K in { k: 1 }, K instanceof Object, (K, K), K ? K : 1];",
  "arguments": "return list(1, K, list(K, 2), ...[3, K], K, ...K);",
  "a method": "return [o.list(K, K), o[K]?.(K), o.list?.(K), o['l' + 'ist'](K)];",
  "optional chains": "return [o?.[K], o.missing?.[K], o.missing?.(K), [K]?.[0]];",
  "new": "return new Pair(K, new Pair(K, ...[K]));",
  "templates": "return [`a${K}b${K}`, tag`a${K}b${K}`];",
  "an array": "return [1, K, ...[K], , K];",
  "an object": "return { a: K, [K]: K, ...{ [K + 1]: 1 }, b: { c: K }, d: K };",
  "names in an object": "const a = { [K]() { return 1; }, get [K + 1]() { return K; }, b: K }; return [a[K](), a];",
  "an array pattern": "let x, z; [x = K, o[K], o[K + 1] = K, ...z] = [undefined, K, undefined, K]; return [x, o, z];",
  "an object pattern": "let x, y, z; ({ [K]: x, b: y = K, c: o[K], d: o.d = K, ...z } = { k: 1, c: 2, e: 3 }); return [x, y, z, o];",
  "an object pattern without a rest": "let x, y; ({ [K]: x, b: y = K, c: o[K] } = { k: 1, c: 2 }); return [x, y, o];",
  "patterns in patterns": "let x, y; ({ a: [x = K, { b: o[K] }], c: { [K]: y } = { [K]: K } } = { a: [undefined, { b: K }] }); return [x, y, o];",
  "declared patterns": "const { [K]: x, b: [y = K, ...w], ...z } = { k: 1, b: [], d: 3 }; return [x, y, z, w];",
  "parameters": "return ((a = K, { [K]: b = K, ...c } = { d: 1 }, [e = K] = []) => [a, b, c, e])();",
  "a class with a name": "const A = class extends (K, Pair) {}; return [A.name, new A(1, 2)];",
  "fields": "class A { a = K; [K] = [K]; #p = K; static s = K; static [K] = [K]; static #q = K; all() { return [this, this.#p, A.#q, A.s, A[K]]; } } return new A().all();",
  "fields of a derived class": "class A extends Pair { a = K; c = [K, K]; } return new A(1, 2);",
  "names in a class": "class A { [K]() { return 1; } static [K]() { return 2; } get [K + 1]() { return 3; } b() { return 4; } } const a = new A(); return [a[K](), A[K](), a[K + 1], a.b()];",
  "a heritage": "class A extends (o.x = K, Pair) { constructor() { super(K, K); } } return [new A(), o];",
  "super": "return ({ __proto__: { k: 1, m(a, b) { return [a, b]; } }, m() { return [super.m(K, K), super[K]]; } }).m();",
  "a switch": "switch (K) { case 1: return 1; case K: return [K, 'same']; }",
  "loops": "const all = []; for (let i = 0; i < 2 && K; i++) for (const x of [K, i]) all.push(x, K); return all;",
  "loops with a target": "for (o[K] in { a: 1 }) o.x = K; for ({ a: o[K + 1], b: o.y = K } of [{ a: 1 }]) o.z = K; return o;",
  "a generator": "return [...(function* () { const all = [yield K, K, yield [K]]; yield all; o.x = yield* [K]; })(), o];",
  "delete and typeof": "o.k = 1; return [typeof o[K], delete o[K], o, void K];",
  "a caught error": "try { throw [K]; } catch ([a, b = K]) { return [a, b, K]; } finally { o.f = K; }",
  "a finally block": "a: try { o.x = [K, thrower()]; } catch { break a; } finally { o.y = [K, K]; } return o;",
};

const list = (...values) => values.join();
const tag = (parts, ...values) => parts.join("|") + values;
const thrower = () => { throw "k"; };
class Pair { constructor(a, b) { this.a = a; this.b = b; } }

const run = (program, text) => {
  const names = ["o", "other", "list", "tag", "thrower", "Pair"];
  const body = "'use strict'; " + program.replace(/\bK\b/g, () => text);
  const o = { s: "s", list };
  const result = new Function(...names, body)(o, {}, list, tag, thrower, Pair);
  return JSON.stringify(result, (key, value) => value === undefined ? "undefined" : value);
};

const problems = [];
for (const [name, program] of Object.entries(programs)) {
  const wanted = run(program, '"k"');
  let found;
  try { found = run(program, inner); } catch (error) { found = String(error); }
  if (found !== wanted) problems.push(`${name}: ${found} instead of ${wanted}`);
}
if (problems.length > 0) throw new Error(problems.join("\n"));
