// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! SourceCode is a Nova-engine specific concept to capture and keep any
//! `eval(source)` source strings alive after the eval call for the case where
//! that the eval call defines functions. Those functions will refer to the
//! SourceCode for their function source text.

use core::fmt::Debug;
use std::sync::Arc;

use ahash::AHashMap;
use oxc_allocator::Allocator;
use oxc_ast::{AstBuilder, AstKind, ast};
use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::{AstNodes, NodeId, Scoping, SemanticBuilder, SemanticBuilderReturn};
use oxc_span::{GetSpan, SourceType, Span};

#[cfg(feature = "regexp")]
use crate::ecmascript::check_pattern;
use crate::{
    ecmascript::{Array, HeapString, String, execution::Agent},
    engine::{Bindable, Executable, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, CreateHeapData, Heap,
        HeapIndexHandle, HeapMarkAndSweep, HeapSweepWeakReference, WorkQueues, arena_vec_access,
        index_handle,
    },
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(crate) struct SourceCode<'a>(BaseIndex<'a, SourceCodeHeapData<'static>>);
index_handle!(SourceCode);
arena_vec_access!(SourceCode, 'a, SourceCodeHeapData, source_codes);

impl core::fmt::Debug for SourceCode<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SourceCode({:?})", self.0.get_index_u32())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceCodeType {
    Eval { direct: bool, strict: bool },
    Script { strict: bool },
    Module,
}

impl SourceCodeType {
    fn is_strict(&self) -> bool {
        match self {
            SourceCodeType::Eval { strict, .. } | SourceCodeType::Script { strict } => *strict,
            SourceCodeType::Module => true,
        }
    }
}

/// Returns the early errors that the parser doesn't report.
///
/// The parser accepts decorators and the class member modifiers of TypeScript in
/// every script. None of these can be evaluated, and ignoring them would change
/// the meaning of the script. The patterns of regular expression literals are
/// checked here, in the same way as those given to the RegExp constructor.
fn find_early_errors(
    nodes: &AstNodes,
    source_type: SourceCodeType,
    typescript: bool,
) -> Vec<OxcDiagnostic> {
    let error =
        |message: &'static str, span: Span| Some(OxcDiagnostic::error(message).with_label(span));
    nodes
        .iter()
        .filter_map(|node| match node.kind() {
            #[cfg(feature = "regexp")]
            AstKind::RegExpLiteral(literal) => {
                let regex = &literal.regex;
                check_pattern(&regex.pattern.text, &regex.flags.to_inline_string())
                    .err()
                    .map(|message| OxcDiagnostic::error(message).with_label(literal.span))
            }
            AstKind::Decorator(decorator) => error("Decorators are not supported", decorator.span),
            AstKind::VariableDeclaration(declaration)
                if declaration.kind.is_await() && !can_await(nodes, node.id(), source_type) =>
            {
                error(
                    "'await using' is only allowed in async functions and at the top level of modules",
                    declaration.span,
                )
            }
            AstKind::AccessorProperty(property) => {
                error("'accessor' fields are not supported", property.span)
            }
            AstKind::PropertyDefinition(property)
                if !typescript
                    && (property.declare
                        || property.r#override
                        || property.optional
                        || property.definite
                        || property.readonly
                        || property.accessibility.is_some()) =>
            {
                error("Unexpected modifier", property.span)
            }
            AstKind::MethodDefinition(method)
                if !typescript
                    && (method.r#override || method.optional || method.accessibility.is_some()) =>
            {
                error("Unexpected modifier", method.span)
            }
            _ => None,
        })
        .collect()
}

/// Returns true if the code around a node is that of an async function, or
/// code of a module that isn't in a function at all.
fn can_await(nodes: &AstNodes, node: NodeId, source_type: SourceCodeType) -> bool {
    nodes
        .ancestor_kinds(node)
        .find_map(|kind| match kind {
            AstKind::Function(function) => Some(function.r#async),
            AstKind::ArrowFunctionExpression(function) => Some(function.r#async),
            _ => None,
        })
        .unwrap_or(matches!(source_type, SourceCodeType::Module))
}

#[derive(Debug)]
pub(crate) struct ParseResult<'a> {
    pub(crate) source_code: SourceCode<'a>,
    pub(crate) body: &'a [ast::Statement<'a>],
    pub(crate) directives: &'a [ast::Directive<'a>],
    pub(crate) is_strict: bool,
}

impl<'a> SourceCode<'a> {
    /// Parses the given source string as JavaScript code and returns the parsed
    /// result and a SourceCode heap reference.
    ///
    /// ### Program lifetime
    ///
    /// The Program is a structure containing references to the SourceCode's
    /// internal bump allocator memory, and to the source code String's heap
    /// allocated data (if the source code was not heap allocated, it is forced
    /// onto the heap). The SourceCode's heap data keeps a reference to the
    /// source code String, keeping it from being garbage collected while the
    /// SourceCode lives. The bump allocator lives as long as the SourceCode
    /// lives, meaning that the caller must ensure that the Program is not used
    /// after the SourceCode is garbage collected.
    ///
    /// In general, this means either not retaining the Program past a garbage
    /// collection safepoint, or keeping the SourceCode reference alive for as
    /// long as the Program is referenced.
    pub(crate) unsafe fn parse_source(
        agent: &mut Agent,
        source: String,
        source_type: SourceCodeType,
        #[cfg(feature = "typescript")] typescript: bool,
        gc: NoGcScope<'a, '_>,
    ) -> Result<ParseResult<'a>, Vec<OxcDiagnostic>> {
        #[cfg(not(feature = "typescript"))]
        let typescript = false;
        // If the source code is not a heap string, pad it with whitespace and
        // allocate it on the heap. This makes it safe (for some definition of
        // "safe") for the any functions created referring to this source code
        // to keep references to the string buffer.
        let (source, source_text) = match source {
            String::String(source) => {
                match source.to_string_lossy(agent) {
                    std::borrow::Cow::Borrowed(source_text) => {
                        // Source text is a valid heap-allocated UTF-8 string.
                        // SAFETY: Caller guarantees to keep SourceCode from
                        // being garbage collected until the parsed Program is
                        // dropped. Thus the source text is kept from garbage
                        // collection.
                        (source.unbind(), unsafe {
                            core::mem::transmute::<&str, &'static str>(source_text)
                        })
                    }
                    std::borrow::Cow::Owned(string) => {
                        // Source text is invalid UTF-8 and needed to be copied.
                        let String::String(source) = String::from_string(agent, string, gc) else {
                            unreachable!()
                        };
                        // SAFETY: Allocating a String into the heap cannot turn
                        // it into non-UTF-8.
                        let source_text = unsafe { source.as_str(agent).unwrap_unchecked() };
                        // SAFETY: Caller guarantees to keep SourceCode from
                        // being garbage collected until the parsed Program is
                        // dropped. Thus the source text is kept from garbage
                        // collection.
                        (source.unbind(), unsafe {
                            core::mem::transmute::<&str, &'static str>(source_text)
                        })
                    }
                }
            }
            String::SmallString(source) => {
                // Add 10 whitespace bytes to the end of the eval string. This
                // should guarantee that the string gets heap-allocated.
                let original_length = source.len();
                let data = format!("{}          ", source.to_string_lossy());
                let source = String::from_string(agent, data, gc);
                let String::String(source) = source else {
                    unreachable!()
                };
                // SAFETY: Allocating a String into the heap cannot turn it into
                // non-UTF-8.
                let source_text = unsafe { source.as_str(agent).unwrap_unchecked() };
                // SAFETY: Caller guarantees to keep SourceCode from being
                // garbage collected until the parsed Program is dropped. Thus
                // the source text is kept from garbage collection.
                let source_text =
                    unsafe { core::mem::transmute::<&str, &'static str>(source_text) };
                // Slice the source text back to the original length so that the
                // whitespace we added doesn't get fed to the parser: It
                // shouldn't need it.
                let source_text = &source_text[..original_length];
                (source, source_text)
            }
        };

        let source_text: Arc<str> = Arc::from(source_text);
        let allocator = Allocator::new();
        let is_direct_eval = matches!(source_type, SourceCodeType::Eval { direct: true, .. });

        let parser_source_type = if source_type == SourceCodeType::Module {
            SourceType::mjs()
        } else {
            SourceType::script()
        };
        let ParserReturn {
            errors,
            mut program,
            ..
        } = Parser::new(
            &allocator,
            &source_text,
            parser_source_type.with_typescript(typescript),
        )
        .parse();

        if !errors.is_empty() {
            return Err(errors);
        }

        // Note: the parser knows strict mode only from a directive or from
        // module code, and module code differs from strict script code in more
        // than its strictness. So a script that has to be strict gets the
        // directive here.
        let added_directives =
            usize::from(source_type.is_strict() && source_type != SourceCodeType::Module);
        if added_directives == 1 {
            let builder = AstBuilder::new(&allocator);
            let text = builder.string_literal(Span::default(), "use strict", None);
            let directive = builder.directive(Span::default(), text, "use strict");
            program.directives.insert(0, directive);
        }

        // Note: AstNodes refers to the Program itself too, so it must live as
        // long as they do.
        let program = &*allocator.alloc(program);
        let SemanticBuilderReturn {
            mut errors,
            semantic,
        } = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .build(program);
        if is_direct_eval {
            retain_eval_errors(agent, &mut errors, semantic.nodes(), gc);
        }

        if !errors.is_empty() {
            return Err(errors);
        }
        let (scoping, nodes) = semantic.into_scoping_and_nodes();
        let errors = find_early_errors(&nodes, source_type, typescript);
        if !errors.is_empty() {
            return Err(errors);
        }
        let is_strict = source_type.is_strict() || program.has_use_strict_directive();

        // SAFETY: Caller guarantees that they will drop the Program before
        // SourceCode can be garbage collected.
        let (body, directives) = unsafe {
            (
                core::mem::transmute::<&[oxc_ast::ast::Statement], &'a [oxc_ast::ast::Statement<'a>]>(
                    program.body.as_slice(),
                ),
                core::mem::transmute::<&[oxc_ast::ast::Directive], &'a [oxc_ast::ast::Directive<'a>]>(
                    &program.directives[added_directives..],
                ),
            )
        };
        // SAFETY: AstNodes refers to the bump heap allocations of allocator. We
        // move allocator onto the heap together with nodes, making this
        // self-referential. The bump allocations are never moved or deallocated
        // until dropping the entire struct, at which point the "allocator"
        // field is dropped last.
        let nodes = unsafe { core::mem::transmute::<AstNodes, AstNodes<'static>>(nodes) };
        let source_code = agent.heap.create(SourceCodeHeapData {
            source: source.unbind(),
            parsed: Arc::new(ParsedSourceCode {
                scoping,
                nodes,
                allocator,
                source_text,
            }),
            compiled_functions: AHashMap::new(),
            template_objects: AHashMap::new(),
        });

        Ok(ParseResult {
            source_code,
            body,
            directives,
            is_strict,
        })
    }

    /// Manually drop a SourceCode.
    ///
    /// ## Safety
    ///
    /// The caller must guarantee that the SourceCode has not and will not be
    /// executed.
    ///
    /// ## Panics
    ///
    /// If the SourceCode was not the last SourceCode to be allocated.
    pub(crate) unsafe fn manually_drop(self, agent: &mut Agent) {
        agent.heap.alloc_counter = agent
            .heap
            .alloc_counter
            .saturating_sub(core::mem::size_of::<Option<SourceCodeHeapData<'static>>>());
        assert_eq!(self, SourceCode(BaseIndex::last(&agent.heap.source_codes)));
        agent.heap.source_codes.pop();
    }

    pub(crate) fn get_source_text<'agent>(self, agent: &'agent Agent) -> &'agent str
    where
        'a: 'agent,
    {
        &self.get(agent).parsed.source_text
    }

    /// Access the Scoping information of the SourceCode.
    pub(crate) fn get_scoping<'agent>(self, agent: &'agent Agent) -> &'agent Scoping
    where
        'a: 'agent,
    {
        &self.get(agent).parsed.scoping
    }

    /// Access the AstNodes information of the SourceCode.
    pub(crate) fn get_nodes<'agent>(self, agent: &'agent Agent) -> &'agent AstNodes<'a> {
        &self.get(agent).parsed.nodes
    }

    /// Get the bytecode of the function at the given address in the syntax tree,
    /// if a function that comes from there has been called.
    pub(crate) fn get_compiled_function(
        self,
        agent: &Agent,
        address: usize,
    ) -> Option<Executable<'a>> {
        self.get(agent).compiled_functions.get(&address).copied()
    }

    pub(crate) fn set_compiled_function(
        self,
        agent: &mut Agent,
        address: usize,
        executable: Executable,
    ) {
        self.get_mut(agent)
            .compiled_functions
            .insert(address, executable.unbind());
        agent.heap.alloc_counter += core::mem::size_of::<(usize, Executable)>();
    }

    /// Get the template object of the template literal that begins at the given
    /// place, if it exists already.
    pub(crate) fn get_template_object(self, agent: &Agent, start: u32) -> Option<Array<'a>> {
        self.get(agent).template_objects.get(&start).copied()
    }

    pub(crate) fn set_template_object(self, agent: &mut Agent, start: u32, template: Array) {
        self.get_mut(agent)
            .template_objects
            .insert(start, template.unbind());
        agent.heap.alloc_counter += core::mem::size_of::<(u32, Array)>();
    }
}

/// Remove the errors that the parser finds in the text of a direct eval but
/// that depend on the code that calls eval.
///
/// The parser checks the text as if it was a Script, where `super`,
/// `new.target`, and Private Names are not allowed outside of functions and
/// classes. PerformEval allows them if the calling code does; it checks the
/// first two itself after parsing.
fn retain_eval_errors(
    agent: &Agent,
    errors: &mut Vec<OxcDiagnostic>,
    nodes: &AstNodes,
    gc: NoGcScope,
) {
    errors.retain(|error| {
        let message = error.message.as_ref();
        if let Some(name) = message
            .strip_prefix("Private identifier '#")
            .or_else(|| message.strip_prefix("Private field '#"))
        {
            let name = name.split('\'').next().unwrap_or_default();
            return !agent
                .current_private_environment(gc)
                .is_some_and(|env| env.has_private_identifier(agent, name));
        }
        if !message.starts_with("'super' can only be referenced in")
            && !message.starts_with("Super calls are not permitted outside constructors")
            && !message.starts_with("Unexpected new.target expression")
        {
            return true;
        }
        let Some(label) = error.labels.as_ref().and_then(|labels| labels.first()) else {
            return true;
        };
        let start = label.offset() as u32;
        let span = Span::new(start, start + label.len() as u32);
        let node = nodes.iter().find(|node| {
            node.kind().span() == span
                && matches!(
                    node.kind(),
                    AstKind::Super(_) | AstKind::CallExpression(_) | AstKind::MetaProperty(_)
                )
        });
        // Functions, fields, and static blocks in the text have their own
        // `super` and `new.target`.
        node.is_none_or(|node| {
            nodes.ancestor_kinds(node.id()).any(|kind| match kind {
                AstKind::Function(_) | AstKind::StaticBlock(_) => true,
                AstKind::PropertyDefinition(field) => field
                    .value
                    .as_ref()
                    .is_some_and(|value| value.span().contains_inclusive(span)),
                _ => false,
            })
        })
    });
}

struct ParsedSourceCode {
    scoping: Scoping,
    nodes: AstNodes<'static>,
    /// The arena that contains the parsed data of the eval source.
    #[expect(dead_code)]
    allocator: Allocator,
    /// The UTF-8 source text borrowed by the parsed AST.
    ///
    /// Nova still keeps the source as a heap string through [`SourceCodeHeapData::source`]
    /// for GC reachability and spec-facing source lookup, but the parser AST borrows this
    /// owned copy. That makes snapshot clones safe: cloned agents can share immutable
    /// parsed source arenas without borrowing string memory from the source agent.
    source_text: Arc<str>,
}

unsafe impl Send for ParsedSourceCode {}
unsafe impl Sync for ParsedSourceCode {}

#[derive(Clone)]
pub(crate) struct SourceCodeHeapData<'a> {
    /// The source JavaScript string data the eval was called with. The string
    /// is known and required to be a HeapString because functions created
    /// in the eval call may keep references to the string data. If the eval
    /// string was small-string optimised and on the stack, then those
    /// references would necessarily and definitely be invalid.
    source: HeapString<'a>,
    parsed: Arc<ParsedSourceCode>,
    /// The bytecode of the functions in this source code that have been called,
    /// by the address of the function in the syntax tree. This does not keep
    /// the bytecode alive: it goes when the last function that uses it goes.
    compiled_functions: AHashMap<usize, Executable<'a>>,
    /// The part of the realm's [[[TemplateMap]]](https://tc39.es/ecma262/#table-templatemap-record)
    /// that belongs to this source code, by the start of the template literal.
    template_objects: AHashMap<u32, Array<'a>>,
}

unsafe impl Send for SourceCodeHeapData<'_> {}

impl Debug for SourceCodeHeapData<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SourceCodeHeapData")
            .field("source", &self.source)
            .field("allocator", &"[binary data]")
            .finish()
    }
}

impl<'a> CreateHeapData<SourceCodeHeapData<'a>, SourceCode<'a>> for Heap {
    fn create(&mut self, data: SourceCodeHeapData<'a>) -> SourceCode<'a> {
        self.source_codes.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<SourceCodeHeapData<'static>>();
        SourceCode(BaseIndex::last(&self.source_codes))
    }
}

bindable_handle!(SourceCodeHeapData);

impl HeapMarkAndSweep for SourceCodeHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            source,
            parsed: _,
            compiled_functions: _,
            template_objects,
        } = self;
        source.mark_values(queues);
        for template_object in template_objects.values() {
            template_object.mark_values(queues);
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            source,
            parsed: _,
            compiled_functions,
            template_objects,
        } = self;
        source.sweep_values(compactions);
        compiled_functions.retain(|_, executable| {
            let kept = executable.sweep_weak_reference(compactions);
            if let Some(kept) = kept {
                *executable = kept;
            }
            kept.is_some()
        });
        for template_object in template_objects.values_mut() {
            template_object.sweep_values(compactions);
        }
    }
}

impl HeapMarkAndSweep for SourceCode<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.source_codes.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.source_codes.shift_index(&mut self.0);
    }
}

#[cfg(test)]
mod test {
    use crate::{
        ecmascript::{
            Agent, AgentOptions, DefaultHostHooks, ParseResult, SourceCode, SourceCodeType, String,
            initialize_default_realm,
        },
        engine::GcScope,
    };

    #[test]
    fn script_with_imports() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        let source_text = String::from_static_str(&mut agent, "import 'foo';", gc.nogc());
        // SAFETY: tests.
        let errors = unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Script { strict: false },
                #[cfg(feature = "typescript")]
                false,
                gc.nogc(),
            )
        }
        .unwrap_err();

        assert!(!errors.is_empty());
    }

    #[test]
    fn strict_script_with_imports() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        let source_text = String::from_static_str(&mut agent, "import 'foo';", gc.nogc());
        // SAFETY: tests.
        let errors = unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Script { strict: true },
                #[cfg(feature = "typescript")]
                false,
                gc.nogc(),
            )
        }
        .unwrap_err();

        assert!(!errors.is_empty());
    }

    #[test]
    fn strict_script_with_top_level_await() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        for source_type in [
            SourceCodeType::Script { strict: true },
            SourceCodeType::Eval {
                direct: false,
                strict: true,
            },
        ] {
            for source in ["await 10;", "for await (let x of []) {}"] {
                let source_text = String::from_static_str(&mut agent, source, gc.nogc());
                // SAFETY: tests.
                let errors = unsafe {
                    SourceCode::parse_source(
                        &mut agent,
                        source_text,
                        source_type,
                        #[cfg(feature = "typescript")]
                        false,
                        gc.nogc(),
                    )
                }
                .unwrap_err();

                assert!(!errors.is_empty());
            }
        }
    }

    #[test]
    fn parse_and_realloc_source_codes_with_program() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        let source_text = String::from_static_str(&mut agent, "const foo = 3;", gc.nogc());
        // SAFETY: tests.
        let ParseResult { body, .. } = unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Script { strict: true },
                #[cfg(feature = "typescript")]
                false,
                gc.nogc(),
            )
        }
        .unwrap();
        let cap = agent.heap.source_codes.capacity();
        // Force the vector capacity to double, reallocating the vector.
        agent
            .heap
            .source_codes
            .reserve(cap - agent.heap.source_codes.len() + 1);
        assert_ne!(agent.heap.source_codes.capacity(), cap);
        // Check something regarding the program contents. If reallocating the
        // SourceCodes vector invalidates the Program's references into the
        // allocator, this should catch that under Miri.
        assert!(body[0].is_declaration());
    }
}
