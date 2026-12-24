// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Values of the Math functions between their special cases, and exact sums.
"use strict";

const failures = [];
const check = (name, value, expected, tolerance = 0) => {
  if (Object.is(value, expected)) return;
  if (Math.abs(value - expected) <= Math.abs(expected) * tolerance) return;
  failures.push(`${name}: ${String(value)}, expected ${String(expected)}`);
};
const text = (list) => list.map((x) => (Object.is(x, -0) ? "-0" : String(x))).join();

for (const [y, x, angle] of [
  [1, 2, 0.4636476090008061],
  [2, 1, 1.1071487177940904],
  [1, -2, 2.677945044588987],
  [2, -1, 2.0344439357957027],
  [-1, -2, -2.677945044588987],
  [-2, -1, -2.0344439357957027],
  [-1, 2, -0.4636476090008061],
  [-2, 1, -1.1071487177940904],
  [1e-300, -1e300, Math.PI],
  [-1e-300, -1e300, -Math.PI],
  [3, 0, Math.PI / 2],
  [3, -0, Math.PI / 2],
  [-3, 0, -Math.PI / 2],
  [-3, -0, -Math.PI / 2],
  [0, 3, 0],
  [-0, 3, -0],
  [0, -3, Math.PI],
  [-0, -3, -Math.PI],
  [0, 0, 0],
  [-0, 0, -0],
  [0, -0, Math.PI],
  [-0, -0, -Math.PI],
  [1, Infinity, 0],
  [1, -Infinity, Math.PI],
  [-1, Infinity, -0],
  [-1, -Infinity, -Math.PI],
  [Infinity, -1, Math.PI / 2],
  [-Infinity, -1, -Math.PI / 2],
  [Infinity, Infinity, Math.PI / 4],
  [Infinity, -Infinity, (3 * Math.PI) / 4],
  [-Infinity, Infinity, -Math.PI / 4],
  [-Infinity, -Infinity, (-3 * Math.PI) / 4],
  [NaN, 1, NaN],
  [1, NaN, NaN],
]) {
  check(`atan2(${text([y, x])})`, Math.atan2(y, x), angle, 4e-16);
}
// The angle of a point on each of 720 rays.
for (let i = -359; i <= 360; i++) {
  const angle = (i * Math.PI) / 360;
  const value = Math.atan2(Math.sin(angle) * 7, Math.cos(angle) * 7);
  if (Math.abs(value - angle) > 1e-14) check(`atan2, ray ${i}`, value, angle);
}

for (const [name, values] of Object.entries({
  acos: [[-1, 3.141592653589793], [-0.5, 2.0943951023931957], [0.5, 1.0471975511965979], [1, 0]],
  acosh: [[1, 0], [2, 1.3169578969248166], [10, 2.993222846126381]],
  asin: [[-1, -1.5707963267948966], [-0.5, -0.5235987755982989], [0.5, 0.5235987755982989]],
  asinh: [[-2, -1.4436354751788103], [0.5, 0.48121182505960347], [10, 2.99822295029797]],
  atan: [[-10, -1.4711276743037347], [-1, -0.7853981633974483], [0.5, 0.4636476090008061]],
  atanh: [[-0.5, -0.5493061443340548], [0.25, 0.25541281188299536], [0.9, 1.4722194895832204]],
  cbrt: [[-27, -3], [2, 1.2599210498948732], [1000, 10]],
  cos: [[-2, -0.4161468365471424], [1, 0.5403023058681398], [3, -0.9899924966004454]],
  cosh: [[-1, 1.5430806348152437], [2, 3.7621956910836314]],
  exp: [[-1, 0.36787944117144233], [1, 2.718281828459045], [10, 22026.465794806718]],
  expm1: [[-1, -0.6321205588285577], [1e-10, 1.00000000005e-10], [1, 1.718281828459045]],
  log: [[0.5, -0.6931471805599453], [2, 0.6931471805599453], [10, 2.302585092994046]],
  log10: [[0.001, -3], [2, 0.3010299956639812], [1000, 3]],
  log1p: [[-0.5, -0.6931471805599453], [1e-10, 9.999999999500001e-11], [1, 0.6931471805599453]],
  log2: [[0.125, -3], [3, 1.584962500721156], [1024, 10]],
  sin: [[-2, -0.9092974268256817], [1, 0.8414709848078965], [3, 0.1411200080598672]],
  sinh: [[-1, -1.1752011936438014], [2, 3.626860407847019]],
  tan: [[-2, 2.185039863261519], [1, 1.5574077246549023], [3, -0.1425465430742778]],
  tanh: [[-1, -0.7615941559557649], [0.5, 0.46211715726000974], [3, 0.9950547536867305]],
})) {
  for (const [x, expected] of values) check(`${name}(${x})`, Math[name](x), expected, 1e-15);
}
check("sqrt(2)", Math.sqrt(2), 1.4142135623730951);
check("hypot(3, -4)", Math.hypot(3, -4), 5);
check("pow(-2, -3)", Math.pow(-2, -3), -0.125);

const max = Number.MAX_VALUE;
const unit = Number.EPSILON;
for (const [numbers, total] of [
  [[-1], -1],
  [[-0.1], -0.1],
  [[-max], -max],
  [[-max, -max], -Infinity],
  [[-max, -max, max], -max],
  [[-max, -(2 ** 969)], -max],
  [[-max, -(2 ** 970)], -Infinity],
  [[-max, -(2 ** 970), 5e-324], -max],
  [[-5e-324], -5e-324],
  [[-5e-324, -5e-324, -5e-324], -1.5e-323],
  [[-(2 ** -1022)], -(2 ** -1022)],
  [[-(2 ** -1021), 5e-324], -(2 ** -1021) + 5e-324],
  [[-1, -unit / 2], -1],
  [[-1, -unit / 2, -5e-324], -1 - unit],
  [[-1, -unit / 2, 5e-324], -1],
  [[-1 - unit, -unit / 2], -1 - 2 * unit],
  [[-1 - unit, -unit / 2, 5e-324], -1 - unit],
  [[-1, unit / 4], -1],
  [[-1, unit / 4, 5e-324], -1 + unit / 2],
  [[-1, -unit / 4], -1],
  [[1, -2], -1],
  [[1e30, 0.1, -1e30, -0.2], -0.1],
  [[-Infinity, max], -Infinity],
  [[-Infinity, Infinity], NaN],
  [[-0, -0], -0],
  [[-0, 0], 0],
  [[], -0],
]) {
  check(`sumPrecise([${text(numbers)}])`, Math.sumPrecise(numbers), total);
  check(`sumPrecise of an iterator, [${text(numbers)}]`, Math.sumPrecise(numbers.values()), total);
}

// The ends of the range of atanh, and small numbers.
for (const [x, expected] of [
  [0.5, 0.5493061443340548],
  [-0.5, -0.5493061443340548],
  [1 - 2 ** -53, 18.714973875118524],
  [-1 + 2 ** -53, -18.714973875118524],
  [1e-10, 1e-10],
  [-1e-300, -1e-300],
  [2 ** -28, 3.725290298461914e-9],
  [0.1, 0.10033534773107558],
  [1, Infinity],
  [-1, -Infinity],
  [-0, -0],
  [1.5, NaN],
]) {
  check(`atanh(${x})`, Math.atanh(x), expected, 2 ** -51);
}

// Rounding does not depend on the sign.
let seed = 1;
const random = () => {
  seed = Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x9e3779b9;
  return (seed >>> 0) / 2 ** 32;
};
for (let i = 0; i < 2000; i++) {
  const numbers = [];
  const range = i % 2 === 0 ? 8 : 600;
  for (let length = Math.floor(random() * 6) + 1; length > 0; length--) {
    const digits = Math.floor(random() * 2 ** (i % 3 === 0 ? 4 : 32)) - 2 ** (i % 3 === 0 ? 3 : 31);
    numbers.push(digits * 2 ** Math.floor((random() - 0.5) * range));
  }
  if (numbers.every((x) => x === 0)) continue;
  const sum = Math.sumPrecise(numbers);
  check(`sumPrecise([${text(numbers)}]) twice`, -Math.sumPrecise(numbers.map((x) => -x)) + 0, sum + 0);
}

// More numbers than the crate's small accumulator is used for.
const many = Array.from({ length: 2000 }, (_, i) => -(i + 0.5));
check("a long list", Math.sumPrecise(many), -2000000);
check("a long iterator", Math.sumPrecise(many.values()), -2000000);

if (failures.length !== 0) throw new Error(failures.join("\n"));
