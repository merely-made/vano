// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// The legacy features of RegExp: `RegExp.$1` and others, and
// RegExp.prototype.compile.

"use strict";

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const refused = (what, run) => {
  try {
    run();
  } catch (error) {
    equal(what, error.name, "TypeError");
    return;
  }
  throw new Error(`${what}: nothing was thrown`);
};
const digits = () => [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => RegExp["$" + n]).join("|");

// At the start, everything is empty.
equal("start", [RegExp.input, RegExp.lastMatch, RegExp.lastParen, RegExp.leftContext, RegExp.rightContext].join("|"), "||||");
equal("start, groups", digits(), "||||||||");

// A match sets all of them.
/(\d+)-(\w)?(x)?/.exec("on 2026-12-24");
equal("input", RegExp.input, "on 2026-12-24");
equal("$_", RegExp.$_, "on 2026-12-24");
equal("lastMatch", RegExp.lastMatch + "," + RegExp["$&"], "2026-1,2026-1");
equal("lastParen", RegExp.lastParen + "," + RegExp["$+"], ",");
equal("leftContext", RegExp.leftContext + "," + RegExp["$`"], "on ,on ");
equal("rightContext", RegExp.rightContext + "," + RegExp["$'"], "2-24,2-24");
equal("groups", digits(), "2026|1|||||||");

// So do all the functions that match, and the functions they call see it.
equal("replace", "a1b2".replace(/([a-z])(\d)/g, () => RegExp.$2 + RegExp.$1), "2b2b");
equal("test", /(b)(c)/.test("abcd") && RegExp.$2 + RegExp.lastParen, "cc");
equal("match", "xyz".match(/(y)/)[0] + RegExp.$1 + RegExp.$2, "yy");
equal("search", "é😀z".search(/(😀)/) + RegExp.$1 + RegExp.rightContext, "1😀z");
equal("split", "a,b".split(/(,)/).length + RegExp.$1, "3,");
equal("matchAll", [..."p1q2".matchAll(/([a-z])(\d)/g)].length + RegExp.$1, "2q");
equal("RegExp()", new RegExp("(o)(.)").exec("foobar").index + RegExp.$2, "1o");
/(1)(2)(3)(4)(5)(6)(7)(8)(9)(0)/.exec("1234567890");
equal("ten groups", digits() + RegExp.lastParen, "1|2|3|4|5|6|7|8|90");

// A failed match leaves them.
/(z)/.exec("1234");
equal("failed", RegExp.$1 + RegExp.lastMatch, "11234567890");
"abc".replace("b", "c");
equal("text", RegExp.lastMatch, "1234567890");

// Only `input` can be set.
RegExp.input = 12;
equal("set input", RegExp.input + RegExp.$_ + RegExp.lastMatch, "12121234567890");
RegExp.$_ = "x";
equal("set $_", RegExp.input, "x");
for (const name of ["lastMatch", "$&", "lastParen", "$+", "leftContext", "$`", "rightContext", "$'", "$1", "$9", "input", "$_"]) {
  const { get, set, enumerable, configurable } = Object.getOwnPropertyDescriptor(RegExp, name);
  const settable = name === "input" || name === "$_";
  equal(name, [typeof get, get.name, get.length, typeof set, enumerable, configurable].join(), `function,get ${name},0,${settable ? "function" : "undefined"},false,true`);
  // They belong to %RegExp% itself.
  refused(`${name} of undefined`, () => get.call(undefined));
  refused(`${name} of another object`, () => Object.create(RegExp)[name]);
  refused(`${name} of a subclass`, () => class extends RegExp {}[name]);
  if (settable) refused(`set ${name}`, () => set.call({}, "x"));
}
let converted = false;
refused("set input of another object", () => {
  Reflect.set(RegExp, "input", { toString: () => (converted = true, "") }, {});
});
equal("not converted", converted, false);

// A match of a subclass's object leaves nothing to read.
class Sub extends RegExp {}
/(a)/.exec("a");
new Sub("(b)").exec("b");
refused("$1 after a subclass", () => RegExp.$1);
refused("lastMatch after a subclass", () => RegExp.lastMatch);
refused("input after a subclass", () => RegExp.input);
RegExp.input = "y";
equal("input is set", RegExp.input, "y");
refused("lastMatch after input was set", () => RegExp.lastMatch);
/(c)/.exec("c");
equal("$1 is back", RegExp.$1, "c");

// The values stay after a collection.
let text = "long enough to live on the heap ";
text += text.length;
/(\w+) to/.exec(text);
text = undefined;
new ArrayBuffer(4_000_000);
new ArrayBuffer(4_000_000);
equal("after a collection", RegExp.$1 + RegExp.input, "enoughlong enough to live on the heap 32");

// RegExp.prototype.compile gives an object another pattern.
const pattern = /a/g;
pattern.lastIndex = 3;
equal("compile returns", pattern.compile("(b)", "i"), pattern);
equal("compiled", [pattern.source, pattern.flags, pattern.lastIndex, pattern.exec("aB")[1]].join(), "(b),i,0,B");
equal("without arguments", String(pattern.compile()), "/(?:)/");
equal("another", String(pattern.compile(/x+/gy)), "/x+/gy");
equal("itself", String(pattern.compile(pattern)), "/x+/gy");
refused("flags for a regular expression", () => pattern.compile(/x/, "g"));
refused("another object", () => pattern.compile.call({}, "x"));
refused("an object of a subclass", () => new Sub("x").compile("y"));
let error;
try {
  pattern.compile("(");
} catch (thrown) {
  error = thrown;
}
equal("invalid pattern", error.name + String(pattern), "SyntaxError/x+/gy");
Object.defineProperty(pattern, "lastIndex", { value: 45, writable: false });
refused("fixed lastIndex", () => pattern.compile(/new/i));
equal("compiled in spite of it", String(pattern) + pattern.lastIndex, "/new/i45");
equal("compile.length", pattern.compile.length + pattern.compile.name, "2compile");
