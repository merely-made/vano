// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.

const same = (actual, expected, about) => {
  if (!Object.is(actual, expected))
    throw new Error(`${about}: ${String(actual)}, not ${String(expected)}`);
};
let log = [];
const key = (label, name) => ({
  toString() {
    log.push(label);
    return name;
  },
});
const value = (label) => {
  log.push(`value ${label}`);
  return label;
};
const steps = (expected, about) => {
  same(log.join(", "), expected, about);
  log = [];
};
const thrown = (run) => {
  try {
    run();
    return "nothing";
  } catch (error) {
    return error.constructor.name;
  }
};

// A computed name is converted before the value next to it runs.
{
  const object = {
    [key("a", "x")]: value("1"),
    [key("b", "y")]: value("2"),
    [key("c", "z")]() {},
    get [key("d", "w")]() {
      return 1;
    },
  };
  steps("a, value 1, b, value 2, c, d", "object literal");
  same(Object.keys(object).join(), "x,y,z,w", "names of the literal");
  class Fields {
    [key("first", "p")] = value("one");
    static [key("second", "q")] = value("two");
    [key("third", "r")]() {}
    static {
      value("block");
    }
  }
  steps("first, second, third, value two, value block", "class");
  same(new Fields().p + new Fields().p, "oneone", "fields");
  steps("value one, value one", "names are converted once");
  same(
    thrown(() => {
      class Broken {
        [{
          toString() {
            throw new RangeError();
          },
        }] = 1;
        static other = value("never");
      }
    }),
    "RangeError",
    "a name that throws",
  );
  steps("", "nothing runs after a name that throws");
}

// Names that are not strings.
{
  const symbol = Symbol("s");
  class Names {
    static [1.5] = "float";
    static [-0] = "zero";
    static [10n] = "bigint";
    static [symbol] = "symbol";
    static [null] = "null";
    static [1e21] = "large";
    [2] = function () {};
    [symbol] = class {};
  }
  same(Names["1.5"], "float", "float");
  same(Names[0], "zero", "zero");
  same(Names["10"], "bigint", "bigint");
  same(Names[symbol], "symbol", "symbol");
  same(Names.null, "null", "null");
  same(Names["1e+21"], "large", "large");
  same(new Names()[2].name, "2", "function name");
  same(new Names()[symbol].name, "[s]", "class name");
}

// Patterns convert each name before they look at its target.
{
  const source = {
    get p() {
      log.push("get p");
    },
  };
  const target = () => {
    log.push("target");
    return {
      set q(assigned) {
        log.push(`set ${assigned}`);
      },
    };
  };
  ({ [key("name", "p")]: target()[key("other", "q")] = value("default") } =
    source);
  steps(
    "name, target, get p, value default, other, set default",
    "assignment pattern",
  );
  const {
    [key("one", "a")]: a = value("a"),
    [key("two", "b")]: b = value("b"),
    ...rest
  } = { a: undefined, b: 5, c: 6 };
  steps("one, value a, two", "binding pattern");
  same(a + b + JSON.stringify(rest), 'a5{"c":6}', "bindings");
}

// `super[name]` needs `this` before it evaluates the name.
{
  class Base {
    constructor() {
      log.push("base");
    }
    get g() {
      return "got";
    }
  }
  class Early extends Base {
    constructor() {
      super[key("early", "g")];
    }
  }
  same(
    thrown(() => new Early()),
    "ReferenceError",
    "before super()",
  );
  steps("", "the name is not converted");
  class Nested extends Base {
    constructor() {
      super[super()];
    }
  }
  same(
    thrown(() => new Nested()),
    "ReferenceError",
    "super() in the name",
  );
  steps("", "super() does not run");
  class Late extends Base {
    constructor() {
      super();
      this.read = super[key("late", "g")];
      super[key("write", "own")] = value("own");
    }
  }
  same(new Late().read + new Late().own, "gotown", "after super()");
  steps(
    "base, late, value own, write, base, late, value own, write",
    "order after super()",
  );
}

// The parent constructor is looked up before the arguments run.
{
  class First {
    constructor(argument) {
      this.made = `first ${argument}`;
    }
  }
  class Second {
    constructor(argument) {
      this.made = `second ${argument}`;
    }
  }
  class Child extends First {
    constructor() {
      super(Object.setPrototypeOf(Child, Second) && "argument");
    }
  }
  same(new Child().made, "first argument", "first call");
  same(new Child().made, "second argument", "second call");
  class Without extends First {
    constructor() {
      super(Object.setPrototypeOf(Without, {}) && value("ran"));
    }
  }
  same(new Without().made, "first ran", "replaced while the arguments run");
  same(
    thrown(() => new Without()),
    "TypeError",
    "not a constructor",
  );
  steps("value ran, value ran", "arguments run before the check");
}

// Only `__proto__: value` sets the prototype of a literal.
{
  const parent = { inherited: 1 };
  const prototype = Object.getPrototypeOf;
  const own = (object) => Object.hasOwn(object, "__proto__");
  const __proto__ = parent;
  same(prototype({ __proto__: parent }), parent, "identifier");
  same(prototype({ __proto__: parent }), parent, "string");
  same(prototype({ __proto__: null }), null, "null");
  same(prototype({ __proto__: null }), null, "string and null");
  same(prototype({ __proto__: 1 }), Object.prototype, "primitive");
  for (const [about, object] of Object.entries({
    computed: { ["__proto__"]: parent },
    shorthand: { __proto__ },
    method: { __proto__() {} },
    generator: { *__proto__() {} },
    getter: {
      get __proto__() {
        return 1;
      },
    },
  })) {
    same(own(object), true, `${about} is a property`);
    same(prototype(object), Object.prototype, `${about} keeps the prototype`);
  }
  same(own({ __proto__: parent }), false, "no property");
  const both = { __proto__: parent, ["__proto__"]: 2, a: 3 };
  same(prototype(both), parent, "prototype beside a property");
  same(Object.keys(both).join(), "__proto__,a", "names beside a prototype");
}
