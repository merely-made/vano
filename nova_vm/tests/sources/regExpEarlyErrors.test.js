// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// A regular expression literal with an invalid pattern stops a script before
// it starts, also in a function that is never called.
"use strict";

const failures = [];

let started = false;
globalThis.start = () => { started = true; };
for (const source of [
  "/(/", "/a)/", "/[b-a]/", "/*?/", "/a**/", "/a{2,1}/", "/(?<a>x)(?<a>y)/", "/(?<a>x)\\k<b>/", "/(?<1>x)/",
  "/\\u{110000}/u", "/\\-/u", "/{1}/u", "/]/u", "/\\p{Foo}/u", "/(?=a)*/u", "/[a--]/v", "/[(]/v", "/a/gg", "/a/uv",
  "/[\\c]/u", "/[\\c1]/u", "/[\\cZ-\\cA]/", "/(?<\\u0061>x)(?<a>y)/", "/(?<a>x)\\k<\\u0062>/", "/(?<a\\u003e>x)/",
]) {
  for (const program of [`start(); ${source}`, `start(); function unused() { return ${source}; }`]) {
    started = false;
    try {
      (0, eval)(program);
      failures.push(`${program} is accepted`);
    } catch (error) {
      if (!(error instanceof SyntaxError) || started) failures.push(`${program}: ${error}, started: ${started}`);
    }
  }
}
for (const source of [
  "/]/", "/{/", "/a{/", "/a{1/", "/}/", "/\\-/", "/(?=a)*/", "/\\1(a)/", "/\\8/", "/\\c/", "/[\\c]/", "/\\u{1/", "/\\p{Foo}/",
  "/\\k<a>/", "/[+--b]/", "/(?<a>x)|(?<b>y)/", "/[\\d-z]/", "/[]/", "/[^]/", "/(?:)/", "/[/]/", "/\\//", "/[[a-z]--[b]]/v",
  "/[\\cA-+]/", "/[\\c_]/", "/(?<\\u0061>x)|(?<a>y)/", "/(?<a>x)\\k<\\u{61}>/u",
]) {
  try {
    (0, eval)(source).exec("");
  } catch (error) {
    failures.push(`${source}: ${error}`);
  }
}

if (failures.length !== 0) throw new Error(failures.join("\n"));
