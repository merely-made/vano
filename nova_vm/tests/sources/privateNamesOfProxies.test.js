// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Private names never reach a proxy's target or handler. A proxy has the
// private names that a class gives to the proxy itself.

const equal = (what, actual, expected) => {
  if (actual !== expected) {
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
const trapped = [];
const handler = new Proxy({}, { get(_, trap) { trapped.push(trap); } });

class A {
  #field = 1;
  #method() { return 2; }
  get #accessor() { return this.#field; }
  set #accessor(value) { this.#field = value; }
  static has(o) { return #field in o; }
  static hasMethod(o) { return #method in o; }
  static read(o) { return o.#field; }
  static write(o, value) { return (o.#field = value); }
  static add(o) { return o.#field++; }
  static call(o) { return o.#method(); }
  static get(o) { return o.#accessor; }
  static set(o, value) { return (o.#accessor = value); }
}

// A proxy of an instance.
for (const proxy of [new Proxy(new A(), handler), new Proxy(new Proxy(new A(), {}), {})]) {
  equal("field in a proxy", A.has(proxy), false);
  equal("method in a proxy", A.hasMethod(proxy), false);
  for (const name of ["read", "write", "add", "call", "get", "set"]) {
    throws(`${name} on a proxy`, TypeError, () => A[name](proxy, 1));
  }
}
equal("traps", trapped.join(), "");

// A proxy that a parent constructor returns.
{
  const defined = [];
  const target = {};
  const make = (handler) => function () { return new Proxy(target, handler); };
  class B extends make({
    defineProperty(target, key, descriptor) {
      defined.push(key);
      return Reflect.defineProperty(target, key, descriptor);
    },
  }) {
    #secret = 5;
    open = 6;
    #method() { return this.#secret; }
    static has(o) { return #secret in o; }
    static call(o) { return o.#method(); }
    static write(o, value) { o.#secret = value; }
  }
  const proxy = new B();
  equal("public field of a proxy", proxy.open, 6);
  equal("properties that the proxy was given", defined.join(), "open");
  equal("private field of a proxy", B.has(proxy), true);
  equal("private field of its target", B.has(target), false);
  equal("private method of a proxy", B.call(proxy), 5);
  B.write(proxy, 7);
  equal("written private field of a proxy", B.call(proxy), 7);
  class WithConstructor extends make({}) {
    #secret = 8;
    constructor() { super(); }
    static read(o) { return o.#secret; }
  }
  equal("private field of a proxy, with a constructor", WithConstructor.read(new WithConstructor()), 8);
}
{
  const { proxy, revoke } = Proxy.revocable({}, {});
  class C extends (function () { return proxy; }) {
    #secret = { value: 9 };
    static read(o) { return o.#secret.value; }
  }
  new C();
  equal("before the proxy is revoked", C.read(proxy), 9);
  revoke();
  new ArrayBuffer(4_000_000);
  equal("after the proxy is revoked", C.read(proxy), 9);
  throws("private field twice", TypeError, () => new C());
}
