// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Array.prototype.sort, toSorted and the same functions of typed arrays.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};

// Without a comparator, the elements' texts are compared.
for (const [list, expected] of [
  [[10, 9, 1, 100, 21, 3], "1,10,100,21,3,9"],
  [[-1, -2, 5, 10, -10], "-1,-10,-2,10,5"],
  [[16, 123456789, 0.000001], "0.000001,123456789,16"],
  [[1.5, 10.5, 9.5], "1.5,10.5,9.5"],
  [[10n, 9n, 1n], "1,10,9"],
  [["b", 10, 9, "a", 1], "1,10,9,a,b"],
  [["\u{1f600}", "\uff5e"].map((text) => text.codePointAt(0).toString(16) + text), "1f600\u{1f600},ff5e\uff5e"],
]) {
  equal("sort", [...list].sort().join(), expected);
  equal("toSorted", list.toSorted().join(), expected);
}
equal("code units", ["\uff5e", "\u{1f600}"].sort().join(), "\u{1f600},\uff5e");

// Holes come last, after undefined.
const sparse = [3, , undefined, 1, , 2];
sparse.sort();
equal("sparse", sparse.join(), "1,2,3,,,");
equal("undefined before holes", 3 in sparse, true);
equal("holes", 4 in sparse || 5 in sparse, false);

// A comparator may give any answer: the elements stay the same.
let state = 7;
const random = () => {
  state = (state * 1103515245 + 12345) % 2147483648;
  return state / 2147483648;
};
for (const length of [2, 3, 20, 21, 50, 100, 500]) {
  for (const comparator of [() => random() - 0.5, () => 1, () => -1, () => NaN, () => "x", () => undefined, () => 0]) {
    const list = Array.from({ length }, (_, index) => index);
    list.sort(comparator);
    equal("length", list.length, length);
    equal("elements", list.toSorted((a, b) => a - b).join(), Array.from({ length }, (_, index) => index).join());
    const typed = Int16Array.from({ length }, (_, index) => index);
    typed.sort(comparator);
    equal("typed elements", typed.toSorted().join(), Array.from({ length }, (_, index) => index).join());
  }
}

// Elements that are equal keep their order.
const pairs = Array.from({ length: 300 }, (_, index) => [index % 7, index]);
pairs.sort((a, b) => a[0] - b[0]);
for (let i = 1; i < pairs.length; i++) {
  const [before, after] = [pairs[i - 1], pairs[i]];
  equal("stable", before[0] < after[0] || (before[0] === after[0] && before[1] < after[1]), true);
}

// An error of the comparator ends the sort and leaves the list as it was.
const list = Array.from({ length: 100 }, (_, index) => 100 - index);
const before = list.join();
let calls = 0;
try {
  list.sort((a, b) => {
    if (++calls === 20) throw new RangeError("enough");
    return a - b;
  });
} catch (error) {
  equal("error", error.message, "enough");
}
equal("calls", calls, 20);
equal("list after an error", list.join(), before);

// The comparator's answer is converted to a number, and its this value is
// undefined.
equal(
  "converted",
  [1, 2, 3].sort(function (a, b) {
    "use strict";
    if (this !== undefined) throw new Error("this");
    return { valueOf: () => b - a };
  }).join(),
  "3,2,1",
);

// A list with less than two elements is given back as it is.
for (const list of [Object.freeze([]), Object.freeze([1]), Object.freeze({ length: 1, 0: "a" })]) {
  equal("frozen", Array.prototype.sort.call(list), list);
}
let reads = 0;
Array.prototype.sort.call({ length: 1, get 0() { return ++reads; } });
equal("one element", reads, 0);
let refused;
try {
  [].sort({});
} catch (error) {
  refused = error;
}
equal("comparator", refused instanceof TypeError && refused.message !== "", true);
