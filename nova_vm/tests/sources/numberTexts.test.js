// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Texts of numbers, numbers from texts, and conversions of large numbers.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};

for (const [source, expected] of [
  ["(-3).toExponential()", "-3e+0"],
  ["(12345).toExponential(2)", "1.23e+4"],
  ["(0.00015).toExponential(1)", "1.5e-4"],
  ["(0).toExponential(2)", "0.00e+0"],
  ["(1e21).toExponential()", "1e+21"],
  ["(25).toExponential(0)", "3e+1"],
  ["(5e-324).toExponential()", "5e-324"],
  ["NaN.toExponential(200)", "NaN"],
  ["(-3.25).toPrecision(2)", "-3.3"],
  ["(1e21).toPrecision(3)", "1.00e+21"],
  ["(123.456).toPrecision(4)", "123.5"],
  ["(0.000001).toPrecision(2)", "0.0000010"],
  ["(0.0000001).toPrecision(2)", "1.0e-7"],
  ["(99.99).toPrecision(3)", "100"],
  ["(0).toPrecision(3)", "0.00"],
  ["(-1.5).toFixed(0)", "-2"],
  ["(2.5).toFixed(0)", "3"],
  ["(1.005).toFixed(2)", "1.00"],
  ["(1e21).toFixed(2)", "1e+21"],
  ["(-0.0000001).toFixed(2)", "-0.00"],
  ["(255).toString(16)", "ff"],
  ["(-255.5).toString(16)", "-ff.8"],
  ["(0.5).toString(2)", "0.1"],
  ["(2 ** 60).toString(2)", "1" + "0".repeat(60)],
  ["(35).toString(36)", "z"],
  ["NaN.toString(2)", "NaN"],
  ["(-Infinity).toString(2)", "-Infinity"],
]) {
  equal(source, new Function(`return ${source}`)(), expected);
}

for (const [source, expected] of [
  ["parseInt('1'.repeat(400))", Infinity],
  ["parseInt('-' + '1'.repeat(400))", -Infinity],
  ["parseInt('123456789012345678901234567890')", 123456789012345678901234567890],
  ["parseInt('9007199254740993')", 9007199254740992],
  ["parseInt('1' + '0'.repeat(70), 2)", 2 ** 70],
  ["parseInt('0x' + 'f'.repeat(20))", 2 ** 80],
  ["parseInt('-0')", -0],
  ["parseInt('0x')", NaN],
  ["parseInt('0x1g')", 1],
  ["parseInt('12', 1)", NaN],
  ["parseInt('zz', 36)", 1295],
  ["parseInt(null, 36)", 1112745],
  ["parseInt(false, 16)", 250],
  ["parseInt(undefined)", NaN],
  ["parseInt('100', 4294967298)", 4],
  ["parseFloat('-.5e-2x')", -0.005],
  ["parseFloat('5e+')", 5],
  ["parseFloat('inf')", NaN],
  ["parseFloat('Infinityx')", Infinity],
  ["parseFloat('1_0')", 1],
  ["Number('1_000')", NaN],
  ["Number('inf')", NaN],
  ["Number('nan')", NaN],
  ["Number('+0x10')", NaN],
  ["Number('0b' + '1'.repeat(60))", 2 ** 60],
  ["Number('0x20000000000003')", 9007199254740996],
  ["Number('1.e5')", 100000],
  ["Number('.')", NaN],
  ["Number('\\ufeff1')", 1],
  ["(0).toLocaleString()", "0"],
  ["(-0).toLocaleString()", "-0"],
  ["(999).toLocaleString()", "999"],
  ["(1234567.891).toLocaleString()", "1,234,567.891"],
  ["(-1234.5).toLocaleString()", "-1,234.5"],
  ["(999.9995).toLocaleString()", "1,000"],
  ["(1.0005).toLocaleString()", "1.001"],
  ["(0.0004).toLocaleString()", "0"],
  ["(-1e-7).toLocaleString()", "-0"],
  ["(2 ** 80).toLocaleString()", "1,208,925,819,614,629,200,000,000"],
  ["NaN.toLocaleString()", "NaN"],
  ["(-Infinity).toLocaleString()", "-\u221e"],
  ["(123456789012345678901234567890n).toLocaleString()", "123,456,789,012,345,678,901,234,567,890"],
  ["(-1000n).toLocaleString()", "-1,000"],
  ["[1234.5, null, 'a', 5678n].toLocaleString()", "1,234.5,,a,5,678"],
  ["new Float64Array([1234.5, 2]).toLocaleString()", "1,234.5,2"],
  ["1e20 | 0", 1661992960],
  ["1e20 >>> 0", 1661992960],
  ["(2 ** 40 + 5) | 0", 5],
  ["(2 ** 53 + 2 ** 33) >> 0", 0],
  ["1e308 | 0", 0],
  ["-(2 ** 40 + 5) | 0", -5],
  ["Math.clz32(2 ** 32 + 1)", 31],
  ["Math.imul(2 ** 53 - 1, 3)", -3],
  ["new Int8Array([1e20 + 65536 * 3])[0]", 0],
  ["new Int16Array([2 ** 53 + 2 ** 9])[0]", 512],
  ["new Uint8Array([-1e20])[0]", 0],
  ["new Uint8ClampedArray([1e20])[0]", 255],
  ["new Uint32Array([2 ** 40 + 7])[0]", 7],
]) {
  equal(source, new Function(`return ${source}`)(), expected);
}

for (const [number, radix, text] of [
  [2 ** 53, 36, "2gosa7pa2gw"],
  [2 ** 53, 7, "5350140446150306054"],
  [2 ** 53 + 2, 16, "20000000000002"],
  [1e21, 16, "3635c9adc5dea00000"],
]) {
  if (number.toString(radix) !== text) {
    throw new Error(`(${number}).toString(${radix}): expected ${text}, got ${number.toString(radix)}`);
  }
}
