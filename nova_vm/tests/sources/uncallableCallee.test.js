const messageOf = (callback) => {
  try {
    callback();
  } catch (error) {
    if (!(error instanceof TypeError)) throw new Error(`wrong type: ${error}`);
    return error.message;
  }
  throw new Error("the call did not throw");
};
const expect = (callback, message) => {
  const actual = messageOf(callback);
  if (actual !== message) throw new Error(`expected "${message}", got "${actual}"`);
};

const object = { value: 1, nested: {} };
const key = "computed";
const symbol = Symbol("tag");
let variable = {};

expect(() => object.missing(), "'missing' is not a function");
expect(() => object.nested.deeper(), "'deeper' is not a function");
expect(() => object.value(), "'value' is not a function");
expect(() => object[key](), "'computed' is not a function");
expect(() => object[7](), "'7' is not a function");
expect(() => object[symbol](), "'Symbol(\"tag\")' is not a function");
expect(() => variable(), "'variable' is not a function");
expect(() => (1, variable)(), "Not a callable object");

let evaluated = 0;
messageOf(() => object.missing(evaluated++));
if (evaluated !== 1) throw new Error("arguments are evaluated before the check");

class Private {
  #field = 1;
  call() {
    this.#field();
  }
}
expect(() => new Private().call(), "A private member is not a function");

class Derived extends Object {
  call() {
    super.absent();
  }
}
expect(() => new Derived().call(), "'absent' is not a function");

const callable = new Proxy(() => 3, {});
if (callable() !== 3) throw new Error("a callable proxy is still called");
expect(() => new Proxy({}, {})(), "Not a callable object");
