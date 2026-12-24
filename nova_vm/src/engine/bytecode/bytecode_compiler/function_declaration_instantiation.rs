// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::cell::Cell;

use ahash::{AHashMap, AHashSet};
use oxc_ast::ast::{BindingIdentifier, FormalParameters, Ident};
use oxc_ecmascript::{BoundNames, IsSimpleParameterList};

use crate::{
    ecmascript::{
        BUILTIN_STRING_MEMORY, BlockLevelFunction, Contains, ContainsExpression, ContainsSymbol,
        FunctionAstRef, LexicallyDeclaredNames, LexicallyScopedDeclaration,
        LexicallyScopedDeclarations, Value, VarDeclaredNames, VarScopedDeclaration,
        VarScopedDeclarations, block_level_functions, is_constant_declaration,
    },
    engine::{
        Instruction,
        bytecode::bytecode_compiler::{
            CompileContext, ValueOutput, compile_context::StackVariable, variable_escapes_scope,
        },
    },
};

use super::{CompileEvaluation, simple_array_pattern};

/// ### [10.2.11 FunctionDeclarationInstantiation ( func, argumentsList )](https://tc39.es/ecma262/#sec-functiondeclarationinstantiation)
///
/// The abstract operation FunctionDeclarationInstantiation takes arguments
/// func (an ECMAScript function object) and argumentsList (a List of
/// ECMAScript language values) and returns either a normal completion
/// containing unused or a throw completion. func is the function object for
/// which the execution context is being established.
///
/// > NOTE 1: When an execution context is established for evaluating an
/// > ECMAScript function a new Function Environment Record is created and
/// > bindings for each formal parameter are instantiated in that Environment
/// > Record. Each declaration in the function body is also instantiated. If
/// > the function's formal parameters do not include any default value
/// > initializers then the body declarations are instantiated in the same
/// > Environment Record as the parameters. If default value parameter
/// > initializers exist, a second Environment Record is created for the body
/// > declarations. Formal parameters and functions are initialized as part of
/// > FunctionDeclarationInstantiation. All other bindings are initialized
/// > during evaluation of the function body.
///
/// > NOTE 2: B.3.2 provides an extension to the above algorithm that is
/// > necessary for backwards compatibility with web browser implementations of
/// > ECMAScript that predate ECMAScript 2015.
pub(crate) fn instantiation<'s>(
    ctx: &mut CompileContext<'_, 's, '_, '_>,
    stack_variables: &mut Vec<StackVariable>,
    func: FunctionAstRef<'s>,
    strict: bool,
    is_lexical: bool,
) {
    // 1. Let calleeContext be the running execution context.
    // 2. Let code be func.[[ECMAScriptCode]].
    // NOTE: A ConciseBody that is an expression declares nothing.
    let body = func.function_body();
    // 3. Let strict be func.[[Strict]].
    // 4. Let formals be func.[[FormalParameters]].
    let formals = func.formal_parameters();

    // 8. Let hasParameterExpressions be ContainsExpression of formals.
    let has_parameter_expressions = formals.contains_expression();

    // 12. Let functionNames be a new empty List.
    // 13. Let functionsToInitialize be a new empty List.
    // NOTE: the keys of `functions` will be `functionNames`, its values will be
    // `functionsToInitialize`.
    let mut functions = AHashMap::new();
    if let Some(body) = body {
        body.var_scoped_declarations(&mut |d| {
            // a. If d is neither a VariableDeclaration nor a ForBinding nor a
            //    BindingIdentifier, then
            // i. Assert: d is either a FunctionDeclaration, a
            //    GeneratorDeclaration, an AsyncFunctionDeclaration, or an
            //    AsyncGeneratorDeclaration.
            let VarScopedDeclaration::Function(d) = d else {
                return;
            };
            // Skip function declarations with declare modifier - they are
            // TypeScript ambient declarations
            #[cfg(feature = "typescript")]
            if d.declare {
                return;
            }

            // ii. Let fn be the sole element of the BoundNames of d.
            let f_name = d.id.as_ref().unwrap().name;
            // iii. If functionNames does not contain fn, then
            //   1. Insert fn as the first element of functionNames.
            //   2. NOTE: If there are multiple function declarations for the
            //      same name, the last declaration is used.
            //   3. Insert d as the first element of functionsToInitialize.
            functions.insert(f_name, d);
        });
    }

    // 15. Let argumentsObjectNeeded be true.
    let mut arguments_object_needed = true;
    // 16. If func.[[ThisMode]] is lexical, then
    if arguments_object_needed && is_lexical {
        // a. NOTE: Arrow functions never have an arguments object.
        // b. Set argumentsObjectNeeded to false.
        arguments_object_needed = false;
    } else if arguments_object_needed {
        // 17. Else if parameterNames contains "arguments", then
        formals.bound_names(&mut |name| {
            // a. Set argumentsObjectNeeded to false.
            if arguments_object_needed && name.name == "arguments" {
                arguments_object_needed = false;
            }
        });
    }
    // 18. Else if hasParameterExpressions is false, then
    if arguments_object_needed && !has_parameter_expressions {
        // a. If functionNames contains "arguments" or
        if functions.contains_key(&Ident::from("arguments")) {
            // i. Set argumentsObjectNeeded to false.
            arguments_object_needed = false;
        } else {
            // lexicalNames contains "arguments", then
            if let Some(body) = body {
                body.lexically_declared_names(&mut |binding| {
                    if binding.name == "arguments" {
                        // i. Set argumentsObjectNeeded to false.
                        arguments_object_needed = false;
                    }
                });
            }
        }
    }

    // Note: after the easy checks we check a for optimisation. If the scope is not
    // poisoned and the function contains no arguments references, then it's
    // impossible for users to detect the arguments object being missing.
    if arguments_object_needed {
        arguments_object_needed = ctx.scope_contains_direct_eval(func.scope_id())
            || Contains::contains(&func, ContainsSymbol::Arguments);
    }

    // Note: section B.3.2 gives functions in blocks a var binding too. This has
    // to be known before any variable is created, because it decides where
    // variables of the same name live.
    let mut block_level_functions = if cfg!(feature = "annex-b-language") && !strict {
        body.map_or_else(Vec::new, |body| block_level_functions(&body.statements))
    } else {
        vec![]
    };
    if !block_level_functions.is_empty() {
        let mut parameter_names = AHashSet::with_capacity(formals.parameters_count());
        formals.bound_names(&mut |identifier| {
            parameter_names.insert(identifier.name);
        });
        // OPTIMISATION: Without a use of the function outside of its block it's
        // impossible to detect the var binding being missing.
        block_level_functions.retain(|f| !is_only_used_in_block(ctx, f));
        for f in &mut block_level_functions {
            // 29.a.i.2. If [...] and paramNames does not contain funcName, then
            f.can_be_var &= !parameter_names.contains(&f.name);
        }
        ctx.set_block_level_functions(block_level_functions.iter().copied());
    }

    // 5. Let parameterNames be the BoundNames of formals.
    // 6. If parameterNames has any duplicate entries, let hasDuplicates be
    //    true. Otherwise, let hasDuplicates be false.
    let mut parameter_names = AHashSet::with_capacity(formals.parameters_count());
    let mut env_parameters = Vec::with_capacity(formals.parameters_count());
    let mut stack_parameters = Vec::with_capacity(if arguments_object_needed {
        0
    } else {
        formals.parameters_count()
    });
    let mut has_duplicates = false;
    formals.bound_names(&mut |identifier| {
        let added = parameter_names.insert(identifier.name);
        if added {
            if arguments_object_needed || variable_escapes_scope(ctx, identifier) {
                env_parameters.push(identifier.name);
            } else {
                stack_parameters.push(identifier.symbol_id());
            }
        } else {
            has_duplicates = true;
        }
    });

    // 19. If strict is true or hasParameterExpressions is false, then
    //   a. NOTE: Only a single Environment Record is needed for the parameters,
    //      since calls to eval in strict mode code cannot create new bindings
    //      which are visible outside of the eval.
    //   b. Let env be the LexicalEnvironment of calleeContext.
    // 20. Else,
    //   a. NOTE: A separate Environment Record is needed to ensure that
    //      bindings created by direct eval calls in the formal parameter list
    //      are outside the environment where parameters are declared.
    //   b. Let calleeEnv be the LexicalEnvironment of calleeContext.
    //   c. Let env be NewDeclarativeEnvironment(calleeEnv).
    //   d. Assert: The VariableEnvironment of calleeContext and calleeEnv are
    //      the same Environment Record.
    //   e. Set the LexicalEnvironment of calleeContext to env.
    if !strict && has_parameter_expressions {
        // Note: these are not lexical scopes per-se, just something we "start
        // with". Thus, we do not use ctx.enter_lexical_scope().
        ctx.add_instruction(Instruction::EnterDeclarativeEnvironment);
    }

    // 21. For each String paramName of parameterNames, do
    for param_name in &stack_parameters {
        stack_variables.push(ctx.push_stack_variable(*param_name, false));
    }
    for param_name in &env_parameters {
        // a. Let alreadyDeclared be ! env.HasBinding(paramName).
        // b. NOTE: Early errors ensure that duplicate parameter names can only
        //    occur in non-strict functions that do not have parameter default
        //    values or rest parameters.
        // c. If alreadyDeclared is false, then
        // NOTE: Addition into `stack_parameters` or `env_parameters` is
        // guarded by AHashSet::insert returning `true`, so `alreadyDeclared` is
        // always false.

        // i. Perform ! env.CreateMutableBinding(paramName, false).
        let param_name = ctx.create_string(param_name);
        ctx.add_instruction_with_identifier(
            Instruction::CreateMutableBinding,
            param_name.to_property_key(),
        );
        // ii. If hasDuplicates is true, then
        if has_duplicates {
            // 1. Perform ! env.InitializeBinding(paramName, undefined).
            ctx.add_instruction_with_identifier(
                Instruction::ResolveBinding,
                param_name.to_property_key(),
            );
            ctx.add_instruction_with_constant(Instruction::StoreConstant, Value::Undefined);
            ctx.add_instruction(Instruction::InitializeReferencedBinding);
        }
    }

    // 22. If argumentsObjectNeeded is true, then
    if arguments_object_needed {
        // a. If strict is true or simpleParameterList is false, then
        if strict || !formals.is_simple_parameter_list() {
            // i. Let ao be CreateUnmappedArgumentsObject(argumentsList).
            ctx.add_instruction(Instruction::CreateUnmappedArgumentsObject);
        } else {
            // b. Else,
            // i. NOTE: A mapped argument object is only provided for
            //    non-strict functions that don't have a rest parameter, any
            //    parameter default value initializers, or any destructured
            //    parameters.
            // ii. Let ao be CreateMappedArgumentsObject(func, formals,
            //     argumentsList, env).
            create_mapped_arguments_object(ctx, formals);
        }

        // c. If strict is true, then
        if strict {
            // i. Perform ! env.CreateImmutableBinding("arguments", false).
            // ii. NOTE: In strict mode code early errors prevent attempting to
            //     assign to this binding, so its mutability is not observable.
            ctx.add_instruction_with_identifier(
                Instruction::CreateImmutableBinding,
                BUILTIN_STRING_MEMORY.arguments.to_property_key(),
            );
        } else {
            // d. Else,
            //   i. Perform ! env.CreateMutableBinding("arguments", false).
            ctx.add_instruction_with_identifier(
                Instruction::CreateMutableBinding,
                BUILTIN_STRING_MEMORY.arguments.to_property_key(),
            );
        }

        // e. Perform ! env.InitializeBinding("arguments", ao).
        ctx.add_instruction_with_identifier(
            Instruction::ResolveBinding,
            BUILTIN_STRING_MEMORY.arguments.to_property_key(),
        );
        ctx.add_instruction(Instruction::InitializeReferencedBinding);

        // f. Let parameterBindings be the list-concatenation of parameterNames
        //    and « "arguments" ».
        // NOTE: reusing `parameter_names` for `parameterBindings`.
        parameter_names.insert("arguments".into());
    }

    // 24. Let iteratorRecord be CreateListIteratorRecord(argumentsList).
    // 25. If hasDuplicates is true, then
    //   a. Perform ? IteratorBindingInitialization of formals with arguments
    //      iteratorRecord and undefined.
    // 26. Else,
    //   a. Perform ? IteratorBindingInitialization of formals with arguments
    //      iteratorRecord and env.
    if formals.has_parameter() {
        if has_parameter_expressions {
            // Note: ignore errors here for safety.
            let lexical_binding_state = ctx.lexical_binding_state;
            ctx.lexical_binding_state = !has_duplicates;
            let _ = formals.compile(ctx);
            ctx.lexical_binding_state = lexical_binding_state;
        } else {
            simple_array_pattern(
                ctx,
                formals.items.iter().map(|param| Some(&param.pattern)),
                formals.rest.as_ref().map(|r| &r.rest),
                formals.items.len(),
                !has_duplicates,
            );
        }
    }
    // Remove the arguments iterator from the iterator stack.
    ctx.add_instruction(Instruction::IteratorPop);

    // 27. If hasParameterExpressions is false, then
    if !has_parameter_expressions {
        // a. NOTE: Only a single Environment Record is needed for the
        //    parameters and top-level vars.
        // b. Let instantiatedVarNames be a copy of the List parameterBindings.
        let mut instantiated_var_names = parameter_names.clone();
        // c. For each element n of varNames, do
        if let Some(body) = body {
            body.var_declared_names(&mut |d| {
                let n = d.name;
                // i. If instantiatedVarNames does not contain n, then
                if !instantiated_var_names.insert(n) {
                    return;
                }
                // 1. Append n to instantiatedVarNames.
                let n_string = ctx.create_string(&n);
                if variable_escapes_scope(ctx, d) {
                    // 2. Perform ! env.CreateMutableBinding(n, false).
                    ctx.add_instruction_with_identifier(
                        Instruction::CreateMutableBinding,
                        n_string.to_property_key(),
                    );
                    // 3. Perform ! env.InitializeBinding(n, undefined).
                    ctx.add_instruction_with_identifier(
                        Instruction::ResolveBinding,
                        n_string.to_property_key(),
                    );
                    ctx.add_instruction_with_constant(Instruction::StoreConstant, Value::Undefined);
                    ctx.add_instruction(Instruction::InitializeReferencedBinding);
                } else {
                    stack_variables.push(ctx.push_stack_variable(d.symbol_id(), false));
                }
            });
        }

        // 29.a.i.2. (B.3.2)
        for f in &block_level_functions {
            // b. If instantiatedVariableNames does not contain funcName and
            //    funcName is not "arguments", then
            // iii. Append funcName to instantiatedVariableNames.
            if !needs_var_binding(f) || !instantiated_var_names.insert(f.name) {
                continue;
            }
            let func_name = ctx.create_string(&f.name);
            // i. Perform ! variableEnv.CreateMutableBinding(funcName, false).
            ctx.add_instruction_with_identifier(
                Instruction::CreateMutableBinding,
                func_name.to_property_key(),
            );
            // ii. Perform ! variableEnv.InitializeBinding(funcName, undefined).
            ctx.add_instruction_with_identifier(
                Instruction::ResolveBinding,
                func_name.to_property_key(),
            );
            ctx.add_instruction_with_constant(Instruction::StoreConstant, Value::Undefined);
            ctx.add_instruction(Instruction::InitializeReferencedBinding);
        }

        // d. Let varEnv be env.
        // 30. If strict is false, then
        //   a. Let lexEnv be NewDeclarativeEnvironment(varEnv).
        // 31. Else,
        //   a. Let lexEnv be varEnv.
        // 32. Set the LexicalEnvironment of calleeContext to lexEnv.
        if !strict {
            // Note: these are not lexical scopes per-se, just something we
            // "start with". Thus, we do not use ctx.enter_lexical_scope().
            ctx.add_instruction(Instruction::EnterDeclarativeEnvironment);
        }
    } else {
        // 28. Else,
        // a. NOTE: A separate Environment Record is needed to ensure that
        //    closures created by expressions in the formal parameter list do
        //    not have visibility of declarations in the function body.
        // b. Let varEnv be NewDeclarativeEnvironment(env).
        // c. Set the VariableEnvironment of calleeContext to varEnv.
        // NOTE: Since this step operates on a variable environment, rather than
        // the usual lexical environments, we implement this by pushing all
        // variable names and values into the stack, and then having a single
        // instruction that initializes all of them and sets the right
        // environment in one go.

        // d. Let instantiatedVarNames be a new empty List.
        let mut instantiated_var_names = AHashSet::new();
        // e. For each element n of varNames, do
        if let Some(body) = body {
            body.var_declared_names(&mut |d| {
                let n = d.name;
                // i. If instantiatedVarNames does not contain n, then
                if !instantiated_var_names.insert(n) {
                    return;
                }
                // 1. Append n to instantiatedVarNames.
                // 3. If parameterBindings does not contain n, or if functionNames
                //    contains n, then
                let n_string = ctx.create_string(&n);
                if !parameter_names.contains(&n) || functions.contains_key(&n) {
                    // a. Let initialValue be undefined.
                    ctx.add_instruction_with_constant(Instruction::LoadConstant, Value::Undefined);
                } else {
                    // 4. Else,
                    // a. Let initialValue be ! env.GetBindingValue(n, false).
                    ctx.add_instruction_with_identifier(
                        Instruction::ResolveBinding,
                        n_string.to_property_key(),
                    );
                    ctx.add_instruction(Instruction::GetValue);
                    ctx.add_instruction(Instruction::Load);
                }

                // 2. Perform ! varEnv.CreateMutableBinding(n, false).
                // 5. Perform ! varEnv.InitializeBinding(n, initialValue).
                // 6. NOTE: A var with the same name as a formal parameter
                //    initially has the same value as the corresponding initialized
                //    parameter.
                ctx.add_instruction_with_constant(Instruction::LoadConstant, n_string);
            });
        }

        // 29.a.i.2. (B.3.2)
        for f in &block_level_functions {
            // b. If instantiatedVariableNames does not contain funcName and
            //    funcName is not "arguments", then
            // iii. Append funcName to instantiatedVariableNames.
            if !needs_var_binding(f) || !instantiated_var_names.insert(f.name) {
                continue;
            }
            // i. Perform ! variableEnv.CreateMutableBinding(funcName, false).
            // ii. Perform ! variableEnv.InitializeBinding(funcName, undefined).
            let func_name = ctx.create_string(&f.name);
            ctx.add_instruction_with_constant(Instruction::LoadConstant, Value::Undefined);
            ctx.add_instruction_with_constant(Instruction::LoadConstant, func_name);
        }

        // 30. If strict is false, then
        //   a. Let lexEnv be NewDeclarativeEnvironment(varEnv).
        //   b. NOTE: Non-strict functions use a separate Environment Record
        //      for top-level lexical declarations so that a direct eval can
        //      determine whether any var scoped declarations introduced by the
        //      eval code conflict with pre-existing top-level lexically scoped
        //      declarations. This is not needed for strict functions because a
        //      strict direct eval always places all declarations into a new
        //      Environment Record.
        // 31. Else,
        //   a. Let lexEnv be varEnv.
        // 32. Set the LexicalEnvironment of calleeContext to lexEnv.
        ctx.add_instruction_with_immediate_and_immediate(
            Instruction::InitializeVariableEnvironment,
            instantiated_var_names.len(),
            strict.into(),
        );
    }

    // 33. Let lexDeclarations be the LexicallyScopedDeclarations of code.
    // 34. For each element d of lexDeclarations, do
    {
        let is_constant = Cell::new(false);
        let cb = &mut |identifier: &BindingIdentifier<'s>| {
            if variable_escapes_scope(ctx, identifier) {
                let dn = ctx.create_string(&identifier.name);
                ctx.add_instruction_with_identifier(
                    // i. If IsConstantDeclaration of d is true, then
                    if is_constant.get() {
                        // 1. Perform ! lexEnv.CreateImmutableBinding(dn, true).
                        Instruction::CreateImmutableBinding
                    } else {
                        // ii. Else,
                        // 1. Perform ! lexEnv.CreateMutableBinding(dn, false).
                        Instruction::CreateMutableBinding
                    },
                    dn.to_property_key(),
                );
            } else {
                stack_variables.push(ctx.push_stack_variable(identifier.symbol_id(), false));
            }
        };
        let mut create_default_export = false;
        if let Some(body) = body {
            body.lexically_scoped_declarations(&mut |d| {
                // a. NOTE: A lexically declared name cannot be the same as a
                //    function/generator declaration, formal parameter, or a var name.
                //    Lexically declared names are only instantiated here but not
                //    initialized.
                // b. For each element dn of the BoundNames of d, do
                match d {
                    LexicallyScopedDeclaration::Variable(decl, kind) => {
                        is_constant.set(is_constant_declaration(kind));
                        decl.id.bound_names(cb);
                        is_constant.set(false);
                    }
                    LexicallyScopedDeclaration::Function(decl) => {
                        // Skip function declarations with declare modifier - they are TypeScript ambient declarations
                        #[cfg(feature = "typescript")]
                        if decl.declare {
                            return;
                        }

                        decl.bound_names(cb);
                    }
                    LexicallyScopedDeclaration::Class(decl) => {
                        decl.bound_names(cb);
                    }
                    LexicallyScopedDeclaration::DefaultExport => {
                        create_default_export = true;
                    }
                    #[cfg(feature = "typescript")]
                    LexicallyScopedDeclaration::TSEnum(decl) => {
                        decl.id.bound_names(cb);
                    }
                }
            });
        }
        if create_default_export {
            let dn = BUILTIN_STRING_MEMORY._default_;
            ctx.add_instruction_with_identifier(
                Instruction::CreateMutableBinding,
                dn.to_property_key(),
            );
        }
    }

    // 36. For each Parse Node f of functionsToInitialize, do
    for f in functions.values() {
        // b. Let fo be InstantiateFunctionObject of f with arguments lexEnv
        //    and privateEnv.
        f.compile(ctx);
        // a. Let fn be the sole element of the BoundNames of f.
        // c. Perform ! varEnv.SetMutableBinding(fn, fo, false).
        // TODO: This compilation is incorrect if !strict, when varEnv != lexEnv.
        let f = f.id.as_ref().unwrap().compile(ctx);
        f.put_value(ctx, ValueOutput::Value).unwrap();
    }
}

/// Performs CreateMappedArgumentsObject, which stores the arguments object as
/// the result.
fn create_mapped_arguments_object(ctx: &mut CompileContext, formals: &FormalParameters) {
    // 12. Let parameterNames be the BoundNames of formals.
    let mut parameter_names = Vec::with_capacity(formals.parameters_count());
    formals.bound_names(&mut |identifier| parameter_names.push(identifier.name));
    // 17. Let mappedNames be a new empty List.
    let mut mapped_names = AHashSet::with_capacity(parameter_names.len());
    // 18. Set index to numberOfParameters - 1.
    // 19. Repeat, while index ≥ 0,
    for name in parameter_names.iter().rev() {
        // a. Let name be parameterNames[index].
        // b. If mappedNames does not contain name, then
        // i. Append name to mappedNames.
        let name = if mapped_names.insert(*name) {
            ctx.create_string(name).into()
        } else {
            Value::Undefined
        };
        ctx.add_instruction_with_constant(Instruction::LoadConstant, name);
        // c. Set index to index - 1.
    }
    ctx.add_instruction_with_immediate(
        Instruction::CreateMappedArgumentsObject,
        parameter_names.len(),
    );
}

/// Returns true if the function also gets a var binding, and the function that
/// declares it does not have a binding of that name on its own.
fn needs_var_binding(f: &BlockLevelFunction) -> bool {
    f.can_be_var && f.name != "arguments"
}

/// Returns true if every use of a function in a block is in that block.
///
/// The parser moves the symbol of such a function to the scope that would hold
/// the var binding, unless that scope already has a binding of the same name.
fn is_only_used_in_block(ctx: &CompileContext, f: &BlockLevelFunction) -> bool {
    if f.is_if_branch {
        // There is no block around the function in the source text.
        return false;
    }
    let agent = ctx.get_agent();
    let sc = ctx.get_source_code();
    let scoping = sc.get_scoping(agent);
    let nodes = sc.get_nodes(agent);
    let symbol = f.function.id.as_ref().unwrap().symbol_id();
    let block_scope = nodes
        .get_node(scoping.symbol_declaration(symbol))
        .scope_id();
    let var_scope = scoping.symbol_scope_id(symbol);
    if block_scope == var_scope
        || !scoping.symbol_redeclarations(symbol).is_empty()
        || scoping.scope_flags(var_scope).contains_direct_eval()
    {
        return false;
    }
    let is_shadowed = scoping
        .scope_ancestors(block_scope)
        .take_while(|scope| *scope != var_scope)
        .any(|scope| scoping.scope_has_binding(scope, f.name));
    if is_shadowed {
        // The parser resolves uses in the block to a binding around it.
        return false;
    }
    scoping.get_resolved_references(symbol).all(|reference| {
        scoping
            .scope_ancestors(nodes.get_node(reference.node_id()).scope_id())
            .take_while(|scope| *scope != var_scope)
            .any(|scope| scope == block_scope)
    })
}
