// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ### [B.3.2 Block-Level Function Declarations Web Legacy Compatibility Semantics](https://tc39.es/ecma262/#sec-block-level-function-declarations-web-legacy-compatibility-semantics)
//!
//! A function that sloppy mode code declares in a block is a lexical binding of
//! the block. For compatibility with web pages that predate ECMAScript 2015 it
//! also gets a var binding, which receives the function when its declaration is
//! evaluated.

use core::cell::OnceCell;

use ahash::AHashSet;
use oxc_ast::ast::{
    BindingPattern, ForStatementInit, ForStatementLeft, Function, Statement, SwitchCase,
    VariableDeclaration,
};
use oxc_ecmascript::BoundNames;
use oxc_span::Ident;

/// A FunctionDeclaration that is directly contained in the StatementList of a
/// Block, CaseClause, or DefaultClause, or that is a branch of an IfStatement.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BlockLevelFunction<'a> {
    pub(crate) function: &'a Function<'a>,
    /// Name of the function.
    pub(crate) name: Ident<'a>,
    /// True if replacing the declaration with a VariableStatement that has the
    /// name as a BindingIdentifier would not produce any Early Errors.
    pub(crate) can_be_var: bool,
    /// True if the declaration is a branch of an IfStatement. B.3.3 processes
    /// it as if it was the only item of a Block, but there is no Block in the
    /// source text.
    pub(crate) is_if_branch: bool,
}

/// Collects the functions that blocks of a script, an eval or a function body
/// declare. Functions inside of other functions are not included.
///
/// Generators and async functions are not FunctionDeclarations, and stay in
/// their block.
pub(crate) fn block_level_functions<'a>(
    statements: &'a [Statement<'a>],
) -> Vec<BlockLevelFunction<'a>> {
    let mut collector = Collector { functions: vec![] };
    let top_level = Enclosing::new(Names::TopLevel(statements), None);
    for statement in statements {
        collector.visit_statement(statement, &top_level);
    }
    collector.functions
}

/// Source text whose lexical declarations a var declaration further in would
/// conflict with.
#[derive(Clone, Copy)]
enum Names<'a> {
    /// StatementList of a script or a function body.
    TopLevel(&'a [Statement<'a>]),
    /// StatementList of a Block.
    Block(&'a [Statement<'a>]),
    CaseBlock(&'a [SwitchCase<'a>]),
    /// Declaration in the head of a for statement.
    ForDeclaration(&'a VariableDeclaration<'a>),
    CatchParameter(&'a BindingPattern<'a>),
}

impl<'a> Names<'a> {
    fn collect(self) -> AHashSet<Ident<'a>> {
        let mut names = AHashSet::new();
        match self {
            Self::TopLevel(statements) => {
                for statement in statements {
                    collect_lexical_names(statement, true, &mut names);
                }
            }
            Self::Block(statements) => {
                for statement in statements {
                    collect_lexical_names(statement, false, &mut names);
                }
            }
            Self::CaseBlock(cases) => {
                for statement in cases.iter().flat_map(|case| &case.consequent) {
                    collect_lexical_names(statement, false, &mut names);
                }
            }
            Self::ForDeclaration(declaration) => collect_bound_names(declaration, &mut names),
            // NOTE: B.3.4 allows a var declaration to use the name of a
            // CatchParameter that is a BindingIdentifier.
            Self::CatchParameter(BindingPattern::BindingIdentifier(_)) => {}
            Self::CatchParameter(pattern) => collect_bound_names(pattern, &mut names),
        }
        names
    }
}

fn collect_bound_names<'a>(node: &impl BoundNames<'a>, names: &mut AHashSet<Ident<'a>>) {
    node.bound_names(&mut |identifier| {
        names.insert(identifier.name);
    });
}

/// Collects the LexicallyDeclaredNames of a StatementListItem, or its
/// TopLevelLexicallyDeclaredNames.
fn collect_lexical_names<'a>(
    statement: &'a Statement<'a>,
    is_top_level: bool,
    names: &mut AHashSet<Ident<'a>>,
) {
    match statement {
        Statement::VariableDeclaration(declaration) if declaration.kind.is_lexical() => {
            collect_bound_names(&**declaration, names);
        }
        Statement::ClassDeclaration(class) => collect_bound_names(&**class, names),
        // NOTE: At the top level of a function, or script, function
        // declarations are treated like var declarations rather than like
        // lexical declarations.
        Statement::FunctionDeclaration(function) if !is_top_level => {
            collect_bound_names(&**function, names);
        }
        Statement::LabeledStatement(statement) => {
            collect_lexical_names(&statement.body, is_top_level, names);
        }
        _ => {}
    }
}

struct Enclosing<'a, 'b> {
    names: Names<'a>,
    /// The names, once something asked for them.
    collected: OnceCell<AHashSet<Ident<'a>>>,
    outer: Option<&'b Enclosing<'a, 'b>>,
}

impl<'a, 'b> Enclosing<'a, 'b> {
    fn new(names: Names<'a>, outer: Option<&'b Enclosing<'a, 'b>>) -> Self {
        Self {
            names,
            collected: OnceCell::new(),
            outer,
        }
    }

    fn can_be_var(&self, name: Ident<'a>) -> bool {
        let names = self.collected.get_or_init(|| self.names.collect());
        !names.contains(&name) && self.outer.is_none_or(|outer| outer.can_be_var(name))
    }
}

struct Collector<'a> {
    functions: Vec<BlockLevelFunction<'a>>,
}

impl<'a> Collector<'a> {
    /// Visits the StatementList of a Block.
    fn visit_block(&mut self, statements: &'a [Statement<'a>], outer: &Enclosing<'a, '_>) {
        let block = Enclosing::new(Names::Block(statements), Some(outer));
        self.visit_list(statements, &block, outer);
    }

    fn visit_list(
        &mut self,
        statements: &'a [Statement<'a>],
        block: &Enclosing<'a, '_>,
        outer: &Enclosing<'a, '_>,
    ) {
        for statement in statements {
            if let Some(function) = as_function_declaration(statement) {
                // NOTE: Only what is around the block matters. A block can
                // declare a function more than once, and then no declaration
                // stands in the way of the others.
                self.push(function, outer, false);
            } else {
                self.visit_statement(statement, block);
            }
        }
    }

    fn visit_if_branch(&mut self, statement: &'a Statement<'a>, enclosing: &Enclosing<'a, '_>) {
        if let Some(function) = as_function_declaration(statement) {
            self.push(function, enclosing, true);
        } else {
            self.visit_statement(statement, enclosing);
        }
    }

    fn push(&mut self, function: &'a Function<'a>, outer: &Enclosing<'a, '_>, is_if_branch: bool) {
        let Some(id) = &function.id else {
            return;
        };
        self.functions.push(BlockLevelFunction {
            function,
            name: id.name,
            can_be_var: outer.can_be_var(id.name),
            is_if_branch,
        });
    }

    fn visit_statement(&mut self, statement: &'a Statement<'a>, enclosing: &Enclosing<'a, '_>) {
        match statement {
            Statement::BlockStatement(st) => {
                self.visit_block(&st.body, enclosing);
            }
            Statement::IfStatement(st) => {
                self.visit_if_branch(&st.consequent, enclosing);
                if let Some(alternate) = &st.alternate {
                    self.visit_if_branch(alternate, enclosing);
                }
            }
            Statement::DoWhileStatement(st) => self.visit_statement(&st.body, enclosing),
            Statement::WhileStatement(st) => self.visit_statement(&st.body, enclosing),
            Statement::WithStatement(st) => self.visit_statement(&st.body, enclosing),
            Statement::LabeledStatement(st) => self.visit_statement(&st.body, enclosing),
            Statement::ForStatement(st) => {
                let declaration = match &st.init {
                    Some(ForStatementInit::VariableDeclaration(declaration)) => {
                        Some(&**declaration)
                    }
                    _ => None,
                };
                self.visit_for_body(&st.body, declaration, enclosing);
            }
            Statement::ForInStatement(st) => {
                self.visit_for_body(&st.body, for_declaration(&st.left), enclosing);
            }
            Statement::ForOfStatement(st) => {
                self.visit_for_body(&st.body, for_declaration(&st.left), enclosing);
            }
            Statement::SwitchStatement(st) => {
                let block = Enclosing::new(Names::CaseBlock(&st.cases), Some(enclosing));
                for case in &st.cases {
                    self.visit_list(&case.consequent, &block, enclosing);
                }
            }
            Statement::TryStatement(st) => {
                self.visit_block(&st.block.body, enclosing);
                if let Some(handler) = &st.handler {
                    if let Some(parameter) = &handler.param {
                        let names = Names::CatchParameter(&parameter.pattern);
                        let enclosing = Enclosing::new(names, Some(enclosing));
                        self.visit_block(&handler.body.body, &enclosing);
                    } else {
                        self.visit_block(&handler.body.body, enclosing);
                    }
                }
                if let Some(finalizer) = &st.finalizer {
                    self.visit_block(&finalizer.body, enclosing);
                }
            }
            _ => {}
        }
    }

    fn visit_for_body(
        &mut self,
        body: &'a Statement<'a>,
        declaration: Option<&'a VariableDeclaration<'a>>,
        enclosing: &Enclosing<'a, '_>,
    ) {
        match declaration.filter(|declaration| declaration.kind.is_lexical()) {
            Some(declaration) => {
                let names = Names::ForDeclaration(declaration);
                self.visit_statement(body, &Enclosing::new(names, Some(enclosing)));
            }
            None => self.visit_statement(body, enclosing),
        }
    }
}

fn for_declaration<'a>(left: &'a ForStatementLeft<'a>) -> Option<&'a VariableDeclaration<'a>> {
    match left {
        ForStatementLeft::VariableDeclaration(declaration) => Some(declaration),
        _ => None,
    }
}

/// Returns the function if the statement is a FunctionDeclaration, or a
/// LabelledStatement of one.
fn as_function_declaration<'a>(mut statement: &'a Statement<'a>) -> Option<&'a Function<'a>> {
    while let Statement::LabeledStatement(labelled) = statement {
        statement = &labelled.body;
    }
    match statement {
        Statement::FunctionDeclaration(function)
            if !function.generator && !function.r#async && !function.declare =>
        {
            Some(function)
        }
        _ => None,
    }
}
