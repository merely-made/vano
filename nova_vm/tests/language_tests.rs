// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{cell::RefCell, collections::VecDeque, fmt, fs, path::PathBuf};

use nova_vm::{
    ecmascript::{AgentOptions, GcAgent, HostHooks, Job, String, parse_script, script_evaluation},
    engine::Bindable,
};

#[derive(Default)]
struct JobQueue {
    jobs: RefCell<VecDeque<Job>>,
}

impl fmt::Debug for JobQueue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobQueue").finish_non_exhaustive()
    }
}

impl HostHooks for JobQueue {
    fn enqueue_generic_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_promise_job(&self, job: Job) {
        self.jobs.borrow_mut().push_back(job);
    }

    fn enqueue_timeout_job(&self, job: Job, _milliseconds: u64) {
        self.jobs.borrow_mut().push_back(job);
    }
}

/// Runs a test, which throws if something is wrong.
///
/// A test with an asynchronous part sets the global `asyncOutcome`, which has to
/// be "done" after the last job.
fn run_test_file(file_name: &str) {
    let d: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "sources", file_name]
        .iter()
        .collect();
    let contents = fs::read_to_string(d.clone()).expect("Should have been able to read the file");

    let host: &'static JobQueue = Box::leak(Box::default());
    let mut agent = GcAgent::new(AgentOptions::default(), host);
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
        loop {
            let Some(job) = host.jobs.borrow_mut().pop_front() else {
                break;
            };
            job.run(agent, gc.reborrow())
                .expect("Should have been able to run the job");
        }
        let outcome = String::from_static_str(
            agent,
            "'asyncOutcome' in globalThis ? asyncOutcome : 'done'",
            gc.nogc(),
        );
        let outcome = agent
            .run_script(outcome.unbind(), gc.reborrow())
            .unwrap()
            .unbind();
        let outcome = outcome.string_repr(agent, gc);
        assert_eq!(
            outcome.to_string_lossy(agent),
            "done",
            "Test '{}'",
            d.display()
        );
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
fn array_from_async_tests() {
    run_test_file("arrayFromAsync.test.js");
}

#[test]
#[cfg(feature = "temporal")]
fn temporal_tests() {
    run_test_file("temporal.test.js");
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
#[cfg(feature = "array-buffer")]
fn uint8_array_text_tests() {
    run_test_file("uint8ArrayText.test.js");
}

#[test]
fn number_text_tests() {
    run_test_file("numberTexts.test.js");
}

#[test]
#[cfg(feature = "math")]
fn math_function_tests() {
    run_test_file("mathFunctions.test.js");
}

#[test]
#[cfg(feature = "regexp")]
fn reg_exp_text_tests() {
    run_test_file("regExpText.test.js");
}

#[test]
#[cfg(feature = "regexp")]
fn reg_exp_literal_tests() {
    run_test_file("regExpLiterals.test.js");
}

#[test]
#[cfg(feature = "regexp")]
fn reg_exp_match_tests() {
    run_test_file("regExpMatches.test.js");
}

#[test]
#[cfg(feature = "json")]
fn json_source_text_tests() {
    run_test_file("jsonSourceText.test.js");
}

#[test]
#[cfg(feature = "annex-b-regexp")]
fn reg_exp_legacy_tests() {
    run_test_file("regExpLegacy.test.js");
}

#[test]
#[cfg(feature = "regexp")]
fn reg_exp_early_error_tests() {
    run_test_file("regExpEarlyErrors.test.js");
}

#[test]
fn global_name_tests() {
    run_test_file("globalNames.test.js");
}

#[test]
#[cfg(feature = "date")]
fn date_tests() {
    run_test_file("dates.test.js");
}

#[test]
fn spread_argument_tests() {
    run_test_file("spreadArguments.test.js");
}

#[test]
fn values_in_expressions_tests() {
    run_test_file("valuesInExpressions.test.js");
}

#[test]
fn optional_chain_tests() {
    run_test_file("optionalChains.test.js");
}

#[test]
fn removed_global_tests() {
    run_test_file("removedGlobals.test.js");
}

#[test]
fn statement_value_tests() {
    run_test_file("statementValues.test.js");
}

#[test]
fn with_statement_tests() {
    run_test_file("withStatement.test.js");
}

#[test]
fn large_program_tests() {
    run_test_file("largePrograms.test.js");
}

#[test]
fn memory_limit_tests() {
    run_test_file("memoryLimits.test.js");
}

#[test]
fn later_scripts_can_replace_variables_made_by_eval() {
    let host: &'static JobQueue = Box::leak(Box::default());
    let mut agent = GcAgent::new(AgentOptions::default(), host);
    let realm = agent.create_default_realm();
    agent.run_in_realm(&realm, |agent, mut gc| {
        for (source, accepted) in [
            (
                "eval('var made; function called() {}'); var kept = 1;",
                true,
            ),
            ("let made = 2; const called = 3;", true),
            (
                "if (made + called !== 5 || made in this) throw 'wrong';",
                true,
            ),
            ("let kept = 4;", false),
            ("let made = 5;", false),
            ("var made;", false),
            ("var kept;", true),
        ] {
            let source_text = String::from_static_str(agent, source, gc.nogc());
            let result = agent.run_script(source_text.unbind(), gc.reborrow());
            assert_eq!(result.is_ok(), accepted, "{source}");
        }
    });
}

#[test]
fn strict_script_tests() {
    run_test_file("strictScripts.test.js");
}

#[test]
fn for_in_initializer_tests() {
    run_test_file("forInInitializers.test.js");
}

#[test]
fn legacy_accessor_tests() {
    run_test_file("legacyAccessors.test.js");
}

#[test]
fn template_object_tests() {
    run_test_file("templateObjects.test.js");
}

#[test]
fn property_name_tests() {
    run_test_file("propertyNames.test.js");
}

#[test]
fn cached_name_tests() {
    run_test_file("cachedNames.test.js");
}

#[test]
fn generator_prototype_tests() {
    run_test_file("generatorPrototypes.test.js");
}

#[test]
fn lone_surrogate_tests() {
    run_test_file("loneSurrogates.test.js");
}

#[test]
fn early_error_tests() {
    run_test_file("earlyErrors.test.js");
}

#[test]
fn builtin_detail_tests() {
    run_test_file("builtinDetails.test.js");
}

#[test]
fn weak_map_chain_tests() {
    run_test_file("weakMapChains.test.js");
}

#[test]
#[cfg(feature = "proposal-float16array")]
fn half_float_tests() {
    run_test_file("halfFloats.test.js");
}

#[test]
fn large_array_tests() {
    run_test_file("largeArrays.test.js");
}

#[test]
fn object_spread_tests() {
    run_test_file("objectSpread.test.js");
}

#[test]
fn async_generator_delegation_tests() {
    run_test_file("asyncGeneratorDelegation.test.js");
}

#[test]
fn async_iterator_close_tests() {
    run_test_file("asyncIteratorClose.test.js");
}

#[test]
fn iteration_values_tests() {
    run_test_file("iterationValues.test.js");
}

#[test]
fn function_caller_tests() {
    run_test_file("functionCaller.test.js");
}
