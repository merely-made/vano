// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
"use strict";

function same(actual, expected, what) {
  if (!Object.is(actual, expected)) {
    throw new Error(what + ": expected " + String(expected) + ", got " + String(actual));
  }
}

function sources(text, change) {
  const seen = [];
  JSON.parse(text, function (key, value, context) {
    same(arguments.length, 3, "number of arguments");
    same(Object.getPrototypeOf(context), Object.prototype, "prototype of the context");
    seen.push(key + "=" + (Object.keys(context).length ? context.source : "-"));
    return change ? change.call(this, key, value) : value;
  });
  return seen.join(" ");
}

// The text of primitive values reaches the reviver.
same(sources("1.0"), "=1.0", "number");
same(sources(' -1e+3 '), "=-1e+3", "negative number");
same(sources('"\\u0061\\n"'), '="\\u0061\\n"', "escapes in a string");
same(sources('"\ud83d\ude00\ud800"'), '="\ud83d\ude00\ud800"', "a lone surrogate");
same(sources("[true, null,false]"), "0=true 1=null 2=false =-", "an array");
same(sources("[]"), "=-", "an empty array");
same(sources("{}"), "=-", "an empty object");
same(sources('{"b": 1, "a": [2, {"c": 3.50}], "0": 4}'), "0=4 b=1 0=2 c=3.50 1=- a=- =-", "nested values");

// The last of several entries with the same name has given the property its
// value.
same(sources('{"a": 1, "b": 2, "a": 3}'), "a=3 b=2 =-", "the same name twice");
same(sources('{"a": [1, 2], "a": 3, "a": [4]}'), "0=4 a=- =-", "the same name with arrays");
same(sources('{"\\u0061": 1, "1": 2, "01": 3}'), "1=2 a=1 01=3 =-", "names with escapes and numbers");

// Values that the reviver has changed have no text.
same(sources("[1, 2, 3]", function (key, value) {
  if (key === "0") this[1] = 5;
  return value;
}), "0=1 1=- 2=3 =-", "a changed element");
same(sources("[1, 2, 3]", function (key, value) {
  if (key === "0") this[1] = 2;
  return value;
}), "0=1 1=2 2=3 =-", "an element set to the same value");
same(sources("[1, [2, 3]]", function (key, value) {
  if (key === "0" && this[1].length === 2) this[1] = [2, 3];
  return value;
}), "0=1 0=- 1=- 1=- =-", "a replaced array");
same(sources('{"a": 1, "b": {"c": 2}}', function (key, value) {
  if (key === "a") { this.b.d = 2; this.b.c = 2; }
  return value;
}), "a=1 c=2 d=- b=- =-", "an added property");
same(sources('{"a": 1, "b": {"c": 2, "d": 3}}', function (key, value) {
  if (key === "a") { delete this.b.c; this.b.c = 2; }
  return value;
}), "a=1 d=3 c=2 b=- =-", "a property in another place");
same(sources("[1, 2, 3]", function (key, value) {
  if (key === "0") this.length = 2;
  return value;
}), "0=1 1=2 2=- =-", "a shorter array");
same(sources("[-0, 0]", function (key, value) {
  if (key === "0") this[1] = -0;
  return value;
}), "0=-0 1=- =-", "0 and -0 are different values");

// Large numbers can be read exactly.
const digits = "1000000000000000000000000000001";
same(JSON.parse("[" + digits + "]", (key, value, { source }) => typeof value === "number" ? BigInt(source) : value)[0],
  BigInt(digits), "a large number");

// Many entries, and collections while the reviver runs.
{
  let text = "{";
  for (let i = 0; i < 2000; i++) text += (i ? "," : "") + '"key' + (i * 7919) % 2000 + '": "value ' + i + '"';
  let count = 0;
  JSON.parse(text + "}", (key, value, { source }) => {
    if (key !== "") {
      if (count++ % 500 === 0) new ArrayBuffer(4_000_000);
      same(source, '"' + value + '"', "source of " + key);
      same(key, "key" + (Number(value.slice(6)) * 7919) % 2000, "key of " + value);
    }
    return value;
  });
  same(count, 2000, "number of entries");
}

// A deeply nested text throws, and doesn't end the program.
{
  const depth = 200_000;
  let error;
  try {
    JSON.parse("[".repeat(depth) + "]".repeat(depth), (key, value) => value);
  } catch (e) {
    error = e;
  }
  same(error instanceof RangeError, true, "deep nesting");
}

// JSON.rawJSON
{
  const raw = JSON.rawJSON(digits);
  same(JSON.isRawJSON(raw), true, "isRawJSON");
  same(Object.isFrozen(raw), true, "frozen");
  same(Object.getPrototypeOf(raw), null, "prototype");
  same(Reflect.ownKeys(raw).join(), "rawJSON", "keys");
  same(raw.rawJSON, digits, "text");
  same(JSON.stringify(raw), digits, "stringify");
  same(JSON.stringify({ a: raw, b: [raw, JSON.rawJSON('"\\u0061"')] }), '{"a":' + digits + ',"b":[' + digits + ',"\\u0061"]}', "stringify inside");
  same(JSON.stringify([1], (key, value) => key === "0" ? JSON.rawJSON("1.00") : value), "[1.00]", "stringify with a replacer");
  same(JSON.stringify({ n: 1n, toJSON() { return { n: JSON.rawJSON("1") }; } }), '{"n":1}', "stringify with toJSON");
  same(JSON.stringify([raw], null, 1), "[\n " + digits + "\n]", "stringify with spaces");
  same(JSON.rawJSON(1.5).rawJSON, "1.5", "a number");
  same(JSON.rawJSON(null).rawJSON, "null", "null");
  same(JSON.rawJSON(false).rawJSON, "false", "false");
  for (const other of [undefined, null, 1, "1", {}, Object.freeze({ rawJSON: "1" }), Object.freeze([]),
    Object.freeze(Object.assign(Object.create(null), { rawJSON: "1" })), new Proxy(raw, {}), Object.create(raw)]) {
    same(JSON.isRawJSON(other), false, "isRawJSON of another value");
  }
  same(JSON.isRawJSON(), false, "isRawJSON without an argument");
  same(JSON.stringify(Object.freeze({ rawJSON: "1" })), '{"rawJSON":"1"}', "a frozen object");
  for (const text of ["", " 1", "1 ", "\t1", "1\n", "[]", "{}", "[1]", "undefined", "tru", "01", "1.", "'a'", '"', "-", "+1", "NaN", "1,2", "1 2", undefined, {}, []]) {
    let error;
    try {
      JSON.rawJSON(text);
    } catch (e) {
      error = e;
    }
    same(error instanceof SyntaxError, true, "rawJSON of " + String(text));
  }
  let error;
  try {
    JSON.rawJSON(Symbol());
  } catch (e) {
    error = e;
  }
  same(error instanceof TypeError, true, "rawJSON of a symbol");
  same(JSON.rawJSON.length + JSON.isRawJSON.length, 2, "lengths");
  same(JSON.rawJSON.name + " " + JSON.isRawJSON.name, "rawJSON isRawJSON", "names");
}
