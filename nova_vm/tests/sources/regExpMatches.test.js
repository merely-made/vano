// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Patterns with characters beyond ASCII, and with escapes that are code units
// or code points depending on the flags.
"use strict";

const failures = [];
const show = (match) => match === null ? "null" : `${match.index}:${match.map((x) => x ?? "-").join()}`;

for (const [pattern, text, expected] of [
  [/\d+€?/, "cost 12", "5:12"],
  [/\d+€?/, "12€", "0:12€"],
  [/\d+€?/i, "12", "0:12"],
  [/\d+€?/u, "12", "0:12"],
  [/\d+€?/v, "12", "0:12"],
  [/€?\d+/y, "12", "0:12"],
  [/“?quoted”?/, "a quoted word", "2:quoted"],
  [/“?quoted”?/, "a “quoted” word", "2:“quoted”"],
  [/^[^—]*—?[^—]*$/, "abc", "0:abc"],
  [/x\u2028*?y/, "xy", "0:xy"],
  [/x\u{1f600}{0,2}y/u, "xy", "0:xy"],
  [/x😀?/, "x", "null"],
  [/x😀?/u, "x", "0:x"],
  [/x\ud83d?\ude00?/, "x", "0:x"],
  [/(?<!“?)x|(“?)y/, "xy", "1:y,"],
  [/(?:“|”)?z/, "xyz", "2:z"],
  [/€{2,}|b/, "ab", "1:b"],
  [/\€*b/, "ab", "1:b"],
  [/ſ*s/iu, "Ss", "0:Ss"],
  [/a\u{2}b/, "auub", "0:auub"],
  [/a\u{62}/u, "ab", "0:ab"],
  [/[\u{61}]/, "ab6", "2:6"],
  [/\\u{2}/, "\\uu", "0:\\uu"],
  [/\ud83d\ude00/, "x😀", "1:😀"],
  [/^\ud83d\ude00+$/, "\ud83d\ude00\ude00", "0:\ud83d\ude00\ude00"],
  [/(?:\ud83d\udc68|\ud83d\udc69)\u200d\ud83d\udcbb/, "a👩‍💻", "1:👩‍💻"],
  [/[\ud83d\ude00]{2}/, "😀", "0:😀"],
  [/\ud83d[\ude00-\ude4f]/, "a😂", "1:😂"],
  [/\ud83d(?!\ude00)/, "😀😂", "2:\ud83d"],
  [/(?<\u{1d49c}>b)\k<\u{1d49c}>/, "abb", "1:bb,b"],
  [/(?<𝒜>b)\k<𝒜>/, "abb", "1:bb,b"],
  [/(?<\u0061>b)\k<a>/, "abb", "1:bb,b"],
  [/(?<a>b)\k<\u{61}>/u, "abb", "1:bb,b"],
  [/(?<\ud835\udc9c>b)\k<𝒜>/, "abb", "1:bb,b"],
  [/[\cA-+]+/, "x\x05*,", "1:\x05*"],
  [/[\cA-\cC]/u, "\x04\x02", "1:\x02"],
  [/[\c1]/, "1\x11", "1:\x11"],
  [/[\c*]+/, "ab*\\c", "2:*\\c"],
  [/[\b]/, "b\b", "1:\b"],
  [/[\b]/v, "b\b", "1:\b"],
  [/[[\b]\q{x\b}]+/v, "bx\b", "1:x\b"],
  [/\ud83d\ud83d\udc38/u, "\ud83d🐸", "0:\ud83d🐸"],
  [/\ud83d\u{dc38}/u, "🐸", "null"],
  [/[\ud83d\u{dc38}]/u, "🐸\ud83d", "2:\ud83d"],
  [/\ud83d\\/u, "\ud83d\\", "0:\ud83d\\"],
  [/\ud83d+/u, "🐸\ud83d\ud83d", "2:\ud83d\ud83d"],
]) {
  for (const literal of [pattern, new RegExp(pattern.source, pattern.flags)]) {
    const found = show(literal.exec(text));
    if (found !== expected) failures.push(`${literal} in ${text}: ${found}, expected ${expected}`);
  }
}
if ("xyx".replace(/“?y”?/g, "-") !== "x-x") failures.push("replace");
if ("1, 2,3".split(/,€? */).join("|") !== "1|2|3") failures.push("split");

// With the flags `u` and `v`, a search from the middle of a surrogate pair
// starts at the pair.
for (const [pattern, text, lastIndex, expected, end] of [
  [/./gu, "😀a", 1, "0:😀", 2],
  [/./gv, "a😀", 2, "1:😀", 3],
  [/./yu, "😀a", 1, "0:😀", 2],
  [/a/gu, "😀a", 1, "2:a", 3],
  [/^/gu, "😀a", 1, "0:", 0],
  [/\ude00/gu, "😀\ude00", 1, "2:\ude00", 3],
  [/(?!\D{0,2},) {0,2}/yv, "😀  ,€\ncA", 1, "0:", 0],
  [/(?<=(.))\S*?b/gu, "a😀😀b", 2, "1:😀😀b,a", 6],
  [/./g, "😀a", 1, "1:\ude00", 2],
]) {
  pattern.lastIndex = lastIndex;
  const found = `${show(pattern.exec(text))} ${pattern.lastIndex}`;
  if (found !== `${expected} ${end}`) failures.push(`${pattern} from ${lastIndex}: ${found}, expected ${expected} ${end}`);
}

// Each name belongs to its own group, also in a lookbehind, whose parts are
// matched from right to left.
for (const [pattern, text, expected] of [
  [/(?<=(?<a>x)(?<b>y))z/, "xyz", "a=x,b=y"],
  [/(?<=(?<a>x)(?<b>y))(?<c>z)/, "xyz", "a=x,b=y,c=z"],
  [/(?<c>w)(?<=(?<a>x)(?<b>w))(?<d>z)/, "xwz", "c=w,a=x,b=w,d=z"],
  [/(?<=((?<b>.)(?<a>.)))$/u, "ab", "b=a,a=b"],
  [/(?<!(?<b>q)(?<a>.))$/u, "ab", "b=undefined,a=undefined"],
  [/(?:(?<b>.)|(?<a>.))/u, "ab", "b=a,a=undefined"],
  [/[(?<a>](?<b>x)/, "ax", "b=x"],
]) {
  const { groups } = pattern.exec(text);
  const found = Object.entries(groups).map(([name, value]) => `${name}=${value}`).join();
  if (found !== expected) failures.push(`names of ${pattern}: ${found}, expected ${expected}`);
}

if (failures.length !== 0) throw new Error(failures.join("\n"));
