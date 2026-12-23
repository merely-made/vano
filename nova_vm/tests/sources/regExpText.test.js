// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// The texts of regular expressions.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};

for (const [regExp, source, text] of [
  [/a/gi, "a", "/a/gi"],
  [/a/dgimsuy, "a", "/a/dgimsuy"],
  [new RegExp("a", "yg"), "a", "/a/gy"],
  [new RegExp(""), "(?:)", "/(?:)/"],
  [new RegExp("/"), "\\/", "/\\//"],
  [new RegExp("\\/"), "\\/", "/\\//"],
  [new RegExp("\\\\/"), "\\\\\\/", "/\\\\\\//"],
  [new RegExp("[/]"), "[/]", "/[/]/"],
  [new RegExp("[\\]/]/"), "[\\]/]\\/", "/[\\]/]\\//"],
  [new RegExp("\n"), "\\n", "/\\n/"],
  [new RegExp("\r\u2028\u2029"), "\\r\\u2028\\u2029", "/\\r\\u2028\\u2029/"],
  [new RegExp("\\\n"), "\\n", "/\\n/"],
  [new RegExp("ä\u{1f600}", "u"), "ä\u{1f600}", "/ä\u{1f600}/u"],
  [RegExp.prototype, "(?:)", "/(?:)/"],
]) {
  equal("source", regExp.source, source);
  equal("toString", String(regExp), text);
  if (regExp !== RegExp.prototype) {
    const again = (0, eval)(text);
    equal("evaluated source", again.source, source);
    equal("evaluated flags", again.flags, regExp.flags);
  }
}

// toString uses the properties, not the internal pattern.
const changed = /a/g;
Object.defineProperty(changed, "source", { value: "b" });
Object.defineProperty(changed, "flags", { value: "x" });
equal("changed", String(changed), "/b/x");
equal("other object", RegExp.prototype.toString.call({ source: "c", flags: "" }), "/c/");

for (const flags of ["", "u", "v", "gi"]) {
  for (const pattern of ["\\", "a\\", "a\\\\\\", "[a]\\"]) {
    let thrown;
    try {
      new RegExp(pattern, flags);
    } catch (error) {
      thrown = error;
    }
    if (!(thrown instanceof SyntaxError)) {
      throw new Error(`the pattern ${pattern} with the flags "${flags}" is accepted`);
    }
  }
  if (!new RegExp("a\\\\", flags).test("a\\")) {
    throw new Error(`an escaped backslash at the end with the flags "${flags}" doesn't match`);
  }
}
