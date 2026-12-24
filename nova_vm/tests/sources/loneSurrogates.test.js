// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Strings in source text can contain one half of a surrogate pair by means of
// an escape sequence.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(
      `${what}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`,
    );
  }
};
const units = (text) =>
  Array.from({ length: text.length }, (_, i) =>
    text.charCodeAt(i).toString(16),
  ).join();
const first = String.fromCharCode(0xd83d);
const second = String.fromCharCode(0xdc00);

equal("string", units("\ud83d"), "d83d");
equal("string with text", units("a\udc00b"), "61,dc00,62");
equal("both halves", "\ud83d\udc00", "🐀");
equal("template", units(`\ud83d`), "d83d");
equal("template with text", units(`a\udc00b`), "61,dc00,62");
equal("template with values", units(`x${1}\ud83dy${2}`), "78,31,d83d,79,32");
equal(
  "halves on both sides of a value",
  units(`\ud83d${""}\udc00`),
  "d83d,dc00",
);
equal("code point escape", units(`\u{d83d}`), "d83d");
equal(
  "a wrong half after a right one",
  units("\udc00\ud83d\udc00"),
  "dc00,d83d,dc00",
);

const tag = (strings) => `${units(strings[0])} ${strings.raw[0]}`;
equal("tagged template", tag`\ud83d`, "d83d \\ud83d");
equal("tagged template with text", tag`a\udc00b`, "61,dc00,62 a\\udc00b");

const object = {
  "\ud83d": 1,
  "\ud83e": 2,
  "\udc00"() {},
  get "\udc01"() {
    return 3;
  },
};
equal(
  "names of an object",
  Object.keys(object).map(units).join("|"),
  "d83d|d83e|dc00|dc01",
);
equal("a method's name", units(object[second].name), "dc00");
equal("reading by name", object["\ud83d"], 1);
equal("reading by a computed name", object[first], 1);
const { "\ud83d": found, "\ud83f": missing = "none" } = object;
equal("destructuring", `${found},${missing}`, "1,none");
class Fields {
  "\ud83d" = () => {};
  static "\udc00"() {}
}
equal("a field's name", units(new Fields()[first].name), "d83d");
equal("a static method's name", units(Fields[second].name), "dc00");
switch (first) {
  case "\ud83d":
    break;
  default:
    throw new Error("switch");
}
equal("typeof and comparison", "\ud83d" === first && "\ud83d" < "\ud83e", true);
