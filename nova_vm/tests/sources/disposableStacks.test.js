// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// DisposableStack, AsyncDisposableStack and SuppressedError. What `await using`
// declarations and AsyncDisposableStack do asynchronously ends up in `result`.

const wrong = [];
/// The test runs once more with a function that collects garbage.
const collect = globalThis.collect ?? (() => {});
function check(name, actual, expected) {
  if (String(actual) !== expected) wrong.push(`${name}: ${String(actual)} instead of ${expected}`);
}
function name(f) {
  try { f(); return "nothing"; } catch (error) { return error.name; }
}

// SuppressedError
{
  const error = new SuppressedError("error", "suppressed", "message");
  check("SuppressedError", Object.getOwnPropertyNames(error).filter((n) => n !== "stack"), "message,error,suppressed");
  check("its values", [error.error, error.suppressed, error.message, error instanceof Error], "error,suppressed,message,true");
  check("without new", SuppressedError(1, 2) instanceof SuppressedError, "true");
  check("without a message", Object.hasOwn(new SuppressedError(1, 2), "message"), "false");
  check("enumerable", Object.keys(error), "");
  check("prototype", [Object.getPrototypeOf(SuppressedError) === Error, SuppressedError.length, SuppressedError.name, SuppressedError.prototype.message], "true,3,SuppressedError,");
  check("order", (() => { const log = []; new SuppressedError(1, 2, { toString() { log.push("message"); return ""; } }); return log; })(), "message");
  class Sub extends SuppressedError {}
  check("subclass", [new Sub(1, 2) instanceof Sub, Object.prototype.toString.call(new Sub(1, 2))], "true,[object Error]");
}

// DisposableStack
{
  const log = [];
  const stack = new DisposableStack();
  const value = { [Symbol.dispose]() { collect(); log.push("value"); } };
  check("use gives the value", stack.use(value) === value, "true");
  check("use of null", [stack.use(null), stack.use(undefined)], ",");
  check("adopt gives the value", stack.adopt(5, function (v) { log.push(`adopted ${v} ${this === undefined || this === globalThis}`); }), "5");
  check("defer gives nothing", stack.defer(() => log.push("deferred")), "undefined");
  check("not disposed", stack.disposed, "false");
  collect();
  const moved = stack.move();
  collect();
  check("moved", [stack.disposed, moved.disposed, log.length, moved instanceof DisposableStack], "true,false,0,true");
  check("a moved stack is empty", [stack.dispose(), log.length], ",0");
  moved.dispose(); moved.dispose();
  check("dispose", log, "deferred,adopted 5 true,value");
  check("disposed", moved.disposed, "true");
  for (const f of ["use", "adopt", "defer", "move"]) check(`${f} after dispose`, name(() => moved[f](null, () => {})), "ReferenceError");
  check("dispose method", DisposableStack.prototype[Symbol.dispose] === DisposableStack.prototype.dispose, "true");
  check("wrong this values", ["use", "adopt", "defer", "move", "dispose"].map((f) => name(() => DisposableStack.prototype[f].call({}))), "TypeError,TypeError,TypeError,TypeError,TypeError");
  check("values without a method", [name(() => new DisposableStack().use({})), name(() => new DisposableStack().use(1)), name(() => new DisposableStack().adopt(1, 1)), name(() => new DisposableStack().defer({}))], "TypeError,TypeError,TypeError,TypeError");
  check("called without new", name(() => DisposableStack()), "TypeError");
  check("tag", Object.prototype.toString.call(stack), "[object DisposableStack]");
}
{
  const stack = new DisposableStack();
  stack.defer(() => { throw 1; }); stack.defer(() => { throw 2; }); stack.defer(() => { throw 3; });
  let error;
  try { stack.dispose(); } catch (e) { error = e; }
  check("errors", [error.error, error.suppressed.error, error.suppressed.suppressed], "1,2,3");
}
{
  const log = [];
  { using stack = new DisposableStack(); stack.defer(() => log.push("first")); stack.defer(() => { log.push("second"); check("a stack that is being disposed of", name(() => stack.defer(() => {})), "ReferenceError"); }); }
  check("in a using declaration", log, "second,first");
  class Sub extends DisposableStack {}
  const sub = new Sub(); sub.defer(() => {});
  check("move of a subclass", [sub.move() instanceof Sub, new Sub() instanceof Sub], "false,true");
}

// Iterators can be disposed of.
{
  const log = [];
  const iterator = { __proto__: Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())), return() { log.push("return"); return {}; } };
  { using i = iterator; }
  iterator.return = undefined;
  { using i = iterator; }
  check("iterators", log, "return");
  function* generate() { try { yield 1; } finally { log.push("generator"); } }
  { using g = generate(); g.next(); }
  check("generators", log, "return,generator");
}

// Asynchronous parts
globalThis.result = "waiting";
const lines = [];
const later = (name, error) => ({ async [Symbol.asyncDispose]() { collect(); lines.push(`-${name}`); await null; collect(); lines.push(`-${name}.`); if (error) throw error; } });
async function check2(name, f, expected) {
  lines.length = 0;
  try { lines.push(await f()); } catch (error) { lines.push(error instanceof SuppressedError ? `${error.error}/${error.suppressed}` : error instanceof Error ? error.name : error); }
  check(name, lines.map(String).join(" "), expected);
}
(async () => {
  await check2("await using", async () => { await using a = later("a"); using b = { [Symbol.dispose]() { lines.push("-b"); } }; await using c = later("c"); lines.push("body"); return "end"; }, "body -c -c. -b -a -a. end");
  await check2("errors", async () => { await using a = later("a", 1); await using b = later("b", 2); }, "-b -b. -a -a. 1/2");
  await check2("error of the body", async () => { await using a = later("a", 1); throw 2; }, "-a -a. 1/2");
  await check2("loops", async () => { for (let i = 0; i < 3; i++) { await using a = later(i); if (i === 0) continue; break; } for (await using a of [later("x"), null]) lines.push("round"); for await (await using a of [Promise.resolve(later("y"))]) break; }, "-0 -0. -1 -1. round -x -x. round -y -y. undefined");
  await check2("a synchronous method isn't waited for", async () => { await using a = { [Symbol.dispose]() { lines.push("-a"); return new Promise(() => {}); } }; }, "-a undefined");
  await check2("null takes a turn", async () => { const p = (async () => { { await using a = null; lines.push("in"); } lines.push("out"); })(); lines.push("sync"); await p; }, "in sync out undefined");
  await check2("no method", async () => { await using a = {}; }, "TypeError");
  await check2("async generators", async () => { async function* g() { await using a = later("a"); yield 1; yield 2; } for await (const v of g()) { lines.push(v); break; } }, "1 -a -a. undefined");
  await check2("async arrow function", async () => { const f = async () => { await using a = later("a"); return 5; }; return f(); }, "-a -a. 5");

  const stack = new AsyncDisposableStack();
  stack.use(later("a")); stack.use(null); stack.adopt(5, async (v) => { lines.push(`-${v}`); }); stack.defer(() => { lines.push("-d"); });
  const moved = stack.move();
  await check2("AsyncDisposableStack", async () => { lines.push(stack.disposed, moved.disposed); const p = moved.disposeAsync(); lines.push(moved.disposed); await p; await moved.disposeAsync(); }, "true false -d true -5 -a -a. undefined");
  await check2("its errors", async () => { const s = new AsyncDisposableStack(); s.defer(async () => { throw 1; }); s.defer(() => { throw 2; }); await s.disposeAsync(); }, "1/2");
  await check2("a wrong this value rejects", async () => { const p = AsyncDisposableStack.prototype.disposeAsync.call({}); lines.push(p instanceof Promise); await p; }, "true TypeError");
  await check2("async iterators", async () => { const i = { __proto__: Object.getPrototypeOf(Object.getPrototypeOf(Object.getPrototypeOf((async function* () {})()))), async return() { lines.push("return"); return {}; } }; { await using a = i; } }, "return undefined");
  globalThis.result = wrong.length > 0 ? wrong.join("\n") : "done";
})();
if (wrong.length > 0) throw new Error(wrong.join("\n"));
