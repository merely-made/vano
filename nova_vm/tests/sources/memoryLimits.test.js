// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Programs that ask for more memory or stack than there is get a RangeError.

const throws = (what, f) => {
  try {
    f();
  } catch (error) {
    if (error instanceof RangeError) return;
    throw new Error(`${what}: expected a RangeError, got ${String(error)}`);
  }
  throw new Error(`${what}: expected a RangeError, got no error`);
};

// Strings.
const half = "x".repeat(2 ** 29);
throws("repeat", () => "ab".repeat(2 ** 30));
throws("padStart", () => "".padStart(2 ** 31));
throws("addition", () => half + half);
throws("template", () => `${half}${half}`);
throws("concat", () => half.concat(half));
throws("join", () => Array(2 ** 20).join("x".repeat(2 ** 11)));
throws("join of a huge list", () => [].join.call({ length: 2 ** 53 - 1 }));

// Lists of arguments.
throws("apply", () => Math.max.apply(null, { length: 2 ** 32 }));
throws("Reflect.apply", () => Reflect.apply(Math.max, null, { length: 2 ** 53 - 1 }));
throws("Reflect.construct", () => Reflect.construct(Array, { length: 2 ** 32 }));

// Nested values.
throws("flat of a list that contains itself", () => {
  const list = [];
  list[0] = list;
  list.flat(Infinity);
});
throws("flat of deep lists", () => {
  let list = [];
  for (let i = 0; i < 200000; i++) list = [list];
  list.flat(Infinity);
});
for (const [what, f] of [
  ["get", (proxy) => proxy.x],
  ["set", (proxy) => (proxy.x = 1)],
  ["has", (proxy) => "x" in proxy],
  ["delete", (proxy) => delete proxy.x],
  ["getPrototypeOf", (proxy) => Object.getPrototypeOf(proxy)],
  ["setPrototypeOf", (proxy) => Object.setPrototypeOf(proxy, null)],
  ["ownKeys", (proxy) => Object.keys(proxy)],
  ["isExtensible", (proxy) => Object.isExtensible(proxy)],
  ["preventExtensions", (proxy) => Object.preventExtensions(proxy)],
  ["getOwnPropertyDescriptor", (proxy) => Object.getOwnPropertyDescriptor(proxy, "x")],
  ["defineProperty", (proxy) => Object.defineProperty(proxy, "x", { value: 1 })],
]) {
  let proxy = {};
  for (let i = 0; i < 100000; i++) proxy = new Proxy(proxy, {});
  throws(`${what} of a chain of proxies`, () => f(proxy));
}
throws("call of a chain of proxies", () => {
  let proxy = () => {};
  for (let i = 0; i < 100000; i++) proxy = new Proxy(proxy, {});
  proxy();
});
throws("construct of a chain of proxies", () => {
  let proxy = function () {};
  for (let i = 0; i < 100000; i++) proxy = new Proxy(proxy, {});
  new proxy();
});

// These don't need any stack.
let list = [];
for (let i = 0; i < 100000; i++) list = new Proxy(list, {});
if (!Array.isArray(list)) throw new Error("Array.isArray of a chain of proxies");
