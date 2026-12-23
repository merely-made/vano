// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Operators and conversions of BigInts that don't fit into 64 bits, and of
// BigInts together with other types.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const throws = (what, type, f) => {
  try {
    f();
  } catch (error) {
    if (error instanceof type) return;
    throw new Error(`${what}: expected ${type.name}, got ${String(error)}`);
  }
  throw new Error(`${what}: expected ${type.name}, got no error`);
};

const big = 2n ** 64n;
for (const [source, expected] of [
  ["big < 2 ** 64", false],
  ["big <= 2 ** 64", true],
  ["big == 2 ** 64", true],
  ["2 ** 64 == big", true],
  ["big + 1n > 2 ** 64", true],
  ["big + 1n == 2 ** 64", false],
  ["-big < -(2 ** 64)", false],
  ["-big < 5", true],
  ["-big < 5.5", true],
  ["5 < -big", false],
  ["5n < -big", false],
  ["-big - 1n < -big", true],
  ["9007199254740993n > 9007199254740992", true],
  ["9007199254740993n == 9007199254740992", false],
  ["1n < 1.5", true],
  ["2n > 1.5", true],
  ["1n == 1.5", false],
  ["-1n < -0.5", true],
  ["big < Infinity", true],
  ["big > -Infinity", true],
  ["big < NaN", false],
  ["big > NaN", false],
  ["0n == ''", true],
  ["1n == '1'", true],
  ["'0x10' == 16n", true],
  ["1n == '1.5'", false],
  ["'2' > 1n", true],
  ["1n < 'x'", false],
  ["1n >= 'x'", false],
  ["1n == true", true],
  ["0n == false", true],
]) {
  equal(source, new Function("big", `return ${source}`)(big), expected);
}

for (const [source, expected] of [
  ["BigInt.asIntN(64, 2n ** 63n)", "-9223372036854775808"],
  ["BigInt.asIntN(64, 2n ** 64n + 5n)", "5"],
  ["BigInt.asIntN(65, 2n ** 64n)", "-18446744073709551616"],
  ["BigInt.asIntN(8, -129n)", "127"],
  ["BigInt.asIntN(0, 5n)", "0"],
  ["BigInt.asIntN(200, -(2n ** 100n))", String(-(2n ** 100n))],
  ["BigInt.asUintN(64, -1n)", "18446744073709551615"],
  ["BigInt.asUintN(65, -1n)", "36893488147419103231"],
  ["BigInt.asUintN(1, 3n)", "1"],
  ["BigInt.asUintN(2 ** 53 - 1, 5n)", "5"],
  ["BigInt(2 ** 60)", "1152921504606846976"],
  ["BigInt(-(2 ** 70))", "-1180591620717411303424"],
  ["BigInt(Number.MAX_VALUE) % 1000007n", String(BigInt("0x1fffffffffffff") * (2n ** 971n) % 1000007n)],
  ["(-7n) / 2n", "-3"],
  ["(-7n) % 2n", "-1"],
  ["(-(2n ** 65n)) / (2n ** 64n)", "-2"],
  ["(-7n) >> 1n", "-4"],
  ["(-(2n ** 70n) - 1n) >> 70n", "-2"],
  ["(-5n) >> 1000n", "-1"],
  ["5n >> 1000n", "0"],
  ["1n << 70n", "1180591620717411303424"],
  ["(1n << 70n) >> 70n", "1"],
  ["1n << -1n", "0"],
  ["1n >> -70n", "1180591620717411303424"],
  ["(-1n) ** 3n", "-1"],
  ["0n ** 0n", "1"],
  ["2n ** 100n - 2n ** 100n", "0"],
  ["BigInt('')", "0"],
  ["BigInt(' -5 ')", "-5"],
  ["BigInt('0b11')", "3"],
  ["BigInt('0O17')", "15"],
]) {
  equal(source, String(new Function(`return ${source}`)()), expected);
}

for (const [source, type] of [
  ["2n ** (2n ** 40n)", RangeError],
  ["1n << (2n ** 40n)", RangeError],
  ["1n << (2n ** 70n)", RangeError],
  ["2n ** -1n", RangeError],
  ["1n / 0n", RangeError],
  ["1n % 0n", RangeError],
  ["BigInt(1.5)", RangeError],
  ["BigInt(NaN)", RangeError],
  ["BigInt.asIntN(-1, 0n)", RangeError],
  ["BigInt.asUintN(2 ** 53, 0n)", RangeError],
  ["BigInt('1_000')", SyntaxError],
  ["BigInt('0x-5')", SyntaxError],
  ["BigInt('-0x5')", SyntaxError],
  ["BigInt('+-5')", SyntaxError],
  ["BigInt('5n')", SyntaxError],
  ["BigInt('1e3')", SyntaxError],
  ["+1n", TypeError],
  ["1n + 1", TypeError],
  ["1n >>> 0n", TypeError],
]) {
  throws(source, type, new Function(`return ${source}`));
}

for (const [value, expected] of [
  [2n ** 64n, 2 ** 64],
  [2n ** 53n + 1n, 2 ** 53],
  [2n ** 53n + 3n, 2 ** 53 + 4],
  [2n ** 64n + 2048n, 2 ** 64],
  [2n ** 64n + 2049n, 2 ** 64 + 4096],
  [-(2n ** 1023n), -(2 ** 1023)],
  [2n ** 1024n, Infinity],
  [-(2n ** 1024n), -Infinity],
  [0n, 0],
]) {
  equal(`Number(${value})`.slice(0, 40), Number(value), expected);
}

// The same value is the same key, whatever way it was made.
const small = (2n ** 70n) / (2n ** 65n);
equal("strict equality", small === 32n, true);
equal("in a set", new Set([32n]).has(small), true);
equal("typed array", new BigInt64Array([2n ** 63n, 2n ** 64n + 1n]).join(), "-9223372036854775808,1");
equal("unsigned typed array", new BigUint64Array([-1n, 2n ** 64n + 1n]).join(), "18446744073709551615,1");
