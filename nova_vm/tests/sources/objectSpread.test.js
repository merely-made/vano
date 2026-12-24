// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

// Copies made with `{ ...source }`. A copy of a plain object starts out with
// the same shape, but the two have nothing to do with each other afterwards.

function check(what, actual, expected) {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${what}: ${String(actual)} instead of ${String(expected)}`,
    );
  }
}

function describe(object) {
  return Reflect.ownKeys(object)
    .map((key) => {
      const { value, writable, enumerable, configurable } =
        Object.getOwnPropertyDescriptor(object, key);
      return `${String(key)}=${String(value)}/${writable}/${enumerable}/${configurable}`;
    })
    .join();
}

const plain = "true/true/true";

{
  const source = { b: 1, 2: "two", a: undefined, 1: "one" };
  const copy = { ...source };
  check(
    "plain",
    describe(copy),
    `1=one/${plain},2=two/${plain},b=1/${plain},a=undefined/${plain}`,
  );
  copy.b = "changed";
  copy.c = "added";
  delete copy.a;
  source.d = "later";
  check("copy", Object.keys(copy).join(), "1,2,b,c");
  check("source", Object.keys(source).join(), "1,2,b,a,d");
  check("source value", source.b, 1);
  check("empty source", describe({ ...{} }), "");
}

{
  const frozen = Object.freeze({ a: 1, b: { deep: true } });
  const copy = { ...frozen };
  check("frozen source", Object.isExtensible(copy), true);
  copy.a = 2;
  copy.c = 3;
  check(
    "copy of a frozen object",
    describe(copy),
    `a=2/${plain},b=[object Object]/${plain},c=3/${plain}`,
  );
  check("same inner object", copy.b, frozen.b);
  check(
    "frozen object",
    describe(frozen),
    "a=1/false/true/false,b=[object Object]/false/true/false",
  );
}

{
  const symbol = Symbol("s");
  let reads = 0;
  const source = Object.defineProperties(
    { a: 1 },
    {
      hidden: { value: 2 },
      fixed: { value: 3, enumerable: true },
      read: {
        get() {
          reads++;
          return this.a + 3;
        },
        enumerable: true,
      },
      written: { set() {}, enumerable: true },
      [symbol]: { value: 5, enumerable: true },
    },
  );
  check(
    "accessors",
    describe({ ...source }),
    `a=1/${plain},fixed=3/${plain},read=4/${plain},written=undefined/${plain},Symbol(s)=5/${plain}`,
  );
  check("reads", reads, 1);
  const onlySetter = Object.defineProperty({}, "x", {
    set() {},
    enumerable: true,
  });
  check("only a setter", describe({ ...onlySetter }), `x=undefined/${plain}`);
}

{
  class Point {
    #secret = 1;
    x = 1;
    static hasSecret(object) {
      return #secret in object;
    }
  }
  const point = new Point();
  const copy = { ...point };
  check("prototype", Object.getPrototypeOf(copy), Object.prototype);
  check("instance", describe(copy), `x=1/${plain}`);
  check("private name", Point.hasSecret(copy), false);
  Object.setPrototypeOf(point, Object.prototype);
  check(
    "private name with the same prototype",
    Point.hasSecret({ ...point }),
    false,
  );
  const bare = Object.assign(Object.create(null), { x: 1 });
  check("no prototype", Object.getPrototypeOf({ ...bare }), Object.prototype);
}

{
  const source = { a: 1, b: 2 };
  check(
    "before",
    describe({ x: 0, ...source }),
    `x=0/${plain},a=1/${plain},b=2/${plain}`,
  );
  check(
    "after",
    describe({ ...source, a: 3, c: 4 }),
    `a=3/${plain},b=2/${plain},c=4/${plain}`,
  );
  check(
    "twice",
    describe({ ...source, ...{ b: 5, d: 6 } }),
    `a=1/${plain},b=5/${plain},d=6/${plain}`,
  );
  check("array", describe({ ...["x", "y"] }), `0=x/${plain},1=y/${plain}`);
  check("text", describe({ ..."hi" }), `0=h/${plain},1=i/${plain}`);
  check("nothing", describe({ ...null, ...undefined, ...1, ...true }), "");
}

// Copies of a value that has many copies already, with collections between.
{
  let copy = { a: 0, b: "text", c: [] };
  for (let i = 0; i < 200; i++) {
    copy = { ...copy };
    copy.a++;
    if (i % 50 === 0) new ArrayBuffer(4_000_000);
  }
  check(
    "chain of copies",
    `${copy.a} ${copy.b} ${copy.c.length}`,
    "200 text 0",
  );
}
