// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Each evaluation of a regular expression literal gives a new object.
"use strict";

const failures = [];
const check = (name, value, expected) => {
  if (!Object.is(value, expected)) {
    failures.push(`${name}: ${String(value)}, expected ${String(expected)}`);
  }
};

const make = () => /x(y)?/gi;
check("two evaluations", make() === make(), false);
const first = make();
first.lastIndex = 3;
first.note = 1;
first[Symbol.match] = false;
Object.freeze(first);
const second = make();
check("lastIndex", second.lastIndex, 0);
check("own keys", Reflect.ownKeys(second).join(), "lastIndex");
check("prototype", Object.getPrototypeOf(second), RegExp.prototype);
check("extensible", Object.isExtensible(second), true);
check("source", second.source, "x(y)?");
check("flags", second.flags, "gi");
second.lastIndex = 1;
check("writable", second.lastIndex, 1);

const isWord = (text) => /^\w+$/g.test(text);
check("test", [isWord("one"), isWord("one"), isWord("two")].join(), "true,true,true");

const firstDigit = (text) => /\d/y.exec(text)?.index;
check("sticky", [firstDigit("1"), firstDigit("1"), firstDigit("a1")].join(), "0,0,");

const words = (text, depth) => {
  const word = /\w+/g;
  const found = [];
  for (let match; (match = word.exec(text)); ) {
    found.push(match[0]);
    if (depth > 0) found.push(...words(match[0], depth - 1));
  }
  return found;
};
check("inner call", words("a bc", 1).join(), "a,a,bc,bc");

const loop = [];
for (let i = 0; i < 3; i++) {
  const literal = /a/g;
  loop.push(literal.count, literal.lastIndex);
  literal.count = i;
  literal.exec("aaa");
}
check("loop", loop.join(), ",0,,0,,0");

class Holder {
  field = /f/g;
  static shared = /s/g;
}
check("class field", new Holder().field === new Holder().field, false);
check("static field", Holder.shared === Holder.shared, true);

function* literals() {
  while (true) yield /g/;
}
const [one, two] = literals();
check("generator", one === two, false);

const byDefault = (pattern = /d/g) => pattern;
check("default value", byDefault() === byDefault(), false);
check("template tag", ((strings, value) => value)`${/t/}` instanceof RegExp, true);

const kept = [];
for (let i = 0; i < 200; i++) kept.push(make());
new ArrayBuffer(4_000_000);
check("after a collection", kept.every((r) => r.test("XY") && r.source === "x(y)?"), true);
check("different objects", new Set(kept).size, 200);

if (failures.length !== 0) throw new Error(failures.join("\n"));
