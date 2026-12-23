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
fn only_global_and_sticky_searches_write_last_index() {
    assert_script(
        r#"
        const plain = /a/;
        plain.lastIndex = 7;
        const found = plain.test("a") && plain.exec("a").index === 0;
        const missed = !plain.test("b") && plain.exec("b") === null;

        const global = /a/g;
        const first = global.test("aba") && global.lastIndex === 1;
        const second = global.exec("aba").index === 2 && global.lastIndex === 3;
        const end = !global.test("aba") && global.lastIndex === 0;
        global.lastIndex = 9;
        const beyond = !global.test("aba") && global.lastIndex === 0;

        found && missed && plain.lastIndex === 7 && first && second && end && beyond;
        "#,
    );
}

#[test]
fn a_frozen_expression_throws_when_it_has_to_write_last_index() {
    assert_script(
        r#"
        function throwsTypeError(run) {
            try { run(); } catch (error) { return error instanceof TypeError; }
            return false;
        }
        const global = Object.freeze(/a/g);
        const sticky = Object.freeze(/a/y);
        const plain = Object.freeze(/a/);
        throwsTypeError(() => global.test("a"))
            && throwsTypeError(() => global.exec("b"))
            && throwsTypeError(() => sticky.exec("a"))
            && throwsTypeError(() => sticky.test("b"))
            && plain.test("a")
            && plain.exec("b") === null;
        "#,
    );
}

#[test]
fn sticky_searches_match_only_at_last_index() {
    assert_script(
        r#"
        function at(expression, index, text) {
            expression.lastIndex = index;
            const found = expression.exec(text);
            return `${found && found.join("|")}/${found && found.length}/${expression.lastIndex}`;
        }
        [
            at(/\w+/y, 4, "one two") === "two/1/7",
            at(/\w+/y, 3, "one two") === "null/null/0",
            at(/b|ab/y, 0, "ab") === "ab/1/2",
            at(/(a)(b)?/y, 0, "ac") === "a|a|/3/1",
            at(/(?<first>a)|(?<second>b)/y, 1, "ab") === "b||b/3/2",
            at(/(a)\1/y, 0, "aab") === "aa|a/2/2",
            at(/(a)\1/y, 1, "aab") === "null/null/0",
            at(/$/y, 2, "ab") === "/1/2",
            at(/^b/my, 2, "a\nb") === "b/1/3",
            at(/^b/y, 2, "a\nb") === "null/null/0",
            at(/(?<=a)b/y, 1, "ab") === "b/1/2",
        ].map((passed, index) => passed ? "" : index).join("") === "";
        "#,
    );
}

#[test]
fn matches_are_found_in_code_units() {
    assert_script(
        r#"
        const text = "x\u{1F600}y\u{1F600}";
        const trail = /\uDE00/g;
        const emoji = /\u{1F600}/gu;
        [
            trail.exec(text).index === 2 && trail.lastIndex === 3,
            [...text.matchAll(emoji)].map((found) => found.index).join() === "1,4",
            /./.exec("\u{1F600}")[0].length === 1,
            /./u.exec("\u{1F600}")[0].length === 2,
            /y/.exec(text).index === 3,
            "a\uD800b".match(/[\uD800]/).index === 1,
            new RegExp("\uD800").test("\uD800"),
            !new RegExp("\uD800", "u").test("\u{1F600}\uDC00"),
            /(?<face>.)$/su.exec(text).groups.face === "\u{1F600}",
            /É/i.test("caf\u00E9"),
        ].map((passed, index) => passed ? "" : index).join("") === "";
        "#,
    );
}

#[test]
fn expressions_with_one_pattern_keep_their_own_state() {
    assert_script(
        r#"
        const first = /a/g;
        const second = /a/g;
        const constructed = new RegExp("a", "g");
        first.test("ba");
        const apart = first.lastIndex === 2 && second.lastIndex === 0 && constructed.lastIndex === 0;
        apart && /a/i.test("A") && !second.test("A") && /a.b/s.test("a\nb") && !/a.b/.test("a\nb");
        "#,
    );
}

#[test]
fn flags_lists_every_flag_in_order() {
    assert_script(
        r#"
        /a/dgimsuy.flags === "dgimsuy"
            && /a/dgimsvy.flags === "dgimsvy"
            && /a/ms.flags === "ms"
            && /a/.flags === ""
            && "xay".split(/a/uy).join() === "x,y"
            && "xAy".split(/a/gimsuy).join() === "x,y";
        "#,
    );
}
