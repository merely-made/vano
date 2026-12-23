// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{fs, path::PathBuf};

use nova_vm::{
    ecmascript::{
        AgentOptions, DefaultHostHooks, GcAgent, String, parse_script, script_evaluation,
    },
    engine::Bindable,
};

fn run_test_file(file_name: &str) {
    let d: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "sources", file_name]
        .iter()
        .collect();
    let contents = fs::read_to_string(d.clone()).expect("Should have been able to read the file");

    let mut agent = GcAgent::new(AgentOptions::default(), &DefaultHostHooks);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        let realm = agent.current_realm(gc.nogc());
        let source_text = String::from_string(agent, contents, gc.nogc());
        let script = parse_script(agent, source_text, realm, false, None, gc.nogc()).unwrap();
        if let Err(err) = script_evaluation(agent, script.unbind(), gc.reborrow()) {
            panic!(
                "Test '{}' failed: {:?}",
                d.display(),
                err.unbind().to_string(agent, gc).to_string_lossy(agent)
            )
        }
    });
}

#[test]
fn destructuring_default_tests() {
    run_test_file("destructuringDefault.test.js");
}

#[test]
fn arguments_reference_tests() {
    run_test_file("argumentsReference.test.js");
}

#[test]
fn block_function_declaration_tests() {
    run_test_file("blockFunctionDeclaration.test.js");
}

#[test]
fn block_function_variable_tests() {
    run_test_file("blockFunctionVariable.test.js");
}

#[test]
fn mapped_arguments_tests() {
    run_test_file("mappedArguments.test.js");
}

#[test]
fn callable_proxy_tests() {
    run_test_file("callableProxy.test.js");
}

#[test]
fn iterator_helper_tests() {
    run_test_file("iteratorHelpers.test.js");
}

#[test]
fn class_private_accessor_tests() {
    run_test_file("classPrivateAccessor.test.js");
}

#[test]
fn uncallable_callee_tests() {
    run_test_file("uncallableCallee.test.js");
}

#[test]
fn labelled_statement_tests() {
    run_test_file("labelledStatement.test.js");
}

#[test]
fn class_code_tests() {
    run_test_file("classCode.test.js");
}

#[test]
fn bound_function_tests() {
    run_test_file("boundFunction.test.js");
}

#[test]
fn class_field_variable_tests() {
    run_test_file("classFieldVariables.test.js");
}

#[test]
fn class_extends_null_tests() {
    run_test_file("classExtendsNull.test.js");
}

#[test]
fn function_source_text_tests() {
    run_test_file("functionSourceText.test.js");
}

#[test]
fn array_pattern_iterator_tests() {
    run_test_file("arrayPatternIterator.test.js");
}

#[test]
fn unsupported_syntax_tests() {
    run_test_file("unsupportedSyntax.test.js");
}

#[test]
fn private_names_of_proxies_tests() {
    run_test_file("privateNamesOfProxies.test.js");
}

#[test]
fn destructuring_order_tests() {
    run_test_file("destructuringOrder.test.js");
}

#[test]
fn class_element_super_tests() {
    run_test_file("classElementSuper.test.js");
}

#[test]
fn class_field_scope_tests() {
    run_test_file("classFieldScope.test.js");
}

#[test]
fn eval_in_class_tests() {
    run_test_file("evalInClass.test.js");
}

#[test]
fn array_sort_tests() {
    run_test_file("arraySort.test.js");
}

#[test]
fn closed_object_tests() {
    run_test_file("closedObjects.test.js");
}

#[test]
fn array_method_tests() {
    run_test_file("arrayMethods.test.js");
}

#[test]
fn big_int_operator_tests() {
    run_test_file("bigIntOperators.test.js");
}

#[test]
fn loose_equality_tests() {
    run_test_file("looseEquality.test.js");
}

#[test]
fn number_operator_tests() {
    run_test_file("numberOperators.test.js");
}

#[test]
fn typed_array_tests() {
    run_test_file("typedArrays.test.js");
}

#[test]
fn number_text_tests() {
    run_test_file("numberTexts.test.js");
}

#[test]
#[cfg(feature = "regexp")]
fn reg_exp_text_tests() {
    run_test_file("regExpText.test.js");
}

#[test]
#[cfg(feature = "date")]
fn date_tests() {
    run_test_file("dates.test.js");
}
