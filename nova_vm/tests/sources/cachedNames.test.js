// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// A name that looks like a number is the same name as the number, also where
// the engine remembers how the last lookup of a name went.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
    throw new Error(
      `${what}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
};
const often = (run) => {
  let last;
  for (let i = 0; i < 5; i++) last = run(i);
  return last;
};

{
  const read = (object) => object["1"];
  const parent = {};
  const object = Object.create(parent);
  equal(
    "missing",
    often(() => read(object)),
    undefined,
  );
  parent[1] = "parent";
  equal("added to the prototype", read(object), "parent");
  object[1] = "own";
  equal("added to the object", read(object), "own");
  delete object[1];
  equal("deleted from the object", read(object), "parent");
  Object.setPrototypeOf(object, { 1: "other" });
  equal("another prototype", read(object), "other");
  equal("an array", read([1, 2, 3]), 2);
  equal("a string", read("abc"), "b");
}
{
  const write = (object, value) => {
    object["1"] = value;
  };
  const parent = {};
  const object = Object.create(parent);
  often((i) => {
    write(object, i);
    delete object[1];
  });
  const seen = [];
  Object.defineProperty(parent, "1", {
    set: (value) => seen.push(value),
    configurable: true,
  });
  write(object, "set");
  equal("a setter in the prototype", seen.join(), "set");
  equal("nothing was added", Object.keys(object).length, 0);
}
{
  const has = (object) => object["2"]?.name ?? "none";
  const parent = {};
  const object = Object.create(parent);
  often(() => has(object));
  parent[2] = { name: "two" };
  equal("an optional chain", has(object), "two");
}

// Quoted names, numbers, and big integers are names of the same kind.
const {
  "1": one,
  2: two,
  0x3: three,
  1e21: big,
  5n: five,
  0.5: half,
  "a b": spaced,
} = {
  1: "one",
  "2": "two",
  3: "three",
  "1e+21": "big",
  5: "five",
  "0.5": "half",
  "a b": "spaced",
};
equal(
  "destructuring",
  [one, two, three, big, five, half, spaced].join(),
  "one,two,three,big,five,half,spaced",
);
const functions = {
  1: function () {},
  "2": () => {},
  0x10: class {},
  1e21: () => {},
  5n: () => {},
  "a b": () => {},
  0.5: () => {},
  "": () => {},
  "7"() {},
  get 8() {
    return 8;
  },
};
equal(
  "names of functions",
  Object.getOwnPropertyNames(functions)
    .map((name) => Object.getOwnPropertyDescriptor(functions, name).value?.name)
    .join("|"),
  "1|2|5|7||16|1e+21|a b|0.5|",
);
equal(
  "name of a getter",
  Object.getOwnPropertyDescriptor(functions, "8").get.name,
  "get 8",
);
class Fields {
  0 = () => {};
  "1" = () => {};
  1e21 = () => {};
  "a b" = function () {};
  static 0x10 = class {};
  static "constructor2" = () => {};
}
equal(
  "names in fields",
  Object.entries(new Fields())
    .map(([name, { name: own }]) => `${name}=${own}`)
    .join(),
  "0=0,1=1,1e+21=1e+21,a b=a b",
);
equal(
  "names in static fields",
  `${Fields[16].name},${Fields.constructor2.name}`,
  "16,constructor2",
);

// Integers come first, in ascending order. A later property replaces an
// earlier one of the same name, but keeps its place.
equal(
  "order",
  Object.keys({ b: 1, 2: 1, a: 1, "1": 1, "-1": 1, "01": 1, 1.5: 1 }).join(),
  "1,2,b,a,-1,01,1.5",
);
equal(
  "the same name twice",
  JSON.stringify({ a: 1, 1: 2, "a": 3, "1": 4, b: 5, a: 6 }),
  '{"1":4,"a":6,"b":5}',
);
