// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Smaller rules for the built-in functions and objects.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${what}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
};
const thrown = (run) => {
  try {
    run();
    return "nothing";
  } catch (error) {
    return error.constructor.name;
  }
};
const attributes = (object, name) => {
  const { writable, enumerable, configurable } =
    Object.getOwnPropertyDescriptor(object, name);
  return [
    writable && "writable",
    enumerable && "enumerable",
    configurable && "configurable",
  ]
    .filter(Boolean)
    .join(" ");
};

// Attributes and prototypes.
const AsyncFunction = (async () => {}).constructor;
const GeneratorFunction = function* () {}.constructor;
equal(
  "unscopables",
  attributes(Array.prototype, Symbol.unscopables),
  "configurable",
);
equal(
  "AsyncFunction",
  attributes(AsyncFunction.prototype, "constructor"),
  "configurable",
);
equal(
  "GeneratorFunction",
  attributes(GeneratorFunction.prototype, "constructor"),
  "configurable",
);
equal(
  "parent of AsyncFunction",
  Object.getPrototypeOf(AsyncFunction),
  Function,
);
equal(
  "parent of GeneratorFunction",
  Object.getPrototypeOf(GeneratorFunction),
  Function,
);
equal(
  "prototype of a generator",
  attributes(new GeneratorFunction(), "prototype"),
  "writable",
);

// The prototype of Object.prototype stays null.
equal("null", Reflect.setPrototypeOf(Object.prototype, null), true);
equal("an object", Reflect.setPrototypeOf(Object.prototype, {}), false);
equal(
  "by Object",
  thrown(() => Object.setPrototypeOf(Object.prototype, [])),
  "TypeError",
);
equal("it is extensible", Object.isExtensible(Object.prototype), true);

// Functions behind proxies are functions.
const callable = new Proxy(() => {}, {});
equal(
  "toString",
  Object.prototype.toString.call(callable),
  "[object Function]",
);
equal(
  "toString of a proxy of an array",
  Object.prototype.toString.call(new Proxy([], {})),
  "[object Array]",
);

// The Date method converts with ToPrimitive, which looks for the symbol.
const hints = [];
const date = {
  [Symbol.toPrimitive]: (hint) => {
    hints.push(hint);
    return 1;
  },
  toISOString: () => "text",
};
equal("toJSON", Date.prototype.toJSON.call(date), "text");
equal("hint", hints.join(), "number");

// The separator is converted for an empty array too.
let converted = 0;
[].join({
  toString() {
    converted++;
    return "";
  },
});
equal("separator", converted, 1);

// The length may ask the same iterator for a value.
let inner;
const values = Array.prototype.values.call({
  get length() {
    if (inner === undefined) {
      inner = "asked";
      inner = values.next().value;
    }
    return 3;
  },
  0: "a",
  1: "b",
  2: "c",
});
equal("the outer call", values.next().value, "a");
equal("the inner call", inner, "a");
equal("the next call", values.next().value, "b");

// An element that a setter in the prototype takes.
{
  const array = [1, 2];
  const seen = [];
  Object.defineProperty(array, "2", {
    value: 3,
    writable: false,
    configurable: true,
  });
  equal(
    "unshift onto a read-only element",
    thrown(() => array.unshift(0)),
    "TypeError",
  );
  const parent = Object.create(Array.prototype, {
    2: { set: (value) => seen.push(value), configurable: true },
  });
  const child = Object.setPrototypeOf([1, 2], parent);
  child.unshift(0);
  equal(
    "unshift past a setter",
    `${seen.join()} ${Object.keys(child).join()} ${child.length}`,
    "2 0,1 3",
  );
}

// A detached or shortened buffer.
const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
const view = new DataView(buffer, 2, 2);
const open = new DataView(buffer, 2);
equal(
  "sizes",
  `${view.byteLength} ${view.byteOffset} ${open.byteLength}`,
  "2 2 2",
);
buffer.resize(1);
equal(
  "out of bounds",
  `${view.byteLength} ${view.byteOffset} ${open.byteLength}`,
  "0 0 0",
);
buffer.resize(8);
equal(
  "back in bounds",
  `${view.byteLength} ${view.byteOffset} ${open.byteLength}`,
  "2 2 6",
);
buffer.transfer();
equal(
  "a detached buffer stays resizable",
  `${buffer.resizable} ${buffer.byteLength} ${buffer.maxByteLength}`,
  "true 0 0",
);
equal(
  "views of a detached buffer",
  `${view.byteLength} ${view.byteOffset}`,
  "0 0",
);

// Texts that Unicode calls equivalent are equal.
equal("composed and decomposed", "\u00e9".localeCompare("e\u0301"), 0);
equal(
  "order",
  "e".localeCompare("\u00e9") < 0 && "\u00e9".localeCompare("f") < 0,
  true,
);

// Atomics.pause has no parameters.
equal(
  "pause",
  `${Atomics.pause.length} ${Atomics.pause("text")}`,
  "0 undefined",
);

// Parameters and body are parsed on their own before they are put together.
for (const texts of [
  ["/*", "*/) {"],
  [") { return function (", "}"],
  ["a = `", "` ) {"],
  ["a", "}; function g() {"],
  ["a", "} /*", "*/"],
]) {
  for (const constructor of [Function, AsyncFunction, GeneratorFunction]) {
    equal(
      `${constructor.name} of ${texts}`,
      thrown(() => constructor(...texts)),
      "SyntaxError",
    );
  }
}
equal("comments at the end", Function("a //", "return a // b")(5), 5);
equal(
  "text",
  String(Function("a", "b", "return a")),
  "function anonymous(a,b\n) {\nreturn a\n}",
);
