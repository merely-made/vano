// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [14.2 StatementList](https://tc39.es/ecma262/#sec-block)
//!
//! The value of a statement list is the value of its last statement that has
//! one: `4; let a = 1;` gives 4. Only the end of a script or of eval code
//! shows it, so all other code is compiled without keeping it.

use std::ops::ControlFlow;

use oxc_ast::ast::Statement;

use crate::engine::Instruction;

use super::{CompileContext, CompileEvaluation, StatementContinue, StatementResult};

/// Where evaluation continues after a statement that doesn't throw.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Continues<'s> {
    /// At the next statement.
    Next,
    /// After the statement with this label.
    AfterLabel(&'s str),
    /// After or in a loop or switch statement, or not in this code at all.
    Elsewhere,
}

/// Returns true if the completion value of the statement is not EMPTY.
///
/// This can be told from the source text alone, because every statement that
/// chooses between ways has a value in all of them: undefined, if nothing
/// else.
fn evaluates_to_value<'s>(statement: &'s Statement<'s>) -> (bool, Continues<'s>) {
    match statement {
        Statement::ExpressionStatement(_)
        | Statement::IfStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::WhileStatement(_)
        | Statement::ForStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::TryStatement(_)
        | Statement::WithStatement(_) => (true, Continues::Next),
        Statement::BlockStatement(block) => {
            let (last_value, continues) = last_value(&block.body);
            (last_value.is_some(), continues)
        }
        Statement::LabeledStatement(labelled) => {
            let (has_value, continues) = evaluates_to_value(&labelled.body);
            if continues == Continues::AfterLabel(labelled.label.name.as_str()) {
                (has_value, Continues::Next)
            } else {
                (has_value, continues)
            }
        }
        Statement::BreakStatement(statement) => (
            false,
            statement
                .label
                .as_ref()
                .map_or(Continues::Elsewhere, |label| {
                    Continues::AfterLabel(label.name.as_str())
                }),
        ),
        Statement::ContinueStatement(_)
        | Statement::ReturnStatement(_)
        | Statement::ThrowStatement(_) => (false, Continues::Elsewhere),
        _ => (false, Continues::Next),
    }
}

/// Returns the index of the last statement that gives the list its value.
fn last_value<'s>(statements: &'s [Statement<'s>]) -> (Option<usize>, Continues<'s>) {
    let mut last_value = None;
    for (index, statement) in statements.iter().enumerate() {
        let (has_value, continues) = evaluates_to_value(statement);
        if has_value {
            last_value = Some(index);
        }
        if continues != Continues::Next {
            return (last_value, continues);
        }
    }
    (last_value, Continues::Next)
}

/// Returns true if evaluating a statement without a value can change what is
/// in the result register.
fn changes_result(statement: &Statement) -> bool {
    !matches!(
        statement,
        Statement::EmptyStatement(_)
            | Statement::DebuggerStatement(_)
            | Statement::BreakStatement(_)
            | Statement::ContinueStatement(_)
    )
}

impl<'script, 'gc> CompileContext<'_, 'script, 'gc, '_> {
    /// Compile the statements of a script or of eval code. The result register
    /// has the completion value of the code in the end.
    pub(crate) fn compile_program(&mut self, statements: &'script [Statement<'script>]) {
        self.keep_statement_values();
        // Note: a directive is a statement with a value too.
        let directive = self.get_last_directive();
        if let Some(directive) = directive {
            self.add_instruction_with_constant(Instruction::StoreConstant, directive);
        }
        let _ = self.compile_statement_list_with_value(statements, directive.is_some());
    }

    /// Compile the statements of a list.
    pub(super) fn compile_statement_list(
        &mut self,
        statements: &'script [Statement<'script>],
    ) -> StatementResult<'gc> {
        if self.keeps_statement_values() {
            return self.compile_statement_list_with_value(statements, false);
        }
        let mut result = ControlFlow::Continue(StatementContinue::Empty);
        for statement in statements {
            result = statement.compile(self);
            if result.is_break() {
                break;
            }
        }
        result
    }

    /// Compile the statements of a list, so that the result register has the
    /// value of the list in the end and whenever a break or continue
    /// statement leaves it, and is empty when the list has no value.
    ///
    /// `has_value` tells that the result register has a value already, which
    /// belongs to the list.
    fn compile_statement_list_with_value(
        &mut self,
        statements: &'script [Statement<'script>],
        has_value: bool,
    ) -> StatementResult<'gc> {
        // The value of the list is final before the statement at this index.
        let value_is_final_at = match last_value(statements) {
            (Some(index), _) => Some(index + 1),
            (None, _) => has_value.then_some(0),
        };
        // Functions were created before the first statement.
        let mut has_leftover = statements
            .iter()
            .any(|statement| matches!(statement, Statement::FunctionDeclaration(_)));
        let mut kept = None;
        let mut result = ControlFlow::Continue(StatementContinue::Empty);
        for (index, statement) in statements.iter().enumerate() {
            let changes_result = changes_result(statement);
            if let Some(value_is_final_at) = value_is_final_at {
                if index >= value_is_final_at && changes_result && kept.is_none() {
                    kept = Some(self.keep_result());
                }
            } else {
                if has_leftover && !changes_result {
                    self.add_instruction(Instruction::Empty);
                    has_leftover = false;
                }
                has_leftover |= changes_result;
            }
            result = statement.compile(self);
            if result.is_break() {
                break;
            }
        }
        if let Some(kept) = kept {
            kept.restore(self);
        }
        if result.is_break() {
            return result;
        }
        if value_is_final_at.is_some() {
            return ControlFlow::Continue(StatementContinue::Value);
        }
        if has_leftover {
            self.add_instruction(Instruction::Empty);
        }
        ControlFlow::Continue(StatementContinue::Empty)
    }
}
