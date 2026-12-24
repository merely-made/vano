// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Formatting values and errors.

use nova_vm::{
    ecmascript::{Agent, JsError, JsResult, Value},
    engine::{Bindable, GcScope},
};
use oxc_diagnostics::{GraphicalReportHandler, NamedSource, OxcDiagnostic};

pub fn print_result(agent: &mut Agent, result: JsResult<Value>, verbose: bool, gc: GcScope) {
    match result {
        Ok(result) => {
            if verbose {
                println!("{result:?}");
            }
        }
        Err(error) => {
            eprintln!(
                "Uncaught exception: {}",
                error
                    .value()
                    .unbind()
                    .string_repr(agent, gc)
                    .as_wtf8(agent)
                    .to_string_lossy()
            );
            std::process::exit(1);
        }
    }
}

/// Exit the program with the error that loading or linking a module gave.
pub fn exit_with_unresolved_module(agent: &mut Agent, error: JsError, gc: GcScope) -> ! {
    eprintln!(
        "Unresolved: {}",
        error
            .value()
            .unbind()
            .string_repr(agent, gc)
            .to_string_lossy(agent)
    );
    std::process::exit(1);
}

/// Exit the program with parse errors.
pub fn exit_with_parse_errors(errors: Vec<OxcDiagnostic>, source_path: &str, source: &str) -> ! {
    assert!(!errors.is_empty());

    let handler = GraphicalReportHandler::new();
    let named_source = NamedSource::new(source_path, source);

    eprintln!("SyntaxError:");

    for error in errors {
        let error = error.with_source_code(named_source.clone());
        let mut report = String::new();
        handler.render_report(&mut report, error.as_ref()).unwrap();
        eprintln!("{report}");
    }

    std::process::exit(1);
}
