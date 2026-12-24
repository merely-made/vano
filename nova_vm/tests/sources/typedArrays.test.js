// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

"use strict";

const numbers = [
  Int8Array,
  Uint8Array,
  Uint8ClampedArray,
  Int16Array,
  Uint16Array,
  Int32Array,
  Uint32Array,
  Float32Array,
  Float64Array,
];
if (typeof Float16Array !== "undefined") {
  numbers.push(Float16Array);
}
const bigInts = [BigInt64Array, BigUint64Array];

function equal(actual, expected, message) {
  if (!Object.is(actual, expected)) {
    throw new Error(`${message}: ${String(actual)} instead of ${String(expected)}`);
  }
}
function elements(actual, expected, message) {
  equal(Array.from(actual).join(), expected.join(), message);
}
function throws(expected, callback, message) {
  let error;
  try {
    callback();
  } catch (thrown) {
    error = thrown;
  }
  equal(error?.constructor, expected, message);
}

// A list of 1, 2, 3, 4 whose memory can shrink and grow.
function resizable(TA) {
  const convert = bigInts.includes(TA) ? BigInt : Number;
  const buffer = new ArrayBuffer(4 * TA.BYTES_PER_ELEMENT, {
    maxByteLength: 8 * TA.BYTES_PER_ELEMENT,
  });
  const list = new TA(buffer);
  for (let i = 0; i < 4; i++) {
    list[i] = convert(i + 1);
  }
  return {
    list,
    convert,
    // An argument that changes the length of the list when it is read.
    resizeTo(length, value) {
      return {
        valueOf() {
          buffer.resize(length * TA.BYTES_PER_ELEMENT);
          return value;
        },
      };
    },
  };
}

for (const TA of [...numbers, ...bigInts]) {
  const missing = numbers.indexOf(TA) >= numbers.indexOf(Float32Array) ? NaN : 0;
  const isBigInt = bigInts.includes(TA);

  // slice: elements that are gone stay zero.
  for (const [length, start, end, expected] of [
    [0, 0, undefined, [0, 0, 0, 0]],
    [0, 1, 3, [0, 0]],
    [0, 4, undefined, []],
    [1, 1, undefined, [0, 0, 0]],
    [2, 1, undefined, [2, 0, 0]],
    [2, 3, undefined, [0]],
    [6, 1, undefined, [2, 3, 4]],
  ]) {
    let { list, resizeTo } = resizable(TA);
    elements(list.slice(resizeTo(length, start), end), expected, `${TA.name} slice at ${start}, ${length} left`);
    if (end === undefined) {
      ({ list, resizeTo } = resizable(TA));
      elements(list.slice(start, resizeTo(length, 4)), expected, `${TA.name} slice to the end, ${length} left`);
    }
  }

  // with: elements that are gone are undefined.
  for (const length of [1, 2]) {
    for (const change of [
      ({ list, convert, resizeTo }) => list.with(resizeTo(length, 0), convert(9)),
      ({ list, convert, resizeTo }) => list.with(0, resizeTo(length, convert(9))),
    ]) {
      if (isBigInt) {
        throws(TypeError, () => change(resizable(TA)), `${TA.name} with, ${length} left`);
      } else {
        const expected = [9, length > 1 ? 2 : missing, missing, missing];
        elements(change(resizable(TA)), expected, `${TA.name} with, ${length} left`);
      }
    }
  }
  {
    const { list, convert, resizeTo } = resizable(TA);
    throws(RangeError, () => list.with(resizeTo(1, 3), convert(9)), `${TA.name} with an index that is gone`);
  }

  // copyWithin: only what is left is copied.
  for (const [length, target, start, expected] of [
    [0, 0, 1, []],
    [1, 0, 1, [1]],
    [2, 0, 1, [2, 2]],
    [3, 1, 0, [1, 1, 2]],
    [2, 3, 0, [1, 2]],
    [2, 0, 3, [1, 2]],
    [6, 2, 0, [1, 2, 1, 2, 0, 0]],
  ]) {
    const { list, resizeTo } = resizable(TA);
    elements(list.copyWithin(resizeTo(length, target), start), expected, `${TA.name} copyWithin, ${length} left`);
  }

  // filter: elements that are gone are undefined.
  {
    const { list, resizeTo } = resizable(TA);
    const seen = [];
    const filter = () =>
      list.filter((element, index) => {
        if (index === 1) {
          resizeTo(2, 0).valueOf();
        }
        seen.push(element);
        return true;
      });
    if (isBigInt) {
      throws(TypeError, filter, `${TA.name} filter`);
    } else {
      elements(filter(), [1, 2, missing, missing], `${TA.name} filter`);
    }
    equal(seen.map(String).join(), "1,2,undefined,undefined", `${TA.name} filter arguments`);
  }
}

// Methods can create another kind of list, and lists can share memory.
function withSpecies(list, create) {
  list.constructor = { [Symbol.species]: create };
  return list;
}
const values = [-300, -1.5, 0, 1.5, 127, 128, 255, 256, 65536, 4294967296];
for (const Source of numbers) {
  for (const Target of numbers) {
    const source = new Source(values);
    const expected = new Target(Array.from(source));
    const name = `${Source.name} to ${Target.name}`;
    const target = new Target(values.length);
    target.set(source);
    elements(target, expected, `${name}, set`);
    elements(new Target(source), expected, `${name}, constructor`);
    elements(Target.from(source), expected, `${name}, from`);
    withSpecies(source, function (length) {
      return new Target(length);
    });
    elements(source.slice(), expected, `${name}, slice`);
    elements(source.filter(() => true), expected, `${name}, filter`);
    elements(source.map((element) => element), expected, `${name}, map`);
    // A result that starts in the middle of other memory.
    withSpecies(source, function (length) {
      const memory = new Target(length + 2).fill(1);
      return new Target(memory.buffer, Target.BYTES_PER_ELEMENT, length);
    });
    const filtered = source.filter((_, index) => index % 2 === 1);
    elements(filtered, expected.filter((_, index) => index % 2 === 1), `${name}, filter with an offset`);
    const around = new Target(filtered.buffer);
    equal(around[0] + around.at(-1), 2, `${name}, memory around the result`);
  }
}
{
  // Source and result in the same memory: element by element.
  const bytes = new Uint8Array(16);
  bytes.set([1, 2, 3, 4, 5, 6, 7, 8]);
  withSpecies(bytes, function (length) {
    return new Uint16Array(bytes.buffer, 0, length);
  });
  elements(bytes.slice(4, 8), [5, 6, 7, 8], "slice into its own memory");
  const words = new Uint16Array([1, 2, 3, 4, 5, 6]);
  withSpecies(words, function (length) {
    return new Uint8Array(words.buffer, 0, length);
  });
  elements(words.slice(2, 5), [3, 4, 5], "slice into its own memory, narrower");
}
{
  // Only a new length is checked, not the length of a new view.
  const list = withSpecies(new Uint8Array(8), function () {
    return new Uint8Array(2);
  });
  equal(list.subarray(0, 4).length, 2, "subarray with a shorter result");
  throws(TypeError, () => list.slice(0, 4), "slice with a shorter result");
  throws(TypeError, () => list.filter(() => true), "filter with a shorter result");
}

// Shared memory.
if (typeof SharedArrayBuffer !== "undefined") {
  for (const TA of numbers) {
    const list = new TA(new SharedArrayBuffer(6 * TA.BYTES_PER_ELEMENT));
    list.set([1, 2, 3, 2, 1, 0]);
    equal(list.lastIndexOf(2), 3, `${TA.name} shared, lastIndexOf`);
    equal(list.lastIndexOf(2, 2), 1, `${TA.name} shared, lastIndexOf from 2`);
    equal(list.lastIndexOf(9), -1, `${TA.name} shared, lastIndexOf of a missing number`);
    equal(list.indexOf(2), 1, `${TA.name} shared, indexOf`);
    list.set([NaN, 0, -0]);
    const hasNaN = Number.isNaN(list[0]);
    equal(list.indexOf(NaN), -1, `${TA.name} shared, indexOf(NaN)`);
    equal(list.lastIndexOf(NaN), -1, `${TA.name} shared, lastIndexOf(NaN)`);
    equal(list.includes(NaN), hasNaN, `${TA.name} shared, includes(NaN)`);
    equal(list.indexOf(-0), hasNaN ? 1 : 0, `${TA.name} shared, indexOf(-0)`);
    equal(list.lastIndexOf(0, 2), 2, `${TA.name} shared, lastIndexOf(0)`);
    for (const Target of numbers) {
      const name = `${TA.name} and shared ${Target.name}`;
      const source = new TA(values);
      const expected = new Target(Array.from(source));
      const shared = new Target(new SharedArrayBuffer(values.length * Target.BYTES_PER_ELEMENT));
      shared.set(source);
      elements(shared, expected, `${name}, set`);
      const back = new TA(values.length);
      back.set(shared);
      elements(back, new TA(Array.from(expected)), `${name}, set back`);
      shared.fill(0);
      withSpecies(source, function () {
        return shared;
      });
      source.filter(() => true);
      elements(shared, expected, `${name}, filter`);
    }
  }
}
