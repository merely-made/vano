// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Calls with spread arguments: what is evaluated after a spread argument may
// itself need places on the stack.

const list = (...values) => values.join();
const object = { list, prefix: "o", method(...values) { return this.prefix + values.join(); } };
class List { constructor(...values) { this.text = values.join(); } toString() { return this.text; } }
const letters = function* (count) { for (let i = 0; i < count; i++) yield "abcdef"[i]; };

const cases = [
  ["two spreads", () => list(...[1, 2, 3], ...[4, 5]), "1,2,3,4,5"],
  ["a call after a spread", () => list(...[1, 2, 3], list(4, 5)), "1,2,3,4,5"],
  ["a spread call after a spread", () => list(...[1, 2, 3], list(...[4, 5])), "1,2,3,4,5"],
  ["after a spread of one value", () => list(...[1], list(...[4, 5])), "1,4,5"],
  ["after an empty spread", () => list(...[], list(...[4, 5])), "4,5"],
  ["between other arguments", () => list(0, ...[1, 2], list(3, ...[4, 5], 6), 7), "0,1,2,3,4,5,6,7"],
  ["spreads in spreads", () => list(...[1, ...[2, list(...[3])]], ...list(...[4, 5]).split(",")), "1,2,3,4,5"],
  ["three deep", () => list(...[1, 2], list(...[3, 4], list(...[5, 6]), 7), 8), "1,2,3,4,5,6,7,8"],
  ["methods", () => object.method(...[1, 2, 3], object.method(...[4, 5])), "o1,2,3,o4,5"],
  ["optional calls", () => object?.method?.(...[1, 2], object?.missing?.(...[3]), object?.method?.(...[4])), "o1,2,,o4"],
  ["constructors", () => String(new List(...[1, 2, 3], new List(...[4, 5]))), "1,2,3,4,5"],
  ["super", () => String(new (class extends List { constructor() { super(...[1, 2], list(...[3, 4])); } })()), "1,2,3,4"],
  ["super properties", () => ({ __proto__: object, prefix: "p", call() { return super.method(...[1, 2], super.method(...[3])); } }).call(), "p1,2,p3"],
  ["eval", () => list(...[1, 2], eval(...["list(...[3], 4)"])), "1,2,3,4"],
  ["arrays", () => list(...[1, 2, 3], [...[4, 5], list(...[6])].join()), "1,2,3,4,5,6"],
  ["objects", () => list(...[1, 2, 3], { a: list(...[4]), ...{ b: 5 } }.a), "1,2,3,4"],
  ["templates", () => list(...[1, 2, 3], `${list(...[4, 5])}`), "1,2,3,4,5"],
  ["conditions", () => list(...[1, 2, 3], false ? 0 : list(...[4]), null ?? list(...[5])), "1,2,3,4,5"],
  ["assignments", () => { let a, b; return list(...[1, 2], ([a, b = list(...[3])] = [4]), a, b); }, "1,2,4,4,3"],
  ["classes", () => list(...[1, 2], class { static a = 3; static b = list(...[this.a, 4]); }.b), "1,2,3,4"],
  ["names of methods", () => {
    class Methods {
      [list(...[1, 2])]() { return "a"; }
      get [list(...[3], list(...[4]))]() { return "b"; }
      static async [list(...[5])]() {}
      static [list(...[6, 7])] = list(...[8, 9]);
      [list(...[10])] = list(...[11]);
    }
    const methods = new Methods();
    return [methods["1,2"](), methods["3,4"], typeof Methods[5], Methods["6,7"], methods[10]].join();
  }, "a,b,function,8,9,11"],
  ["names in objects", () => {
    const names = { a: 1, [list(...[1, 2])]: list(...[3, 4]), [list(...[5])](...values) { return list(...values); }, get [list(...[6])]() { return 7; } };
    return names["1,2"] + names[5](...[8, 9]) + names[6];
  }, "3,48,97"],
  ["functions with variables", () => list(...[1, 2], (() => { let a = 3; { let b = 4; return list(...[a, b]); } })()), "1,2,3,4"],
  ["variables around the call", () => { let a = 1; { let b = 2; const result = list(...[a, b], list(...[b, a])); return result + a + b; } }, "1,2,2,112"],
  ["loops", () => {
    let text = "";
    for (const values of [[1], [1, 2]]) for (let i = 0; i < 2; i++) text += `${list(...values, i, list(...values, i))};`;
    return text;
  }, "1,0,1,0;1,1,1,1;1,2,0,1,2,0;1,2,1,1,2,1;"],
  ["iterators", () => list(...letters(3), list(...letters(2)), ...new Set([1, 1, 2]), ..."xy"), "a,b,c,a,b,1,2,x,y"],
  ["holes", () => list(...[, 1, ,], ...[, ,]) + [...[,]].length, ",1,,,1"],
  ["the order of the steps", () => {
    const steps = [];
    const values = (name) => ({
      [Symbol.iterator]() { steps.push(`open ${name}`); let i = 0; return { next() { steps.push(`${name}${i}`); return { done: i++ > 0, value: name }; } }; },
    });
    steps.push(list(...values("a"), steps.push("b"), ...values("c")));
    return steps.join();
  }, "open a,a0,a1,b,open c,c0,c1,a,4,c"],
  ["an error in an iterator", () => {
    const wrong = { [Symbol.iterator]() { return { next() { throw "wrong"; }, return() { throw "closed"; } }; } };
    const texts = [];
    for (const f of [() => list(...[1, 2], ...wrong), () => list(...wrong, list(...[3])), () => new List(...[1], list(...wrong))]) {
      let before = 5;
      try { f(); } catch (error) { texts.push(error, before); }
    }
    return texts.join();
  }, "wrong,5,wrong,5,wrong,5"],
  ["an error after a spread", () => {
    let before = 6;
    try { list(...[1, 2, 3], (() => { throw "later"; })()); } catch (error) { let after = 7; return [error, before, after].join(); }
  }, "later,6,7"],
  ["a value that isn't iterable", () => { try { list(...[1], ...2); } catch (error) { return error.name; } }, "TypeError"],
  ["generators", () => {
    const generator = (function* () { return list(...[1, 2], yield 3, ...(yield 4), list(...[5], yield 6)); })();
    return [generator.next().value, generator.next("a").value, generator.next(["b", "c"]).value, generator.next("d").value].join("/");
  }, "3/4/6/1,2,a,b,c,5,d"],
  ["many values", () => {
    const many = Array.from({ length: 70000 }, (_, i) => i);
    const count = (...values) => values.length + values[values.length - 1];
    return `${count(...many)} ${count(...many, count(...many))}`;
  }, "139999 210000"],
];
for (const [what, evaluate, expected] of cases) {
  const actual = evaluate();
  if (actual !== expected) throw new Error(`${what}: expected ${expected}, got ${actual}`);
}
