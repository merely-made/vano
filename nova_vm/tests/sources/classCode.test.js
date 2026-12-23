// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// All parts of a class are strict mode code, also in a sloppy script, and the
// code around a class goes on as it was when the class is left.

const same = (actual, expected, what) => {
  if (!Object.is(actual, expected)) {
    throw new Error(`${what}: ${String(actual)} is not ${String(expected)}`);
  }
};

// A strict function sees the number itself, a sloppy one an object around it.
const isStrict = (f) => typeof f.call(1) === "number";

{
  // The functions that a class consists of.
  const C = class {
    method() { return this; }
    static staticMethod() { return this; }
    *generator() { yield this; }
    static *staticGenerator() { yield this; }
    get accessor() { return this; }
    set accessor(value) { seen = this; }
    static get staticAccessor() { return this; }
    static set staticAccessor(value) { seen = this; }
    #private() { return this; }
    static #staticPrivate() { return this; }
    static privates() { return [new C().#private, C.#staticPrivate]; }
  };
  let seen;
  same(isStrict(C.prototype.method), true, "method");
  same(isStrict(C.staticMethod), true, "static method");
  same(C.prototype.generator.call(1).next().value, 1, "generator");
  same(C.staticGenerator.call(1).next().value, 1, "static generator");
  same(Reflect.get(C.prototype, "accessor", 1), 1, "getter");
  same(Reflect.get(C, "staticAccessor", 1), 1, "static getter");
  Reflect.set(C.prototype, "accessor", 0, 1);
  same(seen, 1, "setter");
  seen = undefined;
  Reflect.set(C, "staticAccessor", 0, 1);
  same(seen, 1, "static setter");
  const [privateMethod, staticPrivateMethod] = C.privates();
  same(isStrict(privateMethod), true, "private method");
  same(isStrict(staticPrivateMethod), true, "static private method");
}

{
  // Functions inside of the functions of a class.
  class Base {
    constructor() { this.fromConstructor = function () { return this; }; }
    method() { return function () { return this; }; }
    #private() { return function () { return this; }; }
    viaPrivate() { return this.#private(); }
    field = function () { return this; };
    static staticField = function () { return this; };
  }
  class Derived extends Base {
    constructor() {
      super();
      this.fromDerived = function () { return this; };
    }
    derivedField = function () { return this; };
  }
  const derived = new Derived();
  same(isStrict(derived.fromConstructor), true, "in a constructor");
  same(isStrict(derived.fromDerived), true, "in a derived constructor");
  same(isStrict(derived.method()), true, "in a method");
  same(isStrict(derived.viaPrivate()), true, "in a private method");
  same(isStrict(derived.field), true, "in a field");
  same(isStrict(derived.derivedField), true, "in a derived field");
  same(isStrict(Base.staticField), true, "in a static field");
  let fromBlock;
  class WithBlock { static { fromBlock = function () { return this; }; } }
  same(isStrict(fromBlock), true, "in a static block");
}

{
  // The parts of a class that the code around it evaluates.
  let key, parent;
  class A extends (parent = function () { return this; }) {
    [(key = function () { return this; }, "x")]() {}
  }
  same(isStrict(key), true, "in a computed name");
  same(isStrict(parent), true, "in the heritage");
  let after = function () { return this; };
  same(isStrict(after), false, "after the class");
}

{
  // What strict mode code may not do.
  const errorOf = (f) => {
    try { f(); } catch (error) { return error.constructor; }
    return undefined;
  };
  const frozen = Object.freeze({ x: 1 });
  same(errorOf((class { static f() { notDeclared1 = 1; } }).f), ReferenceError, "static method, undeclared");
  same(errorOf((class { f() { notDeclared2 = 1; } }).prototype.f), ReferenceError, "method, undeclared");
  same(errorOf((class { static f() { frozen.x = 2; } }).f), TypeError, "frozen object");
  same(errorOf((class { static f() { delete frozen.x; } }).f), TypeError, "delete");
  same(errorOf(() => class { static x = (notDeclared3 = 1); }), ReferenceError, "static field");
  same(errorOf(() => class { static { notDeclared4 = 1; } }), ReferenceError, "static block");
  same(errorOf(() => class { [(notDeclared5 = 1, "x")]() {} }), ReferenceError, "computed name");
  same(errorOf(() => class extends (notDeclared6 = Object) {}), ReferenceError, "heritage");
  same(errorOf(() => class { static x = (frozen.x = 2); }), TypeError, "frozen object in a static field");
  for (const name of [1, 2, 3, 4, 5, 6]) {
    same(`notDeclared${name}` in globalThis, false, `notDeclared${name}`);
  }
  // The arguments of a method don't follow its parameters.
  same((class { static f(a) { a = 2; return arguments[0]; } }).f(1), 1, "arguments");
  // Variables of an eval stay in the eval.
  same((class { static f() { eval("var q = 1"); return typeof q; } }).f(), "undefined", "eval in a method");
  same((class { static x = (eval("var q = 1"), typeof q); }).x, "undefined", "eval in a static field");
}

{
  // The code around a class is sloppy again when the class is left.
  const sloppy = () => { leaked = 1; const r = leaked; delete globalThis.leaked; return r; };
  same((() => { class A { static x = 1; } leaked = 1; delete globalThis.leaked; return A.x; })(), 1, "a class");
  same((() => {
    try { class A { static { throw 1; } } } catch { leaked = 2; }
    const r = leaked;
    delete globalThis.leaked;
    return r;
  })(), 2, "a class that throws");
  same((() => {
    try { class A extends (() => { throw 1; })() {} } finally { leaked = 3; delete globalThis.leaked; return 3; }
  })(), 3, "a class whose heritage throws");
  same(sloppy(), 1, "a function around no class");
}

{
  // Variables that an eval declares after a class belong to the function.
  const field = function () { class A { static x = 1; } eval("var q = 1"); return typeof q; };
  const block = function () { class A { static { let y; } } eval("var q = 1"); return typeof q; };
  const throwing = function () {
    try { class A { static { throw 1; } } } catch {}
    eval("var q = 1");
    return typeof q;
  };
  const nested = function () {
    class A { static x = class { static y = 1; }; }
    eval("var q = 1");
    return typeof q;
  };
  same(field(), "number", "eval after a static field");
  same(block(), "number", "eval after a static block");
  same(throwing(), "number", "eval after a static block that throws");
  same(nested(), "number", "eval after nested classes");
}

{
  // Private names of a class end with it.
  class Outer {
    #x = 1;
    afterThrow() {
      try { class Inner { #x = 2; static [(() => { throw 1; })()] = 3; } } catch {}
      return this.#x;
    }
    afterClass() {
      class Inner { #x = 2; static read(o) { return o.#x; } static y = 1; }
      return [this.#x, Inner.read(new Inner())].join();
    }
  }
  same(new Outer().afterThrow(), 1, "a private name after a class that throws");
  same(new Outer().afterClass(), "1,2", "a private name after a class");
}

{
  // Leaving a class from a generator that is told to stop.
  const log = [];
  const iterable = {
    [Symbol.iterator]() { return this; },
    next() { return { value: 1, done: false }; },
    return() { log.push("closed"); return {}; },
  };
  function* inLoop() {
    for (const x of iterable) {
      class A { #p; static [yield x] = 1; }
    }
  }
  let g = inLoop();
  g.next();
  same(g.return(7).value, 7, "return inside of a class in a loop");
  same(log.join(), "closed", "the loop's iterator is closed");
  function* inFinally() {
    try {
      class A { #p; static [yield 1] = 1; }
    } finally {
      const f = function () { return this; };
      eval("var q = 1");
      leakedByGenerator = 1;
      log.push(isStrict(f), typeof q, delete globalThis.leakedByGenerator);
    }
  }
  g = inFinally();
  g.next();
  same(g.return(8).value, 8, "return inside of a class in a try statement");
  same(log.join(), "closed,false,number,true", "the finally block is sloppy");
  function* named() {
    class A { static [yield 1] = function () { return this; }; static [yield 2] = function () { return this; }; }
    const f = function () { return this; };
    return [isStrict(A.a), isStrict(A.b), isStrict(f)];
  }
  g = named();
  g.next();
  g.next("a");
  same(g.next("b").value.join(), "true,true,false", "a class that a generator waits in");
}

{
  // An error passes through several classes.
  let caught;
  const f = function () {
    try {
      class A { static x = class { static y = class { static { throw "inner"; } }; }; }
    } catch (error) { caught = error; }
    sloppyAgain = 1;
    delete globalThis.sloppyAgain;
    eval("var q = 1");
    return typeof q;
  };
  same(f(), "number", "after an error in nested classes");
  same(caught, "inner", "the error");
}
