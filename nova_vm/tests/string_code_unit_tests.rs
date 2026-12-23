use nova_vm::{
    ecmascript::{AgentOptions, DefaultHostHooks, GcAgent, String as JsString, Value},
    engine::Bindable,
};

const PRELUDE: &str = r#"
    function check(actual, expected) {
        const show = (value) => JSON.stringify(value);
        if (show(actual) !== show(expected)) {
            throw new Error(show(actual) + " is not " + show(expected));
        }
    }
"#;

fn run(source: &str) {
    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let text = format!("{PRELUDE}{source}\ntrue;");
        let text = JsString::from_string(agent, text, gc.nogc()).unbind();
        match agent.run_script(text, gc.reborrow()) {
            Ok(value) => assert_eq!(value, Value::Boolean(true)),
            Err(error) => {
                let message = error.unbind().to_string(agent, gc);
                panic!("script threw {}", message.to_string_lossy(agent));
            }
        }
    });
    agent.remove_realm(realm);
}

#[test]
fn searches_count_code_units() {
    run(r#"
        check("é😀a".indexOf("a"), 3);
        check("é😀a".lastIndexOf("a"), 3);
        check("😀a".startsWith("a", 1), false);
        check("😀a".startsWith("a", 2), true);
        check("a😀".endsWith("a", 1), true);
        check("a😀".endsWith("a", 2), false);
        check("😀".indexOf("\uDE00"), 1);
        check("😀".includes("\uDE00"), true);
        check("😀".lastIndexOf("\uD83D"), 0);
        check("😀".startsWith("\uD83D"), true);
        check("😀".endsWith("\uDE00"), true);
        check("\uD800".includes("\uFFFD"), false);
        check("abcabc".lastIndexOf("abc", 2), 0);
        check("abc".lastIndexOf("", 9), 3);
        check("abc".indexOf("", 9), 3);
        check("abc".lastIndexOf("c", -1), -1);
    "#);
}

#[test]
fn split_works_on_code_units() {
    run(r#"
        check("😀".split(""), ["\uD83D", "\uDE00"]);
        check("é😀é".split("😀"), ["é", "é"]);
        check("a\uD800b\uD800c".split("\uD800"), ["a", "b", "c"]);
        check("a,b,c".split(",", 2), ["a", "b"]);
        check("a,b,".split(","), ["a", "b", ""]);
        check("abc".split("", 2), ["a", "b"]);
        check("".split(""), []);
        check("".split(","), [""]);
        check("abc".split("abc"), ["", ""]);
        check("x\uD800y".split("y"), ["x\uD800", ""]);
    "#);
}

#[test]
fn replacer_functions_get_code_unit_positions() {
    run(r#"
        const calls = [];
        const record = (...args) => { calls.push(args); return "-"; };
        check("é😀a".replace("a", record), "é😀-");
        check("éaéa".replaceAll("a", record), "é-é-");
        check(calls, [["a", 3, "é😀a"], ["a", 1, "éaéa"], ["a", 3, "éaéa"]]);
        check("é😀".replaceAll("", () => "-"), "-é-\uD83D-\uDE00-");
        check("ab".replaceAll("", "$&-"), "-a-b-");
        check("aaa".replaceAll("aa", "b"), "ba");
        check("a".replace("a", new Proxy(() => "b", {})), "b");
        check("abc".replace(/b/, new Proxy((...args) => args.length, {})), "a3c");
    "#);
}

#[test]
fn a_regular_expression_passes_the_string_to_the_replacer() {
    run(r#"
        const calls = [];
        const record = (...args) => { calls.push(args); return ""; };
        "xay".replace(/a/, record);
        "xaby".replace(/(?<first>a)(z)?/, record);
        check(calls.map((args) => args.length), [3, 6]);
        check(calls[0], ["a", 1, "xay"]);
        check(calls[1].slice(0, 5), ["a", "a", undefined, 1, "xaby"]);
        check(calls[1][5].first, "a");
    "#);
}

#[test]
fn substitutions_follow_the_template_rules() {
    run(r#"
        check("abc".replace("b", "[$$|$&|$`|$'|$0|$1|$<x>|$]"), "a[$|b|a|c|$0|$1|$<x>|$]c");
        check("abc".replace(/(b)/, "$1$01$2$10$11$00"), "abb$2b0b1$00c");
        check("abc".replace(/(?<x>b)|(?<y>q)/, "[$<x>$<y>$<z>$<x]"), "a[b$<x]c");
        check("abc".replace(/b/, "$<x>"), "a$<x>c");
        check("é😀b".replace("b", "$`"), "é😀é😀");
        check("b😀é".replace("b", "$'"), "😀é😀é");
        check("a\uD800b".replace("b", "$`$&"), "a\uD800a\uD800b");
        check("\uD83Db".replace("b", "\uDE00"), "😀");
    "#);
}

#[test]
fn lone_surrogates_survive() {
    run(r#"
        check("a\uD800".repeat(2), "a\uD800a\uD800");
        check("\uDE00\uD83D".repeat(2), "\uDE00😀\uD83D");
        check("A\uD800É".toLowerCase(), "a\uD800é");
        check("a\uD800é".toUpperCase(), "A\uD800É");
        check("a\uD800é".toLocaleUpperCase(), "A\uD800É");
        check("A\uD800É".toLocaleLowerCase(), "a\uD800é");
        check(" \uD800 ".trim(), "\uD800");
        check(" \uD800 ".trimStart(), "\uD800 ");
        check(" \uD800 ".trimEnd(), " \uD800");
        check("e\u0301\uD800e\u0301".normalize("NFC"), "\u00E9\uD800\u00E9");
        check("a".padStart(4, "😀"), "😀\uD83Da");
        check("a\uD800b".replace("b", "c"), "a\uD800c");
        check("a\uD800b".replaceAll("b", "c"), "a\uD800c");
        check("😀".slice(1), "\uDE00");
        check("😀😀".substring(1, 3), "\uDE00\uD83D");
    "#);
}

#[test]
fn oversized_results_throw_a_range_error() {
    run(r#"
        const thrown = (run) => { try { run(); } catch (error) { return error instanceof RangeError; } };
        check(thrown(() => "abc".repeat(2 ** 40)), true);
        check(thrown(() => "abc".padEnd(2 ** 40, "x")), true);
        check(thrown(() => "abc".repeat(-1)), true);
        check("".repeat(2 ** 40), "");
        check("abc".repeat(0), "");
    "#);
}

#[test]
fn strings_compare_by_code_unit() {
    run(r#"
        check("😀" < "\uFFFF", true);
        check("\uFFFF" < "😀", false);
        check("\uD83D" < "😀", true);
        check("\uD83Da" < "😀", true);
        check("😀" < "\uDE00", true);
        check(
            ["\uFFFF", "😀", "\uE000", "\uD83D", "\uD83Da", "z"].sort(),
            ["z", "\uD83D", "\uD83Da", "😀", "\uE000", "\uFFFF"],
        );
    "#);
}

#[test]
fn replacing_works_across_many_matches() {
    run(r#"
        const text = "éa".repeat(10000);
        const positions = [];
        text.replaceAll("a", (_, position) => { positions.push(position); return ""; });
        check(positions.length, 10000);
        check(positions.every((position, index) => position === 2 * index + 1), true);
        check(text.replaceAll("a", "bc") === "ébc".repeat(10000), true);
        check(text.replace("a", "bc") === "ébc" + "éa".repeat(9999), true);
        check("a".repeat(8192).replaceAll("a", "b") === "b".repeat(8192), true);
        check("a".repeat(5000).replaceAll("", "-") === "-" + "a-".repeat(5000), true);
    "#);
}
