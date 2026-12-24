// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

// Arrays and objects around the sizes at which their storage changes. Large
// ones get memory of their own, with room for what they need.

function check(what, actual, expected) {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${what}: ${String(actual)} instead of ${String(expected)}`,
    );
  }
}

// A buffer of this size makes the engine collect garbage, which moves the
// storages that stay.
function collect() {
  return new ArrayBuffer(4_000_000).byteLength;
}

const sizes = [4095, 4096, 4097, 65535, 65536, 65537, 70000];

for (const size of sizes) {
  const name = (what) => `${size} elements, ${what}`;

  const empty = new Array(size);
  check(name("length"), empty.length, size);
  check(name("first hole"), 0 in empty, false);
  check(name("last hole"), size - 1 in empty, false);
  empty[size - 1] = "last";
  empty.push("pushed");
  collect();
  check(name("keys"), Object.keys(empty).join(), `${size - 1},${size}`);
  check(name("pushed"), empty[size], "pushed");

  const full = new Array(size).fill(7);
  check(name("push"), full.push(8), size + 1);
  check(name("unshift"), full.unshift(6), size + 2);
  collect();
  check(name("start"), full[0], 6);
  check(name("second"), full[1], 7);
  check(name("before the end"), full[size], 7);
  check(name("end"), full[size + 1], 8);
  check(name("pop"), full.pop(), 8);
  check(name("shift"), full.shift(), 6);
  check(name("length again"), full.length, size);
  check(
    name("sum"),
    full.reduce((sum, value) => sum + value, 0),
    7 * size,
  );

  // Copies have values of their own.
  const copies = [
    full.slice(),
    full.concat(1, 2),
    full.toReversed(),
    full.with(5, "x"),
    [...full],
  ];
  full.fill(0);
  collect();
  check(name("slice"), copies[0].lastIndexOf(7), size - 1);
  check(name("concat"), copies[1].length, size + 2);
  check(name("end of concat"), copies[1][size + 1], 2);
  check(name("toReversed"), copies[2].indexOf(7), 0);
  check(name("with"), copies[3].indexOf("x"), 5);
  check(name("spread"), copies[4][size - 1], 7);

  // Removing in the middle, and putting more there.
  const removed = copies[0].splice(
    10,
    5,
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
  );
  check(name("removed"), removed.join(), "7,7,7,7,7");
  check(name("length after splice"), copies[0].length, size + 3);
  check(name("inserted"), copies[0].slice(9, 19).join(), "7,a,b,c,d,e,f,g,h,7");

  // What was cut off doesn't come back.
  copies[0].length = 12;
  copies[0].length = size + 100;
  check(name("cut off"), 12 in copies[0], false);
  check(name("kept"), copies[0][11], "b");
  check(name("end after cutting off"), size + 99 in copies[0], false);

  // Accessors and read-only elements move along.
  const special = [];
  Object.defineProperty(special, 0, {
    get() {
      return this.length;
    },
    configurable: true,
  });
  Object.defineProperty(special, 1, { value: "fixed" });
  special[size - 1] = 1;
  special.push(2);
  collect();
  check(name("accessor"), special[0], size + 1);
  special[1] = "changed";
  check(name("read-only"), special[1], "fixed");
  check(
    name("own keys"),
    Reflect.ownKeys(special).join(),
    `0,1,${size - 1},${size},length`,
  );
}

// One element at a high index doesn't take the memory of all before it.
{
  const sparse = ["first"];
  sparse[20_000_000] = "far";
  check("sparse length", sparse.length, 20_000_001);
  check("sparse start", sparse[0], "first");
  check("sparse end", sparse[20_000_000], "far");
  check("sparse middle", 10_000_000 in sparse, false);
}

// Many arrays that are just over the limits.
{
  const many = [];
  for (let i = 0; i < 40; i++) {
    const array = new Array(65_537);
    array[65_536] = i;
    many.push(array);
  }
  check(
    "many arrays",
    many.reduce((sum, array) => sum + array[65_536], 0),
    780,
  );
}

// Objects with many names.
{
  const object = {};
  for (let i = 0; i < 4100; i++) object["name" + i] = i;
  collect();
  check("names", Object.keys(object).length, 4100);
  check("first name", object.name0, 0);
  check("last name", object.name4099, 4099);
  const copy = { ...object };
  const assigned = Object.assign({ name4099: "own" }, object);
  for (let i = 4099; i > 4090; i--)
    check("delete", delete object["name" + i], true);
  collect();
  check("names left", Object.keys(object).length, 4091);
  check("deleted name", "name4091" in object, false);
  check("name before", object.name4090, 4090);
  check("delete in the middle", delete object.name4080, true);
  check("name after", object.name4090, 4090);
  check("names left after that", Object.keys(object).length, 4090);
  check("copy", copy.name4099, 4099);
  check("copied names", Object.keys(copy).length, 4100);
  check("first assigned name", Object.keys(assigned)[0], "name4099");
  check("assigned", assigned.name4099, 4099);
}
