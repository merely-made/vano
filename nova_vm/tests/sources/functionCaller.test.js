// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

// The property `caller` of sloppy functions, as in browsers and in
// https://github.com/claudepache/es-legacy-function-reflection.

function assertSame(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(
      `${message}: got ${String(actual)}, expected ${String(expected)}`,
    );
  }
}

function f() {
  return f.caller;
}

// The caller is a sloppy function.
function direct() {
  return f();
}
const arrow = () => f();
const object = {
  method() {
    return f();
  },
  call() {
    return f.call(1);
  },
  apply() {
    return f.apply(1, []);
  },
  bind() {
    return f.bind(1)();
  },
  reflect() {
    return Reflect.apply(f, 1, []);
  },
  proxy() {
    return new Proxy(f, {})();
  },
  directEval() {
    return eval("eval('f()')");
  },
  indirectEval() {
    return (0, eval)("f()");
  },
  getter() {
    return Object.defineProperty({}, "x", { get: f }).x;
  },
  construct() {
    return new (function Constructor() {
      this.caller = Constructor.caller;
    })().caller;
  },
  callee() {
    return (function () {
      return arguments.callee.caller;
    })();
  },
  destructured() {
    return (function g() {
      const { caller } = g;
      return caller;
    })();
  },
  computed() {
    return (function g(name) {
      return g[name];
    })("caller");
  },
  reflectGet() {
    return (function g() {
      return Reflect.get(g, "caller");
    })();
  },
};
assertSame(direct(), direct, "a function");
assertSame(arrow(), arrow, "an arrow function");
for (const [name, method] of Object.entries(object)) {
  assertSame(object[name](), method, name);
}

function recursive(count) {
  return count > 0 ? recursive(count - 1) : recursive.caller;
}
assertSame((() => recursive(2))(), recursive, "the latest call counts");

function outer() {
  return inner();
}
function inner() {
  return innermost();
}
function innermost() {
  return [innermost.caller, inner.caller, outer.caller];
}
assertSame(outer()[0], inner, "the first function of a chain");
assertSame(outer()[1], outer, "the second function of a chain");
assertSame(outer()[2], null, "the end of a chain");

function callsItsCaller(value) {
  return value === undefined ? calledBack() : `called with ${value}`;
}
function calledBack() {
  return calledBack.caller(1);
}
assertSame(callsItsCaller(), "called with 1", "calling the caller");

// No caller, or one that must not be seen.
class Class {
  constructor() {
    this.caller = f();
  }
  method() {
    return f();
  }
  static method() {
    return f();
  }
}
const nothing = {
  "the top level": f(),
  "a builtin function": [1].map(f)[0],
  "a strict function": (function () {
    "use strict";
    return f();
  })(),
  "a generator": (function* () {
    yield f();
  })().next().value,
  "a class constructor": new Class().caller,
  "a class method": new Class().method(),
  "a static method": Class.method(),
  "a function that isn't running": direct.caller,
};
for (const [name, value] of Object.entries(nothing)) {
  assertSame(value, null, name);
}

// Writing has no effect.
direct.caller = 1;
(function () {
  "use strict";
  direct.caller = 1;
})();
assertSame(direct.caller, null, "after an assignment");
assertSame(direct.hasOwnProperty("caller"), false, "no property of its own");
Object.defineProperty(direct, "caller", { value: 1, configurable: true });
assertSame(direct.caller, 1, "after a definition");
delete direct.caller;
assertSame(direct.caller, null, "after a deletion");

// Other functions have no such property, whatever has been read before.
const others = {
  "a strict function": function () {
    "use strict";
  },
  "an arrow function": arrow,
  "a method": object.method,
  "a getter": Object.getOwnPropertyDescriptor(
    {
      get x() {
        return 1;
      },
    },
    "x",
  ).get,
  "a generator function": function* () {},
  "an async function": async function () {},
  "an async arrow function": async () => {},
  "a class": Class,
  "a bound function": f.bind(),
  "a builtin function": Math.max,
  "Function.prototype": Function.prototype,
};
for (const [name, value] of [
  ...Object.entries(others),
  ...Object.entries(others),
]) {
  for (const read of [
    (value) => value.caller,
    (value) => {
      value.caller = 1;
    },
  ]) {
    let error;
    assertSame(direct.caller, null, "the caller at the same place");
    for (const target of [direct, value]) {
      try {
        read(target);
      } catch (thrown) {
        error = target === value ? thrown : `${thrown} for a sloppy function`;
      }
    }
    assertSame(error?.constructor, TypeError, name);
  }
}
