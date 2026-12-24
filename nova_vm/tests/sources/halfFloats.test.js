// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Numbers of 16 bits: Math.f16round, Float16Array, and the DataView methods.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${what}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
};

// The nearest number with 11 significant bits, of two equally near ones the
// even one.
const nearest = (x) => {
  const size = Math.abs(x);
  if (size === 0 || size !== size) return x;
  if (size >= 65520) return x < 0 ? -Infinity : Infinity;
  let exponent = -14;
  while (2 ** (exponent + 1) <= size) exponent++;
  const unit = 2 ** (exponent - 10);
  const units = Math.floor(size / unit);
  const rest = size / unit - units;
  const rounded =
    (rest > 0.5 || (rest === 0.5 && units % 2 === 1) ? units + 1 : units) *
    unit;
  return x < 0 ? -rounded : rounded;
};

const view = new DataView(new ArrayBuffer(8));
const array = new Float16Array(1);
const check = (x) => {
  const expected = nearest(x);
  equal(`f16round(${x})`, Math.f16round(x), expected);
  array[0] = x;
  equal(`Float16Array element ${x}`, array[0], expected);
  view.setFloat16(1, x);
  equal(`getFloat16 after setFloat16(${x})`, view.getFloat16(1), expected);
  view.setFloat16(1, x, true);
  equal(`the other byte order, ${x}`, view.getFloat16(1, true), expected);
};
for (const x of [
  0,
  -0,
  1,
  -1,
  0.1,
  1 / 3,
  65504,
  65519.99,
  65520,
  -65520,
  1e300,
  Infinity,
  -Infinity,
  NaN,
  2 ** -24,
  2 ** -25,
  2 ** -25 * (1 + 2 ** -52),
  2 ** -26,
  5e-324,
  2 ** -14,
  2 ** -14 - 2 ** -26,
  // Rounding to 32 bits first gives another result for these.
  1.00048828125000022204,
  1 + 2 ** -11 + 2 ** -40,
  1 + 3 * 2 ** -11 - 2 ** -40,
  2049 + 2 ** -30,
]) {
  check(x);
  check(-x);
}
let seed = 1;
const random = () => {
  seed = (Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x9e3779b9) >>> 0;
  return seed / 2 ** 32;
};
for (let i = 0; i < 2000; i++) {
  const exponent = Math.floor(random() * 46) - 28;
  check((1 + random()) * 2 ** exponent);
  check((1 + Math.floor(random() * 4096) / 4096) * 2 ** exponent);
}

// All values survive a round trip through the number type.
const bits = new Uint16Array(65536).map((_, i) => i);
const values = new Float16Array(bits.buffer);
const copy = new Uint16Array(Float16Array.from(values).buffer);
for (let i = 0; i < 65536; i++) {
  if (values[i] === values[i]) equal(`bits ${i}`, copy[i], i);
  else
    equal(
      `not a number, ${i}`,
      (i & 0x7c00) === 0x7c00 && (i & 0x3ff) !== 0,
      true,
    );
}

equal(
  "bytes per element",
  `${Float16Array.BYTES_PER_ELEMENT},${Float16Array.prototype.BYTES_PER_ELEMENT}`,
  "2,2",
);
equal("tag", Object.prototype.toString.call(array), "[object Float16Array]");
equal("byte length", new Float16Array(3).byteLength, 6);
equal(
  "sorted",
  new Float16Array([3, NaN, 0, -0, -1, Infinity]).sort().join(),
  "-1,0,0,3,Infinity,NaN",
);
equal(
  "negative zero first",
  1 / new Float16Array([0, -0]).sort()[0],
  -Infinity,
);
equal("indexOf", new Float16Array([1.1, 2]).indexOf(Math.f16round(1.1)), 0);
equal(
  "fill and with",
  new Float16Array(2).fill(0.1).with(1, 0.2).join(),
  `${nearest(0.1)},${nearest(0.2)}`,
);
equal(
  "from other arrays",
  new Float16Array(new Float64Array([0.1, 1e9])).join(),
  `${nearest(0.1)},Infinity`,
);
equal(
  "to other arrays",
  new Uint8Array(new Float16Array([1.9, -1, 300])).join(),
  "1,255,44",
);
const shared = new Float16Array(new SharedArrayBuffer(4));
shared.set([0.1, 7]);
equal("shared memory", shared.join(), `${nearest(0.1)},7`);
let thrown;
try {
  new Float16Array(new BigInt64Array(1));
} catch (error) {
  thrown = error;
}
equal("from big integers", thrown instanceof TypeError, true);
