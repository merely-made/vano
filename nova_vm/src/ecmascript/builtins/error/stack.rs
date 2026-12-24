// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::fmt::Write;

use super::Error;
use crate::{
    ecmascript::{Agent, BUILTIN_STRING_MEMORY, ExceptionType, Function, String},
    heap::{ArenaAccess, CompactionLists, HeapMarkAndSweep, WorkQueues},
};

/// Calls recorded in an Error object's stack trace unless the host chooses
/// another limit with [`AgentOptions::stack_trace_limit`].
///
/// [`AgentOptions::stack_trace_limit`]: crate::ecmascript::AgentOptions::stack_trace_limit
const DEFAULT_STACK_TRACE_LIMIT: usize = 10;

/// One call in an Error object's stack trace.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ErrorStackFrame<'a> {
    /// A call to a function, by the name it was created with.
    Function(String<'a>),
    /// Script, module, or eval code outside of any function.
    TopLevel,
}

impl HeapMarkAndSweep for ErrorStackFrame<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::Function(name) => name.mark_values(queues),
            Self::TopLevel => {}
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::Function(name) => name.sweep_values(compactions),
            Self::TopLevel => {}
        }
    }
}

/// The calls that were active when an Error object was created, innermost
/// first.
///
/// Only names are kept, so an Error does not keep the functions that were
/// running, or anything they closed over, alive. The trace is made into a
/// string when script reads it.
#[derive(Debug, Clone, Default)]
pub(crate) struct ErrorStack<'a>(Box<[ErrorStackFrame<'a>]>);

impl ErrorStack<'static> {
    /// Capture the calls that are active now.
    pub(crate) fn capture(agent: &Agent) -> Self {
        Self::capture_skipping(agent, 0)
    }

    /// Capture the calls that are active now, except the constructor function
    /// that is creating the Error.
    pub(crate) fn capture_from_constructor(agent: &Agent) -> Self {
        Self::capture_skipping(agent, 1)
    }

    fn capture_skipping(agent: &Agent, skip: usize) -> Self {
        let limit = agent
            .options
            .stack_trace_limit
            .unwrap_or(DEFAULT_STACK_TRACE_LIMIT);
        Self(
            agent
                .execution_contexts()
                .rev()
                .skip(skip)
                .filter_map(|context| match context.function {
                    Some(function) => {
                        Some(ErrorStackFrame::Function(initial_name(agent, function)))
                    }
                    // A context with neither a function nor code is the host's.
                    None => context
                        .ecmascript_code
                        .is_some()
                        .then_some(ErrorStackFrame::TopLevel),
                })
                .take(limit)
                .collect(),
        )
    }
}

impl ErrorStack<'_> {
    /// Memory this stack holds outside of the Error's own heap data.
    pub(crate) fn allocated_size(&self) -> usize {
        core::mem::size_of_val::<[ErrorStackFrame]>(&self.0)
    }
}

impl HeapMarkAndSweep for ErrorStack<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        self.0.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        self.0.sweep_values(compactions);
    }
}

fn initial_name(agent: &Agent, function: Function<'static>) -> String<'static> {
    use crate::ecmascript::FunctionInternalProperties;
    match function {
        Function::BoundFunction(f) => *f.get_name(agent),
        Function::BuiltinFunction(f) => *f.get_name(agent),
        Function::ECMAScriptFunction(f) => *f.get_name(agent),
        Function::BuiltinConstructorFunction(f) => *f.get_name(agent),
        Function::BuiltinPromiseResolvingFunction(f) => *f.get_name(agent),
        Function::BuiltinPromiseFinallyFunction(f) => *f.get_name(agent),
        Function::BuiltinProxyRevokerFunction(f) => *f.get_name(agent),
        // Note: a Proxy never runs itself, it calls its trap or its target.
        Function::Proxy(_) => String::EMPTY_STRING,
    }
}

impl Error<'_> {
    /// The implementation-defined string of [`get Error.prototype.stack`]: the
    /// Error's kind and the message it was created with, followed by one line
    /// for each call that was active at that point.
    ///
    /// [`get Error.prototype.stack`]: https://tc39.es/proposal-error-stack-accessor/
    pub(crate) fn stack_string(self, agent: &Agent) -> std::string::String {
        let data = self.get(agent);
        let mut result = kind_name(data.kind).to_string_lossy_(agent).into_owned();
        if let Some(message) = &data.message
            && !message.is_empty_string()
        {
            let _ = write!(result, ": {}", message.to_string_lossy_(agent));
        }
        for frame in &data.stack.0 {
            result.push_str("\n    at ");
            match frame {
                ErrorStackFrame::Function(name) if name.is_empty_string() => {
                    result.push_str("<anonymous>");
                }
                ErrorStackFrame::Function(name) => {
                    result.push_str(&name.to_string_lossy_(agent));
                }
                ErrorStackFrame::TopLevel => result.push_str("<main>"),
            }
        }
        result
    }
}

fn kind_name(kind: ExceptionType) -> String<'static> {
    match kind {
        ExceptionType::Error => BUILTIN_STRING_MEMORY.Error,
        ExceptionType::AggregateError => BUILTIN_STRING_MEMORY.AggregateError,
        ExceptionType::EvalError => BUILTIN_STRING_MEMORY.EvalError,
        ExceptionType::RangeError => BUILTIN_STRING_MEMORY.RangeError,
        ExceptionType::ReferenceError => BUILTIN_STRING_MEMORY.ReferenceError,
        ExceptionType::SyntaxError => BUILTIN_STRING_MEMORY.SyntaxError,
        ExceptionType::TypeError => BUILTIN_STRING_MEMORY.TypeError,
        ExceptionType::UriError => BUILTIN_STRING_MEMORY.URIError,
        ExceptionType::SuppressedError => BUILTIN_STRING_MEMORY.SuppressedError,
    }
}
