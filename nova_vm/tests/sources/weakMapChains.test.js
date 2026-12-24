// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Collections keep what a WeakMap leads to from one of its keys. Private fields
// that were compiled to weak maps can form long chains.

const collect = () => {
  for (let i = 0; i < 3; i++) new ArrayBuffer(4_000_000);
};
const next = new WeakMap();
const names = new WeakMap();

// The value of each link is the next key, or an object that contains it.
const chain = (length, create) => {
  const first = {};
  let last = first;
  for (let i = 0; i < length; i++) {
    const added = create(i);
    names.set(last, i);
    next.set(last, i % 2 === 0 ? { value: added } : added);
    last = added;
  }
  return first;
};
const check = (first, length, when) => {
  let found = 0;
  for (let key = first; next.has(key); found++) {
    if (names.get(key) !== found)
      throw new Error(`a wrong name at ${found} ${when}`);
    const value = next.get(key);
    key = found % 2 === 0 ? value.value : value;
  }
  if (found !== length)
    throw new Error(`${found} of ${length} links are left ${when}`);
};

const long = chain(50_000, () => ({}));
const mixed = chain(
  200,
  (i) => [() => {}, [], new Map(), {}, Symbol("key")][i % 5],
);
collect();
check(long, 50_000, "after a collection");
check(mixed, 200, "after a collection");

// Chains that nothing leads to go, with the numbers in them.
for (let round = 0; round < 40; round++) {
  const lost = chain(100, () => ({}));
  names.set(lost, new Array(100_000).fill(round));
}
collect();
check(long, 50_000, "at the end");
check(mixed, 200, "at the end");
