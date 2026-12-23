// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Each case writes lines with `log`. When every job has run, they must be the
// lines in `want`. `promise_constructor_tests.rs` runs the cases.
const cases = {
  "subclass instance": {
    run(log) {
      class P extends Promise {}
      const p = new P((resolve) => resolve(1));
      log(
        p instanceof P,
        Object.getPrototypeOf(p) === P.prototype,
        p.constructor === P,
      );
      const q = p.then((v) => {
        log("value", v);
        return v + 1;
      });
      log(q instanceof P);
      q.then((v) => log("next", v));
    },
    want: ["true true true", "true", "value 1", "next 2"],
  },
  "subclass with its own constructor": {
    run(log) {
      class P extends Promise {
        constructor(executor, label) {
          super(executor);
          this.label = label;
          log("made", label, typeof executor);
        }
      }
      const p = new P((resolve) => resolve("a"), "first");
      const q = p.then((v) => v + "b");
      log(p.label, q.label, q instanceof P);
      q.then(log);
    },
    want: [
      "made first function",
      "made undefined function",
      "first undefined true",
      "made undefined function",
      "ab",
    ],
  },
  "subclass without super": {
    run(log) {
      class P extends Promise {
        constructor() {
          return { then: 1 };
        }
      }
      try {
        P.resolve(1);
        log("no error");
      } catch (e) {
        log(e.name);
      }
    },
    want: ["TypeError"],
  },
  "species is read": {
    run(log) {
      class P extends Promise {
        static get [Symbol.species]() {
          log("species");
          return Promise;
        }
      }
      const p = P.resolve(1);
      const q = p.then();
      log(p instanceof P, q instanceof P, q instanceof Promise);
      log(p.catch() instanceof P, p.finally(() => {}) instanceof P);
    },
    want: [
      "species",
      "true false true",
      "species",
      "species",
      "species",
      "false false",
    ],
  },
  "species undefined or null": {
    run(log) {
      for (const species of [undefined, null]) {
        class P extends Promise {
          static get [Symbol.species]() {
            return species;
          }
        }
        const q = P.resolve(1).then((v) => log(String(species), v));
        log(Object.getPrototypeOf(q) === Promise.prototype);
      }
    },
    want: ["true", "true", "undefined 1", "null 1"],
  },
  "species that can't construct": {
    run(log) {
      for (const species of [1, {}, () => {}, "x"]) {
        class P extends Promise {
          static get [Symbol.species]() {
            return species;
          }
        }
        try {
          P.resolve(1).then();
          log("no error");
        } catch (e) {
          log(e.name);
        }
      }
    },
    want: ["TypeError", "TypeError", "TypeError", "TypeError"],
  },
  "species that throws": {
    run(log) {
      class P extends Promise {
        static get [Symbol.species]() {
          throw "boom";
        }
      }
      try {
        P.resolve(1).then();
        log("no error");
      } catch (e) {
        log(e);
      }
    },
    want: ["boom"],
  },
  "own constructor property": {
    run(log) {
      const values = [
        ["undefined", undefined],
        ["null", null],
        ["number", 1],
        ["empty object", {}],
        ["own species", { [Symbol.species]: class Q extends Promise {} }],
        ["Object", Object],
      ];
      for (const [name, value] of values) {
        const p = Promise.resolve(name);
        p.constructor = value;
        try {
          const q = p.then((v) => log("then", v));
          log(
            name,
            Object.getPrototypeOf(q) === Promise.prototype,
            q.constructor.name,
          );
        } catch (e) {
          log(name, e.name);
        }
      }
    },
    want: [
      "undefined true Promise",
      "null TypeError",
      "number TypeError",
      "empty object true Promise",
      "own species false Q",
      "Object true Promise",
      "then undefined",
      "then empty object",
      "then own species",
      "then Object",
    ],
  },
  "constructor getter count": {
    run(log) {
      const p = Promise.resolve(1);
      let count = 0;
      Object.defineProperty(p, "constructor", {
        get() {
          count++;
          return Promise;
        },
      });
      p.then();
      log("then", count);
      p.catch();
      log("catch", count);
      p.finally();
      log("finally without a function", count);
      p.finally(() => {});
      log("finally", count);
      Promise.resolve(p);
      log("resolve", count);
      Promise.all([p]);
      log("all", count);
      Promise.prototype.then.call(p);
      log("call", count);
    },
    want: [
      "then 1",
      "catch 2",
      "finally without a function 4",
      "finally 6",
      "resolve 7",
      "all 9",
      "call 10",
    ],
  },
  "order of the steps in then": {
    run(log) {
      const p = Promise.resolve(1);
      Object.defineProperty(p, "constructor", {
        get() {
          log("constructor");
          return {
            get [Symbol.species]() {
              log("species");
              return function (executor) {
                log(
                  "construct",
                  typeof executor,
                  executor.length,
                  new.target === undefined,
                );
                executor(
                  (v) => log("resolved", v),
                  (v) => log("rejected", v),
                );
              };
            },
          };
        },
      });
      const q = p.then((v) => {
        log("handler", v);
        return "r";
      }, 1);
      log("then returned", typeof q, q instanceof Promise);
      p.then(() => {
        throw "t";
      });
    },
    want: [
      "constructor",
      "species",
      "construct function 2 false",
      "then returned object false",
      "constructor",
      "species",
      "construct function 2 false",
      "handler 1",
      "resolved r",
      "rejected t",
    ],
  },
  "statics on a subclass": {
    run(log) {
      class P extends Promise {}
      const made = [
        P.resolve(1),
        P.reject(2),
        P.all([]),
        P.allSettled([]),
        P.any([]),
        P.race([]),
        P.withResolvers().promise,
        P.try(() => 1),
      ];
      log(made.map((p) => p instanceof P).join());
      made.forEach((p) => p.catch(() => {}));
    },
    want: ["true,true,true,true,true,true,true,true"],
  },
  "resolve keeps or wraps": {
    run(log) {
      class P extends Promise {}
      const p = P.resolve(1),
        n = Promise.resolve(1);
      log(
        P.resolve(p) === p,
        Promise.resolve(p) === p,
        Promise.resolve(n) === n,
        P.resolve(n) === n,
      );
      log(Promise.resolve(p) instanceof P, P.resolve(n) instanceof P);
      p.constructor = Promise;
      log(Promise.resolve(p) === p, P.resolve(p) === p);
      try {
        Promise.resolve.call(Object, n);
        log("no error");
      } catch (e) {
        log(e.name);
      }
    },
    want: ["true false true false", "false true", "true false", "TypeError"],
  },
  "resolve on odd receivers": {
    run(log) {
      const n = Promise.resolve(1);
      for (const receiver of [
        undefined,
        null,
        1,
        "x",
        Symbol.iterator,
        {},
        () => {},
        eval,
      ]) {
        try {
          log(typeof Promise.resolve.call(receiver, 1));
        } catch (e) {
          log(typeof receiver, e.name);
        }
      }
      const odd = {};
      n.constructor = odd;
      log(Promise.resolve.call(odd, n) === n);
    },
    want: [
      "undefined TypeError",
      "object TypeError",
      "number TypeError",
      "string TypeError",
      "symbol TypeError",
      "object TypeError",
      "function TypeError",
      "function TypeError",
      "true",
    ],
  },
  "other statics on odd receivers": {
    run(log) {
      for (const name of [
        "reject",
        "all",
        "allSettled",
        "any",
        "race",
        "try",
        "withResolvers",
      ])
        for (const receiver of [undefined, 1, {}, () => {}]) {
          try {
            Promise[name].call(receiver, []);
            log(name, "no error");
          } catch (e) {
            log(name, typeof receiver, e.name);
          }
        }
    },
    want: [
      "reject undefined TypeError",
      "reject number TypeError",
      "reject object TypeError",
      "reject function TypeError",
      "all undefined TypeError",
      "all number TypeError",
      "all object TypeError",
      "all function TypeError",
      "allSettled undefined TypeError",
      "allSettled number TypeError",
      "allSettled object TypeError",
      "allSettled function TypeError",
      "any undefined TypeError",
      "any number TypeError",
      "any object TypeError",
      "any function TypeError",
      "race undefined TypeError",
      "race number TypeError",
      "race object TypeError",
      "race function TypeError",
      "try undefined TypeError",
      "try number TypeError",
      "try object TypeError",
      "try function TypeError",
      "withResolvers undefined TypeError",
      "withResolvers number TypeError",
      "withResolvers object TypeError",
      "withResolvers function TypeError",
    ],
  },
  "capability from a plain function": {
    run(log) {
      function C(executor) {
        this.name = "C";
        executor(
          function (v) {
            log(
              "resolve",
              this === undefined || this === globalThis,
              arguments.length,
              v,
            );
            return "ignored";
          },
          function (v) {
            log("reject", arguments.length, v);
          },
        );
      }
      log(Promise.resolve.call(C, "x").name);
      log(Promise.reject.call(C, "y").name);
      log(Promise.try.call(C, (a, b) => a + b, 1, 2).name);
      log(
        Promise.try.call(C, () => {
          throw "z";
        }).name,
      );
      const w = Promise.withResolvers.call(C);
      log(
        Object.keys(w).join(),
        w.promise.name,
        w.resolve.length,
        w.reject.length,
      );
    },
    want: [
      "resolve true 1 x",
      "C",
      "reject 1 y",
      "C",
      "resolve true 1 3",
      "C",
      "reject 1 z",
      "C",
      "promise,resolve,reject C 1 1",
    ],
  },
  "executor of a capability": {
    run(log) {
      let executor;
      function C(e) {
        executor = e;
        e(
          () => {},
          () => {},
        );
      }
      Promise.resolve.call(C, 1);
      log(
        executor.length,
        JSON.stringify(executor.name),
        Object.getOwnPropertyNames(executor).join(),
        "prototype" in executor,
        Object.isExtensible(executor),
        Object.getPrototypeOf(executor) === Function.prototype,
      );
      log(
        JSON.stringify(Object.getOwnPropertyDescriptor(executor, "name")),
        JSON.stringify(Object.getOwnPropertyDescriptor(executor, "length")),
      );
      try {
        new executor(
          () => {},
          () => {},
        );
      } catch (e) {
        log(e.name);
      }
      try {
        executor(
          () => {},
          () => {},
        );
        log("no error");
      } catch (e) {
        log("again", e.name);
      }
    },
    want: [
      '2 "" length,name false true true',
      '{"value":"","writable":false,"enumerable":false,"configurable":true} {"value":2,"writable":false,"enumerable":false,"configurable":true}',
      "TypeError",
      "again TypeError",
    ],
  },
  "executor called with nothing first": {
    run(log) {
      const attempts = {
        "nothing twice": (e) => {
          e();
          e(
            () => log("r"),
            () => {},
          );
        },
        "undefined twice": (e) => {
          e(undefined, undefined);
          e(
            () => log("r"),
            () => {},
          );
        },
        "null first": (e) => {
          e(null, undefined);
          e(
            () => log("r"),
            () => {},
          );
        },
        "reject first": (e) => {
          e(undefined, () => {});
          e(
            () => log("r"),
            () => {},
          );
        },
        "resolve first": (e) => {
          e(() => {}, undefined);
          e(
            () => log("r"),
            () => {},
          );
        },
        never: (e) => {},
        "no reject": (e) => {
          e(() => {});
        },
        "no resolve": (e) => {
          e(undefined, () => {});
        },
        numbers: (e) => {
          e(1, 2);
        },
        "in a nested call": (e) => {
          (() =>
            e(
              () => log("r"),
              () => {},
            ))();
        },
      };
      for (const [name, attempt] of Object.entries(attempts)) {
        try {
          Promise.resolve.call(function (e) {
            attempt(e);
          }, 1);
          log(name, "ok");
        } catch (e) {
          log(name, e.name);
        }
      }
    },
    want: [
      "r",
      "nothing twice ok",
      "r",
      "undefined twice ok",
      "null first TypeError",
      "reject first TypeError",
      "resolve first TypeError",
      "never TypeError",
      "no reject TypeError",
      "no resolve TypeError",
      "numbers TypeError",
      "r",
      "in a nested call ok",
    ],
  },
  "capability functions that throw": {
    run(log) {
      const C = (r, j) =>
        function (e) {
          e(r, j);
        };
      const bad = () => {
        throw "bad";
      };
      const attempts = {
        resolve: () =>
          Promise.resolve.call(
            C(bad, () => {}),
            1,
          ),
        reject: () =>
          Promise.reject.call(
            C(() => {}, bad),
            1,
          ),
        "try value": () =>
          Promise.try.call(
            C(bad, () => {}),
            () => 1,
          ),
        "try throw": () =>
          Promise.try.call(
            C(() => {}, bad),
            () => {
              throw 1;
            },
          ),
      };
      for (const [name, attempt] of Object.entries(attempts)) {
        try {
          attempt();
          log(name, "ok");
        } catch (e) {
          log(name, e);
        }
      }
    },
    want: ["resolve bad", "reject bad", "try value bad", "try throw bad"],
  },
  "resolving functions": {
    run(log) {
      let resolve, reject;
      new Promise((a, b) => {
        resolve = a;
        reject = b;
      });
      for (const f of [resolve, reject]) {
        log(
          f.length,
          JSON.stringify(f.name),
          Object.getOwnPropertyNames(f).join(),
          Object.getPrototypeOf(f) === Function.prototype,
          Object.isExtensible(f),
          f(1),
        );
        try {
          new f();
        } catch (e) {
          log(e.name);
        }
      }
      const w = Promise.withResolvers();
      log(
        Object.keys(w).join(),
        w.promise instanceof Promise,
        w.resolve.length,
        w.resolve === w.reject,
      );
    },
    want: [
      '1 "" length,name true true undefined',
      "TypeError",
      '1 "" length,name true true undefined',
      "TypeError",
      "promise,resolve,reject true 1 false",
    ],
  },
  "used up functions": {
    run(log) {
      let resolve, reject;
      new Promise((a, b) => {
        resolve = a;
        reject = b;
      }).then(
        (v) => log("ok", v),
        (v) => log("no", v),
      );
      resolve(1);
      resolve(2);
      reject(3);
      new Promise((a, b) => {
        a(new Promise(() => {}));
        b(1);
        a(2);
      }).then(
        (v) => log("wrong", v),
        (v) => log("wrong", v),
      );
      new Promise((a, b) => {
        a({
          then(f) {
            f(5);
          },
        });
        b(1);
        throw 2;
      }).then(
        (v) => log("thenable", v),
        (v) => log("wrong", v),
      );
    },
    want: ["ok 1", "thenable 5"],
  },
  "thenable that settles twice": {
    run(log) {
      const never = new Promise(() => {});
      const make = (name, then) =>
        new Promise((r) => r({ then })).then(
          (v) => log(name, "ok", v),
          (v) => log(name, "no", v),
        );
      make("pending then value", (f) => {
        f(never);
        f(1);
      });
      make("pending then reject", (f, g) => {
        f(never);
        g(1);
      });
      make("pending then throw", (f) => {
        f(never);
        throw 1;
      });
      make("value then throw", (f) => {
        f(1);
        throw 2;
      });
      make("reject then value", (f, g) => {
        g(1);
        f(2);
      });
      make("thenable then value", (f) => {
        f({
          then(h) {
            h("inner");
          },
        });
        f("outer");
      });
      make("thenable then throw", (f) => {
        f({
          then(h) {
            h("inner");
          },
        });
        throw "outer";
      });
      let saved;
      make("inner after outer", (f) => {
        saved = f;
        f({
          then(h) {
            saved("outer");
            h("inner");
          },
        });
      });
      make("nested", (f) =>
        f({
          then(h) {
            h({
              then(i) {
                i(never);
                i(1);
                h(2);
                f(3);
              },
            });
          },
        }),
      );
      make("throws", () => {
        throw "t";
      });
    },
    want: [
      "value then throw ok 1",
      "reject then value no 1",
      "throws no t",
      "thenable then value ok inner",
      "thenable then throw ok inner",
      "inner after outer ok inner",
    ],
  },
  "self resolution": {
    run(log) {
      let resolve;
      const p = new Promise((r) => {
        resolve = r;
      });
      resolve(p);
      p.catch((e) => log(e.name));
      class P extends Promise {}
      const q = P.resolve().then(() => q);
      q.catch((e) => log(e.name));
    },
    want: ["TypeError", "TypeError"],
  },
  "any of nothing": {
    run(log) {
      Promise.any([]).then(
        (v) => log("wrong", JSON.stringify(v)),
        (e) => {
          const d = Object.getOwnPropertyDescriptor(e, "errors");
          log(
            e.name,
            e instanceof AggregateError,
            JSON.stringify(e.errors),
            d.writable,
            d.configurable,
            Array.isArray(d.value),
          );
        },
      );
      Promise.any("").catch((e) => log(e.name, e.errors.length));
    },
    want: ["AggregateError true [] true true true", "AggregateError 0"],
  },
  "any with only failures": {
    run(log) {
      Promise.any([Promise.reject(1), 2, Promise.reject(3)]).then((v) =>
        log("ok", v),
      );
      Promise.any([Promise.reject(1), new Promise((_, j) => j(2))]).catch((e) =>
        log(e.name, e.errors.join()),
      );
    },
    want: ["ok 2", "AggregateError 1,2"],
  },
  "allSettled results": {
    run(log) {
      Promise.allSettled([
        1,
        Promise.reject(2),
        {
          then(f) {
            f(3);
          },
        },
        new Promise((_, j) => j()),
      ]).then((v) => {
        log(JSON.stringify(v));
        log(
          Object.keys(v[0]).join(),
          Object.keys(v[1]).join(),
          Object.getPrototypeOf(v[0]) === Object.prototype,
        );
      });
    },
    want: [
      '[{"status":"fulfilled","value":1},{"status":"rejected","reason":2},{"status":"fulfilled","value":3},{"status":"rejected"}]',
      "status,value status,reason true",
    ],
  },
  "allSettled where then calls both": {
    run(log) {
      const p = Promise.resolve();
      p.then = (a, b) => {
        a(1);
        b(2);
        a(3);
      };
      Promise.allSettled([p]).then((v) => log("one", JSON.stringify(v)));
      const q = Promise.resolve();
      q.then = (a, b) => {
        b(2);
        a(1);
      };
      Promise.allSettled([q, 5]).then((v) => log("two", JSON.stringify(v)));
    },
    want: [
      'one [{"status":"fulfilled","value":1}]',
      'two [{"status":"rejected","reason":2},{"status":"fulfilled","value":5}]',
    ],
  },
  "element functions called late": {
    run(log) {
      const saved = [];
      const late = (value) => {
        const p = Promise.resolve();
        p.then = (a, b) => {
          saved.push([a, b]);
        };
        return p;
      };
      let result;
      Promise.all([late(), late()]).then((v) => {
        result = v;
        log("all", v.join());
        saved[0][0]("again");
        log(result.join());
      });
      saved[1][0]("second");
      saved[1][0]("ignored");
      saved[0][0]("first");
      saved[0][0]("ignored");
      const c = [];
      function C(e) {
        e(
          (v) => c.push(["resolved", JSON.stringify(v)]),
          (v) => c.push(["rejected", v]),
        );
      }
      C.resolve = (v) => v;
      let f, g;
      Promise.all.call(C, [
        {
          then(a, b) {
            f = a;
            g = b;
          },
        },
      ]);
      f(1);
      f(2);
      g(3);
      g(4);
      log(JSON.stringify(c));
    },
    want: [
      '[["resolved","[1]"],["rejected",3],["rejected",4]]',
      "all first,second",
      "first,second",
    ],
  },
  "changed values array": {
    run(log) {
      let first,
        seen = [];
      function C(e) {
        e(
          (v) => {
            seen.push(v);
          },
          () => {},
        );
      }
      C.resolve = (v) => v;
      Promise.all.call(C, [
        {
          then(a) {
            first = a;
          },
        },
      ]);
      first(1);
      delete seen[0][0];
      first(2);
      log(seen.length, 0 in seen[0]);
      seen = [];
      let a, b;
      Promise.allSettled.call(C, [
        {
          then(x, y) {
            a = x;
            b = y;
          },
        },
      ]);
      a(1);
      delete seen[0][0];
      b(2);
      a(3);
      log(seen.length, 0 in seen[0]);
    },
    want: ["1 false", "1 false"],
  },
  "element function shape": {
    run(log) {
      function C(e) {
        e(
          () => {},
          () => {},
        );
      }
      C.resolve = (v) => v;
      for (const name of ["all", "allSettled", "any"]) {
        Promise[name].call(C, [
          {
            then(a, b) {
              for (const f of [a, b])
                log(
                  name,
                  f.length,
                  JSON.stringify(f.name),
                  Object.getPrototypeOf(f) === Function.prototype,
                  "prototype" in f,
                  f(1) === undefined,
                );
            },
          },
        ]);
      }
    },
    want: [
      'all 1 "" true false true',
      'all 0 "" true false true',
      'allSettled 1 "" true false true',
      'allSettled 1 "" true false true',
      'any 0 "" true false true',
      'any 1 "" true false true',
    ],
  },
  "same functions for every element": {
    run(log) {
      function C(e) {
        e(
          () => {},
          () => {},
        );
      }
      C.resolve = (v) => v;
      for (const name of ["all", "allSettled", "any", "race"]) {
        const calls = [];
        const t = {
          then(a, b) {
            calls.push([a, b]);
          },
        };
        Promise[name].call(C, [t, t]);
        log(name, calls[0][0] === calls[1][0], calls[0][1] === calls[1][1]);
      }
      const calls = [];
      const p = Promise.resolve();
      p.then = (a, b) => {
        calls.push([a, b]);
      };
      for (const name of ["all", "allSettled", "any", "race"]) {
        calls.length = 0;
        Promise[name]([p, p]);
        log(
          "native",
          name,
          calls[0][0] === calls[1][0],
          calls[0][1] === calls[1][1],
        );
      }
    },
    want: [
      "all false true",
      "allSettled false false",
      "any true false",
      "race true true",
      "native all false true",
      "native allSettled false false",
      "native any true false",
      "native race true true",
    ],
  },
  "combinators call resolve on the receiver": {
    run(log) {
      for (const name of ["all", "allSettled", "any", "race"]) {
        class P extends Promise {
          static resolve(v) {
            log(name, this === P, v);
            return super.resolve(v);
          }
        }
        let reads = 0;
        const own = P.resolve;
        Object.defineProperty(P, "resolve", {
          get() {
            reads++;
            return own;
          },
        });
        P[name]([1, 2]).catch(() => {});
        log("reads", reads);
      }
    },
    want: [
      "all true 1",
      "all true 2",
      "reads 1",
      "allSettled true 1",
      "allSettled true 2",
      "reads 1",
      "any true 1",
      "any true 2",
      "reads 1",
      "race true 1",
      "race true 2",
      "reads 1",
    ],
  },
  "resolve that is missing or throws": {
    run(log) {
      for (const name of ["all", "allSettled", "any", "race"]) {
        class P extends Promise {}
        P.resolve = 1;
        P[name]([1]).catch((e) => log(name, "not callable", e.name));
        class Q extends Promise {
          static get resolve() {
            throw "get";
          }
        }
        Q[name]({
          get [Symbol.iterator]() {
            log("not reached");
          },
        }).catch((e) => log(name, e));
        let closed = 0;
        const items = {
          [Symbol.iterator]() {
            return {
              next() {
                return { done: false, value: 1 };
              },
              return() {
                closed++;
                return {};
              },
            };
          },
        };
        class R extends Promise {
          static resolve() {
            throw "call";
          }
        }
        R[name](items).catch((e) => log(name, e, closed));
      }
    },
    want: [
      "all not callable TypeError",
      "all get",
      "all call 1",
      "allSettled not callable TypeError",
      "allSettled get",
      "allSettled call 1",
      "any not callable TypeError",
      "any get",
      "any call 1",
      "race not callable TypeError",
      "race get",
      "race call 1",
    ],
  },
  "iterators that fail": {
    run(log) {
      for (const name of ["all", "allSettled", "any", "race"]) {
        let closed = 0;
        const make = (steps) => ({
          [Symbol.iterator]() {
            return {
              next: steps,
              return() {
                closed++;
                return {};
              },
            };
          },
        });
        const report = (kind) => (e) => log(name, kind, e.name ?? e, closed);
        Promise[name](
          make(() => {
            throw "next";
          }),
        ).catch(report("next"));
        Promise[name](make(() => 1)).catch(report("not an object"));
        Promise[name](
          make(() => ({
            get done() {
              throw "done";
            },
          })),
        ).catch(report("done"));
        Promise[name](
          make(() => ({
            get value() {
              throw "value";
            },
          })),
        ).catch(report("value"));
        Promise[name](make(undefined)).catch(report("no next"));
        Promise[name](1).catch(report("not iterable"));
        Promise[name]({
          [Symbol.iterator]() {
            return 1;
          },
        }).catch(report("iterator not an object"));
        Promise[name]({
          [Symbol.iterator]() {
            throw "iterator";
          },
        }).catch(report("iterator throws"));
        Promise[name]().catch(report("undefined"));
      }
    },
    want: [
      "all next next 0",
      "all not an object TypeError 0",
      "all done done 0",
      "all value value 0",
      "all no next TypeError 0",
      "all not iterable TypeError 0",
      "all iterator not an object TypeError 0",
      "all iterator throws iterator 0",
      "all undefined TypeError 0",
      "allSettled next next 0",
      "allSettled not an object TypeError 0",
      "allSettled done done 0",
      "allSettled value value 0",
      "allSettled no next TypeError 0",
      "allSettled not iterable TypeError 0",
      "allSettled iterator not an object TypeError 0",
      "allSettled iterator throws iterator 0",
      "allSettled undefined TypeError 0",
      "any next next 0",
      "any not an object TypeError 0",
      "any done done 0",
      "any value value 0",
      "any no next TypeError 0",
      "any not iterable TypeError 0",
      "any iterator not an object TypeError 0",
      "any iterator throws iterator 0",
      "any undefined TypeError 0",
      "race next next 0",
      "race not an object TypeError 0",
      "race done done 0",
      "race value value 0",
      "race no next TypeError 0",
      "race not iterable TypeError 0",
      "race iterator not an object TypeError 0",
      "race iterator throws iterator 0",
      "race undefined TypeError 0",
    ],
  },
  "then that fails in a combinator": {
    run(log) {
      for (const name of ["all", "allSettled", "any", "race"]) {
        let closed = 0;
        const p = Promise.resolve();
        const items = {
          [Symbol.iterator]() {
            return {
              next() {
                return { done: false, value: p };
              },
              return() {
                closed++;
                throw "return";
              },
            };
          },
        };
        p.then = () => {
          throw "then";
        };
        Promise[name](items).catch((e) => log(name, e, closed));
        const q = Promise.resolve();
        Object.defineProperty(q, "then", {
          get() {
            throw "get then";
          },
        });
        Promise[name]([q]).catch((e) => log(name, e));
        const r = Promise.resolve();
        r.then = 1;
        Promise[name]([r]).catch((e) => log(name, e.name));
      }
    },
    want: [
      "all then 1",
      "all get then",
      "all TypeError",
      "allSettled then 1",
      "allSettled get then",
      "allSettled TypeError",
      "any then 1",
      "any get then",
      "any TypeError",
      "race then 1",
      "race get then",
      "race TypeError",
    ],
  },
  "closing with odd return methods": {
    run(log) {
      for (const value of [
        undefined,
        null,
        1,
        () => 1,
        () => {
          throw 1;
        },
      ]) {
        const p = Promise.resolve();
        p.then = () => {
          throw "then";
        };
        Promise.all({
          [Symbol.iterator]() {
            return {
              next() {
                return { done: false, value: p };
              },
              return: value,
            };
          },
        }).catch((e) => log(String(value).slice(0, 6), e));
      }
    },
    want: ["undefi then", "null then", "1 then", "() =>  then", "() =>  then"],
  },
  "capability throws in a combinator": {
    run(log) {
      const items = (closed) => ({
        [Symbol.iterator]() {
          return {
            i: 0,
            next() {
              return {
                done: this.i++ > 0,
                value: {
                  then(a) {
                    a(1);
                  },
                },
              };
            },
            return() {
              closed.n++;
              return {};
            },
          };
        },
      });
      for (const name of ["all", "allSettled", "race", "any"]) {
        const closed = { n: 0 },
          seen = [];
        function C(e) {
          e(
            () => {
              throw "resolve";
            },
            (v) => {
              seen.push(v);
            },
          );
        }
        C.resolve = (v) => v;
        try {
          log(
            name,
            typeof Promise[name].call(C, items(closed)),
            seen.join(),
            closed.n,
          );
        } catch (e) {
          log(name, "threw", e, closed.n);
        }
        function D(e) {
          e(
            () => {
              throw "resolve";
            },
            () => {
              throw "reject";
            },
          );
        }
        D.resolve = (v) => v;
        try {
          log(name, typeof Promise[name].call(D, items(closed)), closed.n);
        } catch (e) {
          log(name, "threw", e, closed.n);
        }
      }
    },
    want: [
      "all object resolve 0",
      "all threw reject 0",
      "allSettled object resolve 0",
      "allSettled threw reject 0",
      "race object resolve 1",
      "race threw reject 2",
      "any object resolve 1",
      "any threw reject 2",
    ],
  },
  race: {
    run(log) {
      Promise.race([new Promise(() => {}), 1, 2]).then((v) => log("race", v));
      Promise.race([Promise.reject(1), 2]).catch((v) => log("lost", v));
      class P extends Promise {}
      const p = P.race([P.resolve(1)]);
      log(p instanceof P);
      p.then((v) => log("sub", v));
    },
    want: ["true", "race 1", "lost 1", "sub 1"],
  },
  "finally on a subclass": {
    run(log) {
      class P extends Promise {
        constructor(e) {
          super(e);
          P.count = (P.count ?? 0) + 1;
        }
      }
      const p = P.resolve(1);
      P.count = 0;
      const q = p.finally(() => 2);
      log(q instanceof P, P.count);
      q.then((v) => log("value", v, P.count));
      P.reject(3)
        .finally(() => {})
        .catch((v) => log("reason", v, P.count));
    },
    want: ["true 1", "value 1 11", "reason 3 11"],
  },
  "finally uses the species": {
    run(log) {
      const names = [];
      class Q extends Promise {
        constructor(e) {
          super(e);
          names.push("Q");
        }
      }
      class P extends Promise {
        constructor(e) {
          super(e);
          names.push("P");
        }
        static get [Symbol.species]() {
          return Q;
        }
      }
      P.resolve(1)
        .finally(() => {
          log("in", names.join());
        })
        .then((v) => log(v, names.join()));
    },
    want: ["in P,Q,Q", "1 P,Q,Q,Q,Q,Q"],
  },
  "finally functions": {
    run(log) {
      let seen;
      const t = {
        then(a, b) {
          seen = [a, b];
          return "r";
        },
      };
      log(Promise.prototype.finally.call(t, () => {}));
      for (const f of seen)
        log(
          f.length,
          JSON.stringify(f.name),
          "prototype" in f,
          Object.getPrototypeOf(f) === Function.prototype,
        );
      log(Promise.prototype.finally.call(t, 5), seen.join());
      for (const v of [undefined, 1, null])
        try {
          Promise.prototype.finally.call(v, () => {});
        } catch (e) {
          log(e.name);
        }
    },
    want: [
      "r",
      '1 "" false true',
      '1 "" false true',
      "r 5,5",
      "TypeError",
      "TypeError",
      "TypeError",
    ],
  },
  "finally with a thenable or an error": {
    run(log) {
      Promise.resolve(1)
        .finally(() => ({
          then(f) {
            log("waited");
            f("x");
          },
        }))
        .then((v) => log("kept", v));
      Promise.resolve(1)
        .finally(() => Promise.reject("no"))
        .catch((v) => log("replaced", v));
      Promise.reject(1)
        .finally(() => {
          throw "thrown";
        })
        .catch((v) => log("replaced", v));
    },
    want: ["waited", "replaced thrown", "replaced no", "kept 1"],
  },
  "await and subclasses": {
    run(log) {
      class P extends Promise {
        then(a, b) {
          log("then");
          return super.then(a, b);
        }
      }
      (async () => {
        log("a", await P.resolve(1));
        log("b", await new P((r) => r(2)));
      })();
      (async () => {
        try {
          await P.reject(3);
        } catch (e) {
          log("c", e);
        }
      })();
      (async () => {
        const p = P.resolve(4);
        p.constructor = Promise;
        log("d", await p);
      })();
    },
    want: ["then", "then", "d 4", "a 1", "c 3", "then", "b 2"],
  },
  "order of jobs": {
    run(log) {
      class P extends Promise {}
      const chain = (name, p) => {
        for (let i = 0; i < 4; i++) p = p.then(() => log(name + i));
      };
      chain("n", Promise.resolve());
      chain("p", P.resolve());
      Promise.resolve(P.resolve()).then(() => log("wrapped"));
      P.resolve(Promise.resolve()).then(() => log("wrapped too"));
      Promise.all([1, 2]).then(() => log("all"));
      P.all([1, 2]).then(() => log("P.all"));
      Promise.race([1]).then(() => log("race"));
      Promise.allSettled([1]).then(() => log("settled"));
      Promise.any([1]).then(() => log("any"));
      Promise.any([Promise.reject()]).catch(() => log("none"));
    },
    want: [
      "n0",
      "p0",
      "n1",
      "p1",
      "all",
      "P.all",
      "race",
      "settled",
      "any",
      "none",
      "n2",
      "p2",
      "wrapped",
      "wrapped too",
      "n3",
      "p3",
    ],
  },
  try: {
    run(log) {
      class P extends Promise {}
      const p = P.resolve(1);
      log(P.try(() => p) === p, Promise.try(() => p) instanceof P);
      Promise.try((...a) => a.join(), 1, 2, 3).then(log);
      Promise.try(() => {
        throw "t";
      }).catch(log);
      Promise.try(async () => "async").then(log);
      P.try(1).catch((e) => log(e.name));
    },
    want: ["true false", "1,2,3", "t", "async", "TypeError"],
  },
  "proxied constructor": {
    run(log) {
      const C = new Proxy(Promise, {
        construct(t, args, n) {
          log("construct", n === C);
          return Reflect.construct(t, args, n);
        },
        get(t, k, r) {
          log("get", String(k));
          return Reflect.get(t, k, r);
        },
      });
      const p = Promise.resolve.call(C, 1);
      log(p instanceof Promise);
      p.then((v) => log("value", v));
      const q = C.resolve(2);
      q.then((v) => log("value", v));
    },
    want: [
      "construct true",
      "get prototype",
      "true",
      "get resolve",
      "construct true",
      "get prototype",
      "value 1",
      "value 2",
    ],
  },
  "newTarget prototypes": {
    run(log) {
      function F() {}
      F.prototype = 1;
      log(
        Object.getPrototypeOf(Reflect.construct(Promise, [() => {}], F)) ===
          Promise.prototype,
      );
      F.prototype = Array.prototype;
      log(Reflect.construct(Promise, [() => {}], F) instanceof Array);
      const g = Object.defineProperty(function () {}.bind(), "prototype", {
        get() {
          throw "prototype";
        },
      });
      try {
        Reflect.construct(Promise, [() => {}], g);
      } catch (e) {
        log(e);
      }
      try {
        Reflect.construct(Promise, [], g);
      } catch (e) {
        log(e.name);
      }
      try {
        Promise(() => {});
      } catch (e) {
        log(e.name);
      }
    },
    want: ["true", "true", "prototype", "TypeError", "TypeError"],
  },
  "then on other objects": {
    run(log) {
      for (const v of [
        undefined,
        {},
        Promise.prototype,
        class extends Promise {},
      ])
        try {
          Promise.prototype.then.call(v);
          log("no error");
        } catch (e) {
          log(e.name);
        }
      log(
        Promise.prototype.catch.call(
          {
            then(a, b) {
              return [a, b].join();
            },
          },
          5,
        ),
      );
      class P extends Promise {}
      const p = Promise.prototype.then.call(P.resolve(1));
      log(p instanceof P);
    },
    want: ["TypeError", "TypeError", "TypeError", "TypeError", ",5", "true"],
  },
  "deep chain": {
    run(log) {
      class P extends Promise {}
      let p = P.resolve(0);
      for (let i = 0; i < 500; i++) p = p.then((v) => v + 1);
      p.then((v) => log(v));
      P.all(
        Array.from({ length: 300 }, (_, i) => (i % 2 ? i : P.resolve(i))),
      ).then((v) =>
        log(
          v.length,
          v.reduce((a, b) => a + b),
        ),
      );
      P.allSettled(
        Array.from({ length: 300 }, (_, i) => (i % 2 ? Promise.reject(i) : i)),
      ).then((v) => log(v.filter((x) => x.status === "rejected").length));
      P.any(Array.from({ length: 300 }, (_, i) => Promise.reject(i))).catch(
        (e) => log(e.errors.length, e.errors[299]),
      );
    },
    want: ["300 44850", "150", "300 299", "500"],
  },
};
