use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString, Value},
    engine::Bindable,
};

fn assert_script(source: &str) {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let text = JsString::from_string(agent, source.to_owned(), gc.nogc()).unbind();
        match agent.run_script(text, gc.reborrow()) {
            Ok(value) => {
                let value = value.unbind();
                let shown = value
                    .string_repr(agent, gc)
                    .to_string_lossy(agent)
                    .into_owned();
                assert_eq!(value, Value::Boolean(true), "script returned {shown}");
            }
            Err(error) => {
                let message = error.unbind().to_string(agent, gc);
                panic!("script threw {}", message.to_string_lossy(agent));
            }
        }
    });
    agent.remove_realm(realm);
}

#[test]
fn equal_numbers_are_one_key_when_built_from_an_array() {
    assert_script(
        r#"
        const number = 0.1234567890123;
        const bigint = 123456789012345678901234567890n;
        const values = [number, number * 1, bigint, bigint + 0n, NaN, 0 / 0, 0, -0];
        const set = new Set(values);
        const map = new Map(values.map((value, index) => [value, index]));
        const added = new Set();
        for (const value of values) added.add(value);
        set.size === 4 && map.size === 4 && added.size === 4
            && [...map.values()].join() === "1,3,5,7"
            && [...set].join() === [...added].join();
        "#,
    );
}

#[test]
fn every_nan_is_one_key() {
    assert_script(
        r#"
        const numbers = new Float64Array(3);
        const bits = new BigUint64Array(numbers.buffer);
        bits[0] = 0x7ff8000000000000n;
        bits[1] = 0xfff8000000000000n;
        bits[2] = 0x7ff800000000beefn;
        const map = new Map([[numbers[1], "found"]]);
        new Set(numbers).size === 1 && map.get(numbers[2]) === "found"
            && map.get(NaN) === "found" && Map.groupBy(numbers, (n) => n).size === 1;
        "#,
    );
}

#[test]
fn constructors_add_entries_with_the_method_of_the_class() {
    assert_script(
        r#"
        class Doubled extends Set {
            add(value) { return super.add(value * 2); }
        }
        class Loud extends Map {
            set(key, value) { return super.set(key + "!", value); }
        }
        const own = Set.prototype.add;
        let calls = 0;
        Set.prototype.add = function (value) { calls++; return own.call(this, value); };
        const patched = new Set([1, 2, 3]);
        Set.prototype.add = own;
        [...new Doubled([1, 2, 3])].join() === "2,4,6"
            && [...new Loud([["a", 1], ["b", 2]]).keys()].join() === "a!,b!"
            && calls === 3 && patched.size === 3;
        "#,
    );
}

#[test]
fn iterators_go_on_after_a_collection_was_cleared() {
    assert_script(
        r#"
        const set = new Set([1, 2, 3]);
        const values = set.values();
        values.next();
        set.clear();
        set.add(4).add(5);
        const map = new Map([[1, 1], [2, 2]]);
        const entries = map.entries();
        entries.next();
        entries.next();
        map.clear();
        map.set(3, 3);
        const finished = new Set([1]).values();
        [...finished];
        [...values].join() === "4,5" && [...entries].join() === "3,3"
            && finished.next().done;
        "#,
    );
}

#[test]
fn iterators_keep_their_place_while_entries_come_and_go() {
    assert_script(
        r#"
        const map = new Map();
        for (let i = 0; i < 100; i++) map.set(i, i);
        const places = [];
        for (let start = 0; start < 100; start += 10) {
            const iterator = map.keys();
            for (let i = 0; i < start; i++) iterator.next();
            places.push([start, iterator]);
        }
        // Leaves gaps in the middle of the map, again and again.
        for (let round = 0; round < 50; round++) {
            for (let i = 0; i < 20; i++) map.set("new" + round + "-" + i, 0);
            for (let i = 0; i < 20; i++) map.delete("new" + round + "-" + i);
        }
        for (let i = 1; i < 100; i += 2) map.delete(i);
        for (let i = 0; i < 1000; i++) { map.set("more", 0); map.delete("more"); }
        map.set("last", 0);
        const expected = [...map.keys()];
        places.every(([start, iterator]) => {
            const left = [...iterator].join();
            return left === expected.filter((key) => key === "last" || key >= start).join();
        });
        "#,
    );
}

#[test]
fn for_each_visits_what_is_added_and_skips_what_is_deleted() {
    assert_script(
        r#"
        const seen = [];
        const set = new Set([1, 2, 3, 4]);
        set.forEach((value) => {
            seen.push(value);
            if (seen.length === 1) {
                set.delete(2);
                for (let i = 0; i < 100; i++) { set.add("x" + i); }
                for (let i = 0; i < 100; i++) { set.delete("x" + i); }
                set.add(5);
                set.delete(1);
                set.add(1);
            }
        });
        const map = new Map([["a", 1], ["b", 2]]);
        const cleared = [];
        map.forEach((value, key) => {
            cleared.push(key);
            if (key === "a") { map.clear(); map.set("c", 3); }
        });
        seen.join() === "1,3,4,5,1" && cleared.join() === "a,c";
        "#,
    );
}

#[test]
fn a_thrown_error_ends_a_loop_over_a_collection() {
    assert_script(
        r#"
        const set = new Set([1, 2, 3]);
        let thrown = 0;
        for (let round = 0; round < 3; round++) {
            try { set.forEach(() => { throw new Error("stop"); }); } catch { thrown++; }
            try {
                set.isSubsetOf({ size: 9, has() { throw new Error("stop"); }, keys() {} });
            } catch { thrown++; }
        }
        const iterator = set.values();
        iterator.next();
        for (let i = 0; i < 1000; i++) { set.add("gap" + i); }
        for (let i = 0; i < 1000; i++) { set.delete("gap" + i); }
        for (let i = 0; i < 10000; i++) { set.add("gap"); set.delete("gap"); }
        thrown === 6 && [...iterator].join() === "2,3";
        "#,
    );
}

#[test]
fn set_methods_combine_and_compare() {
    assert_script(
        r#"
        const a = new Set([1, 2, 3]), b = new Set([3, 4]);
        const like = {
            size: 2,
            has(value) { return value === 1; },
            *keys() { yield 1; yield 1; yield 9; },
        };
        const show = (value) => typeof value === "boolean" ? value : [...value].join();
        [
            show(a.union(b)), show(a.intersection(b)), show(a.difference(b)),
            show(a.symmetricDifference(b)), a.isSubsetOf(b), a.isSupersetOf(new Set([1])),
            a.isDisjointFrom(new Set([7])), show(a.union(like)), show(a.intersection(like)),
            show(a.difference(like)), show(a.symmetricDifference(like)), a.isDisjointFrom(like),
            show(a.union(new Map([["k", 1]]))),
        ].join("|") === "1,2,3,4|3|1,2|1,2,4|false|true|true|1,2,3,9|1|2,3|2,3,9|false|1,2,3,k";
        "#,
    );
}

#[test]
fn set_methods_survive_changes_and_collections() {
    assert_script(
        r#"
        const values = Array.from({ length: 40 }, (_, i) => ({ i }));
        const set = new Set(values);
        const other = {
            size: 100,
            has(value) {
                new ArrayBuffer(4_000_000);
                if (value.i < 40) { set.delete(value); set.add({ i: value.i + 100 }); }
                return value.i % 2 === 0;
            },
            keys() { return set.keys(); },
        };
        const common = set.intersection(other);
        const kept = [...common].map((value) => value.i);
        kept.length === 40 && kept.every((i) => i % 2 === 0)
            && [...set].every((value) => value.i >= 100);
        "#,
    );
}

#[test]
fn get_or_insert_adds_a_value_once() {
    assert_script(
        r#"
        const map = new Map([["a", 1]]);
        const weak = new WeakMap();
        const key = {};
        let calls = 0;
        const make = (k) => { calls++; return k + "!"; };
        const results = [
            map.getOrInsert("a", 2), map.getOrInsert("b", 2), map.getOrInsertComputed("b", make),
            map.getOrInsertComputed("c", make), map.getOrInsertComputed("c", make),
            weak.getOrInsert(key, 5), weak.getOrInsert(key, 6),
            weak.getOrInsertComputed(key, make),
        ];
        // The callback may add the key itself. Its result wins.
        map.getOrInsertComputed("d", () => { map.set("d", "inner"); return "outer"; });
        let refused = 0;
        try { map.getOrInsertComputed("e", 1); } catch (error) { refused += error instanceof TypeError; }
        try { weak.getOrInsert(1, 1); } catch (error) { refused += error instanceof TypeError; }
        results.join() === "1,2,2,c!,c!,5,5,5" && calls === 1 && map.get("d") === "outer"
            && refused === 2 && !map.has("e");
        "#,
    );
}
