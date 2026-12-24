// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// A script and `eval` create the names of functions in blocks first, then the
// functions and then the variables, each in the order of the source text.

var one_z = 1, one_y, one_x;
function one_f() {}
var one_w = 2;
function one_a() {}
var one_b, one_z;
for (var one_i of []);
{
  var [one_c, { one_d, e: one_e }] = [1, {}];
  function one_g() {}
}
function one_f() { return "last"; }
function one_m() {}

const failures = [];
const names = (start) => Reflect.ownKeys(globalThis)
  .filter((name) => typeof name === "string" && name.startsWith(start))
  .map((name) => name.slice(start.length))
  .join();
const check = (name, value, expected) => {
  if (value !== expected) failures.push(`${name}: ${value}, expected ${expected}`);
};

check("script", names("one_"), "g,a,f,m,z,y,x,w,b,i,c,d,e");
check("last function", one_f(), "last");

(0, eval)("var two_q, two_p; function two_o() {} var two_n; function two_l() {}");
check("indirect eval", names("two_"), "o,l,q,p,n");
eval("var three_q, three_p; function three_o() {} var three_n; function three_l() {}");
check("direct eval", names("three_"), "o,l,q,p,n");

// Many names, which would share the places of a small table.
const many = Array.from({ length: 300 }, (_, i) => `v${(i * 7919) % 300}`);
(0, eval)(`var ${many.map((name) => `many_${name}`).join()};`);
check("many names", names("many_"), many.join());

// A collection while the names are being created.
Object.defineProperty(globalThis, "four_b", { value: 1, writable: true, configurable: false });
(0, eval)(`var ${Array.from({ length: 2000 }, (_, i) => `four_long_name_of_a_variable_${i}`).join()};`);
check(
  "after a collection",
  names("four_long_name_of_a_variable_"),
  Array.from({ length: 2000 }, (_, i) => i).join(),
);

if (failures.length !== 0) throw new Error(failures.join("\n"));
