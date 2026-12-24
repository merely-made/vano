// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Base64 and hexadecimal texts of Uint8Array

"use strict";

const wrong = [];
function same(name, actual, expected) {
  if (actual !== expected)
    wrong.push(`${name}: ${actual} instead of ${expected}`);
}
function attempt(callback) {
  try {
    return String(callback());
  } catch (error) {
    return error.name;
  }
}
const bytes = (...values) => new Uint8Array(values);
const outcome = ({ read, written }) => `read ${read} written ${written}`;

// Writing
same("toHex", bytes(0, 15, 16, 255).toHex(), "000f10ff");
same("toHex of nothing", bytes().toHex(), "");
for (const [values, base64, unpadded] of [
  [[], "", ""],
  [[1], "AQ==", "AQ"],
  [[1, 2], "AQI=", "AQI"],
  [[1, 2, 3], "AQID", "AQID"],
  [[251, 239, 255, 254], "++///g==", "++///g"],
]) {
  const array = bytes(...values);
  same("toBase64", array.toBase64(), base64);
  same("without padding", array.toBase64({ omitPadding: true }), unpadded);
  same(
    "for addresses",
    array.toBase64({ alphabet: "base64url" }),
    base64.replaceAll("+", "-").replaceAll("/", "_"),
  );
}
for (const alphabet of ["", "BASE64", null, new String("base64")]) {
  same(
    "alphabet",
    attempt(() => bytes(1).toBase64({ alphabet })),
    "TypeError",
  );
}

// Reading hexadecimal digits
same(
  "fromHex",
  attempt(() => Uint8Array.fromHex("000F10fF")),
  "0,15,16,255",
);
for (const text of ["0", "0g", " 00", "0x00", "\u{ff10}\u{ff10}"]) {
  same(
    `fromHex ${text}`,
    attempt(() => Uint8Array.fromHex(text)),
    "SyntaxError",
  );
}
same(
  "fromHex of no text",
  attempt(() => Uint8Array.fromHex(12)),
  "TypeError",
);

// Reading base64
const chunks = ["loose", "strict", "stop-before-partial"];
for (const [text, ...expected] of [
  ["", "", "", ""],
  ["AQID", "1,2,3", "1,2,3", "1,2,3"],
  ["A Q\tI\nD\f\r", "1,2,3", "1,2,3", "1,2,3"],
  ["AQIDBA==", "1,2,3,4", "1,2,3,4", "1,2,3,4"],
  ["AQIDBA = = ", "1,2,3,4", "1,2,3,4", "1,2,3,4"],
  ["AQIDBA", "1,2,3,4", "SyntaxError", "1,2,3"],
  ["AQIDBAU", "1,2,3,4,5", "SyntaxError", "1,2,3"],
  ["AQIDBB==", "1,2,3,4", "SyntaxError", "1,2,3,4"],
  ["AQIDBAV=", "1,2,3,4,5", "SyntaxError", "1,2,3,4,5"],
  ["AQIDBA=", "SyntaxError", "SyntaxError", "1,2,3"],
  ["AQIDB", "SyntaxError", "SyntaxError", "1,2,3"],
  ["AQIDB=", "SyntaxError", "SyntaxError", "SyntaxError"],
  ["AQ==AQ==", "SyntaxError", "SyntaxError", "SyntaxError"],
  ["AQ===", "SyntaxError", "SyntaxError", "SyntaxError"],
  ["=", "SyntaxError", "SyntaxError", "SyntaxError"],
  ["AQI-", "SyntaxError", "SyntaxError", "SyntaxError"],
  ["AQI\v", "SyntaxError", "SyntaxError", "SyntaxError"],
]) {
  chunks.forEach((lastChunkHandling, index) => {
    same(
      `fromBase64 ${JSON.stringify(text)} ${lastChunkHandling}`,
      attempt(() => Uint8Array.fromBase64(text, { lastChunkHandling })),
      expected[index],
    );
  });
}
const url = { alphabet: "base64url" };
same(
  "addresses",
  attempt(() => Uint8Array.fromBase64("-_8", url)),
  "251,255",
);
same(
  "wrong alphabet",
  attempt(() => Uint8Array.fromBase64("+/8", url)),
  "SyntaxError",
);
same(
  "unknown handling",
  attempt(() => Uint8Array.fromBase64("", { lastChunkHandling: "lax" })),
  "TypeError",
);
{
  const names = [];
  const options = new Proxy({}, { get: (_, name) => void names.push(name) });
  Uint8Array.fromBase64("", options);
  bytes().toBase64(options);
  same(
    "order of options",
    names.join(),
    "alphabet,lastChunkHandling,alphabet,omitPadding",
  );
}

// Reading into an array that exists: whole chunks only, and what was read
// before an error stays.
{
  const array = bytes(9, 9, 9, 9);
  same(
    "setFromBase64",
    outcome(array.setFromBase64("AQIDBAUG")),
    "read 4 written 3",
  );
  same("the rest stays", String(array), "1,2,3,9");
  same(
    "padded end",
    outcome(array.setFromBase64("BQYHCA==")),
    "read 8 written 4",
  );
  same("result", String(array), "5,6,7,8");
  same(
    "error",
    attempt(() => array.setFromBase64("AQID!")),
    "SyntaxError",
  );
  same("before the error", String(array), "1,2,3,8");
  same("no room", outcome(bytes().setFromBase64("!")), "read 0 written 0");
  same(
    "setFromHex",
    outcome(array.setFromHex("0a0b0c0d0e")),
    "read 8 written 4",
  );
  same(
    "error in hex",
    attempt(() => array.setFromHex("01020x")),
    "SyntaxError",
  );
  same("before the error in hex", String(array), "1,2,12,13");
  same(
    "odd length",
    attempt(() => array.setFromHex("010")),
    "SyntaxError",
  );
}

// Parts of buffers, shared buffers, and buffers that change
for (const buffer of [new ArrayBuffer(8), new SharedArrayBuffer(8)]) {
  new Uint8Array(buffer).set([0, 1, 2, 3, 4, 5, 6, 7]);
  const part = new Uint8Array(buffer, 2, 3);
  same("part toHex", part.toHex(), "020304");
  same("part toBase64", part.toBase64(), "AgME");
  same(
    "part setFromHex",
    outcome(part.setFromHex("ffffffffffff")),
    "read 6 written 3",
  );
  same(
    "around the part",
    String(new Uint8Array(buffer)),
    "0,1,255,255,255,5,6,7",
  );
}
{
  const buffer = new ArrayBuffer(1, { maxByteLength: 4 });
  const array = new Uint8Array(buffer);
  buffer.resize(3);
  same("grown", array.toHex(), "000000");
  buffer.transfer();
  for (const name of ["toHex", "toBase64", "setFromHex", "setFromBase64"]) {
    same(
      `${name} of a detached array`,
      attempt(() => array[name]("")),
      "TypeError",
    );
  }
}
for (const name of ["toHex", "toBase64", "setFromHex", "setFromBase64"]) {
  const method = Uint8Array.prototype[name];
  for (const value of [
    new Int8Array(1),
    new Uint8ClampedArray(1),
    [1],
    undefined,
  ]) {
    same(
      `${name} of something else`,
      attempt(() => method.call(value, "")),
      "TypeError",
    );
  }
}

if (wrong.length > 0) throw new Error(wrong.join("\n"));
