// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// What `Function.prototype.toString` returns.

const text = (f) => Function.prototype.toString.call(f);
const same = (what, f, expected) => {
  if (text(f) !== expected) {
    throw new Error(`${what}: expected ${expected}, got ${text(f)}`);
  }
};
const getter = (object, key) => Object.getOwnPropertyDescriptor(object, key).get;
const setter = (object, key) => Object.getOwnPropertyDescriptor(object, key).set;

function  declared ( a, /* b */ c ) { /* d */ }
same("declaration", declared, "function  declared ( a, /* b */ c ) { /* d */ }");
same("expression", function ( ) { }, "function ( ) { }");
same("async function", async function  f ( ) { }, "async function  f ( ) { }");
same("generator", function * ( ) { }, "function * ( ) { }");
same("arrow function", ( a ) => { }, "( a ) => { }");
same("async arrow function", async  a  =>  a, "async  a  =>  a");
same("new Function", new Function("a", "b", "return a"), "function anonymous(a,b\n) {\nreturn a\n}");

// Object methods begin with their name, or with what stands before it.
const key = "computed";
const object = {
  method ( a ) { }, get value ( ) { return 1 }, set value ( v ) { }, async wait() {},
  *each() {}, async  *  all() {}, [ key ]() {}, "a string" () {}, 5() {},
  property: function  ( ) { }, arrow: ( ) => 1, class: class  { },
};
same("method", object.method, "method ( a ) { }");
same("getter", getter(object, "value"), "get value ( ) { return 1 }");
same("setter", setter(object, "value"), "set value ( v ) { }");
same("async method", object.wait, "async wait() {}");
same("generator method", object.each, "*each() {}");
same("async generator method", object.all, "async  *  all() {}");
same("computed name", object.computed, "[ key ]() {}");
same("string name", object["a string"], "\"a string\" () {}");
same("number name", object[5], "5() {}");
same("function in a property", object.property, "function  ( ) { }");
same("arrow function in a property", object.arrow, "( ) => 1");
same("class in a property", object.class, "class  { }");

// The text of a class is that of its whole definition, with and without a
// constructor.
class  Written { constructor ( a ) { this.a = a } /* end */ }
same("class", Written, "class  Written { constructor ( a ) { this.a = a } /* end */ }");
same("the constructor property", Written.prototype.constructor, text(Written));
class  Unwritten { field = 1; }
same("class without a constructor", Unwritten, "class  Unwritten { field = 1; }");
class Derived extends  Unwritten { }
same("derived class", Derived, "class Derived extends  Unwritten { }");
same("derived class with a field", class extends Unwritten { a = 1 }, "class extends Unwritten { a = 1 }");
same("class without a name", class { }, "class { }");

// Class methods don't include the `static` before them.
class Members {
  method ( ) { } get value ( ) { return 1 } set value ( v ) { } async wait() {} *each() {}
  [ key ]() {} #hidden ( ) { } get #hiddenValue() { return text(this.#hidden) }
  static plain ( ) { } static /* a */ // b
    /* c */ async  *  commented() {}
  static get value ( ) { return 2 } static static() {} static [ key ]() {}
  static #own ( ) { } static own() { return this.#own }
  static async() {} static get() {} static 'static'() {}
  hidden() { return this.#hidden } hiddenText() { return this.#hiddenValue }
  static() {}
}
const { prototype } = Members;
same("class method", prototype.method, "method ( ) { }");
same("class getter", getter(prototype, "value"), "get value ( ) { return 1 }");
same("class setter", setter(prototype, "value"), "set value ( v ) { }");
same("async class method", prototype.wait, "async wait() {}");
same("generator class method", prototype.each, "*each() {}");
same("computed class method", prototype.computed, "[ key ]() {}");
same("private method", new Members().hidden(), "#hidden ( ) { }");
same("static method", Members.plain, "plain ( ) { }");
same("static method after comments", Members.commented, "async  *  commented() {}");
same("static getter", getter(Members, "value"), "get value ( ) { return 2 }");
same("computed static method", Members.computed, "[ key ]() {}");
same("private static method", Members.own(), "#own ( ) { }");
same("static method named async", Members.async, "async() {}");
same("static method named get", Members.get, "get() {}");
same("static method named by a string", Members.static, "'static'() {}");
same("method named static", prototype.static, "static() {}");
if (new Members().hiddenText() !== "#hidden ( ) { }") throw new Error("private getter");

// Functions that don't come from source text have the form of a NativeFunction.
same("built-in function", Array.prototype.map, "function map() { [native code] }");
same("built-in constructor", Array, "function Array() { [native code] }");
same("built-in getter", getter(Map.prototype, "size"), "function get size() { [native code] }");
same("symbol name", RegExp.prototype[Symbol.match], "function [Symbol.match]() { [native code] }");
same("bound function", declared.bind(null), "function () { [native code] }");
same("proxy", new Proxy(declared, {}), "function () { [native code] }");
