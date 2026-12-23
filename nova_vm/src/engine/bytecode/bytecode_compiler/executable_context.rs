// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::hash::{Hash, Hasher};

use ahash::AHasher;
use hashbrown::{HashTable, hash_table::Entry};
use num_traits::Num;
#[cfg(feature = "regexp")]
use oxc_ast::ast::RegExpFlags;
use wtf8::Wtf8Buf;

#[cfg(feature = "regexp")]
use crate::ecmascript::{RegExp, reg_exp_create_literal};
use crate::{
    ecmascript::{
        Agent, BigInt, Number, ObjectShape, PropertyKey, PropertyLookupCache, String, Value,
    },
    engine::{
        Bindable, Executable, ExecutableHeapData, FunctionExpression, Instruction, NoGcScope,
        bytecode::{
            executable::{ArrowFunctionExpression, ClassInitializer},
            instructions::WIDE_OPERANDS,
        },
    },
    heap::CreateHeapData,
};

use super::{IndexType, JumpIndex};

/// Items that instructions refer to by index. Each item is kept once.
struct IndexedItems<T> {
    items: Vec<T>,
    /// Indexes of the items by the hash of the item. This is empty until there
    /// are [`IndexedItems::MAX_SEARCHED_ITEMS`] items.
    indexes: HashTable<usize>,
}

impl<T: Copy + PartialEq> IndexedItems<T> {
    /// Looking at each of this many items is faster than hashing.
    const MAX_SEARCHED_ITEMS: usize = 64;

    fn new() -> Self {
        Self {
            items: Vec::new(),
            indexes: HashTable::new(),
        }
    }

    /// Get the index of the item, after adding it if it's new.
    fn index_of(&mut self, item: T, hash: impl Fn(T) -> u64) -> usize {
        let Self { items, indexes } = self;
        if items.len() < Self::MAX_SEARCHED_ITEMS {
            return items
                .iter()
                .position(|other| *other == item)
                .unwrap_or_else(|| {
                    items.push(item);
                    items.len() - 1
                });
        }
        if indexes.is_empty() {
            for (index, item) in items.iter().enumerate() {
                indexes.insert_unique(hash(*item), index, |index| hash(items[*index]));
            }
        }
        let entry = indexes.entry(
            hash(item),
            |index| items[*index] == item,
            |index| hash(items[*index]),
        );
        match entry {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let index = items.len();
                entry.insert(index);
                items.push(item);
                index
            }
        }
    }
}

/// Context for executable creation only. This struct contains the things
/// needed for adding instructions and nothing else, no scope tracking and
/// other metadata is included.
pub(super) struct ExecutableContext<'agent, 'gc, 'scope> {
    pub(crate) agent: &'agent mut Agent,
    pub(crate) gc: NoGcScope<'gc, 'scope>,
    /// Current depth of the Value stack.
    current_value_stack_depth: u32,
    /// true if the current last instruction is a terminal instruction and no
    /// jumps point past it.
    current_instruction_pointer_is_unreachable: bool,
    /// Instructions being built
    instructions: Vec<u8>,
    /// Caches being built
    caches: IndexedItems<PropertyLookupCache<'gc>>,
    /// Constants being built
    constants: IndexedItems<Value<'gc>>,
    /// Object Shapes being built
    shapes: Vec<ObjectShape<'gc>>,
    /// Function expressions being built
    function_expressions: Vec<FunctionExpression<'gc>>,
    /// Arrow function expressions being built
    arrow_function_expressions: Vec<ArrowFunctionExpression>,
    class_initializers: Vec<ClassInitializer<'gc>>,
    /// The code that runs before this code to set up an instance of its class
    instance_initializer: Option<Executable<'gc>>,
}

impl<'agent, 'gc, 'scope> ExecutableContext<'agent, 'gc, 'scope> {
    pub(super) fn new(agent: &'agent mut Agent, gc: NoGcScope<'gc, 'scope>) -> Self {
        Self {
            agent,
            gc,
            current_value_stack_depth: 0,
            current_instruction_pointer_is_unreachable: false,
            instructions: Vec::new(),
            caches: IndexedItems::new(),
            constants: IndexedItems::new(),
            shapes: Vec::new(),
            function_expressions: Vec::new(),
            arrow_function_expressions: Vec::new(),
            class_initializers: Vec::new(),
            instance_initializer: None,
        }
    }

    pub(super) fn get_agent_and_gc(&mut self) -> (&mut Agent, NoGcScope<'gc, 'scope>) {
        (&mut self.agent, self.gc)
    }

    pub(crate) fn get_agent(&self) -> &Agent {
        self.agent
    }

    pub(crate) fn get_agent_mut(&mut self) -> &mut Agent {
        self.agent
    }

    pub(super) fn create_property_lookup_cache(
        &mut self,
        identifier: PropertyKey<'gc>,
    ) -> PropertyLookupCache<'gc> {
        PropertyLookupCache::new(self.agent, identifier)
    }

    /// Push a Value onto the bytecode VM Stack.
    pub(super) fn push_stack(&mut self) -> u32 {
        let curr = self.current_value_stack_depth;
        self.current_value_stack_depth += 1;
        curr
    }

    /// Pop a Value from the bytecode VM Stack.
    pub(super) fn pop_stack(&mut self) {
        self.current_value_stack_depth -= 1;
    }

    #[inline(always)]
    pub(super) fn stack_depth(&self) -> usize {
        self.current_value_stack_depth as usize
    }

    pub(super) fn create_bigint(&mut self, literal: &str, radix: u32) -> BigInt<'gc> {
        if let Ok(result) = i64::from_str_radix(literal, radix) {
            BigInt::from_i64(self.agent, result).bind(self.gc)
        } else {
            BigInt::from_num_bigint(
                self.agent,
                num_bigint::BigInt::from_str_radix(literal, radix).unwrap(),
            )
            .bind(self.gc)
        }
    }

    pub(super) fn create_number(&mut self, value: f64) -> Number<'gc> {
        Number::from_f64(self.agent, value, self.gc)
    }

    pub(crate) fn create_property_key(&mut self, literal: &str) -> PropertyKey<'gc> {
        PropertyKey::from_str(self.agent, literal, self.gc)
    }

    #[cfg(feature = "regexp")]
    pub(crate) fn create_regexp(&mut self, literal: &str, flags: RegExpFlags) -> RegExp<'gc> {
        let pattern = self.create_string(literal);
        reg_exp_create_literal(self.agent, pattern, Some(flags), self.gc)
    }

    pub(super) fn create_string(&mut self, literal: &str) -> String<'gc> {
        String::from_str(self.agent, literal, self.gc)
    }

    pub(super) fn create_string_from_owned(&mut self, owned: std::string::String) -> String<'gc> {
        String::from_string(self.agent, owned, self.gc)
    }

    pub(super) fn create_string_from_wtf8_buf(&mut self, buf: Wtf8Buf) -> String<'gc> {
        String::from_wtf8_buf(self.agent, buf, self.gc)
    }

    /// Returns true if the current instruction pointer is a unreachable.
    pub(super) fn is_unreachable(&self) -> bool {
        self.current_instruction_pointer_is_unreachable
    }

    pub(super) fn finish(self) -> Executable<'gc> {
        self.agent.heap.create(ExecutableHeapData {
            instructions: self.instructions.into_boxed_slice(),
            caches: self.caches.items.unbind().into_boxed_slice(),
            constants: self.constants.items.unbind().into_boxed_slice(),
            shapes: self.shapes.unbind().into_boxed_slice(),
            function_expressions: self.function_expressions.unbind().into_boxed_slice(),
            arrow_function_expressions: self.arrow_function_expressions.into_boxed_slice(),
            class_initializers: self.class_initializers.unbind().into_boxed_slice(),
            instance_initializer: self.instance_initializer.unbind(),
        })
    }

    pub(super) fn add_instruction(&mut self, instruction: Instruction) {
        debug_assert_eq!(instruction.argument_count(), 0);
        debug_assert!(
            !instruction.has_constant_index()
                && !instruction.has_function_expression_index()
                && !instruction.has_identifier_index()
        );
        self.push_instruction(instruction);
    }

    pub(super) fn add_instruction_with_jump_slot(&mut self, instruction: Instruction) -> JumpIndex {
        debug_assert_eq!(instruction.argument_count(), 2);
        debug_assert!(instruction.has_jump_slot());
        self.push_instruction(instruction);
        self.add_jump_index()
    }

    pub(super) fn add_jump_instruction_to_index(
        &mut self,
        instruction: Instruction,
        jump_index: JumpIndex,
    ) {
        debug_assert_eq!(instruction.argument_count(), 2);
        debug_assert!(instruction.has_jump_slot());
        self.push_instruction(instruction);
        self.add_double_index(jump_index.index);
    }

    pub(super) fn get_jump_index_to_here(&mut self) -> JumpIndex {
        self.current_instruction_pointer_is_unreachable = false;
        JumpIndex {
            index: self.instructions.len(),
        }
    }

    pub(super) fn add_cache(&mut self, cache: PropertyLookupCache<'gc>) -> usize {
        self.caches.index_of(cache, |cache| {
            let mut hasher = AHasher::default();
            cache.get_index().hash(&mut hasher);
            hasher.finish()
        })
    }

    pub(super) fn add_constant(&mut self, constant: Value<'gc>) -> usize {
        let agent = &*self.agent;
        self.constants.index_of(constant, |constant| {
            let mut hasher = AHasher::default();
            constant.hash(agent, &mut hasher);
            hasher.finish()
        })
    }

    pub(super) fn add_identifier(&mut self, identifier: PropertyKey<'gc>) -> usize {
        // SAFETY: we do not want to convert integer keys to strings here.
        let identifier_value = unsafe { identifier.into_value_unchecked() };
        self.add_constant(identifier_value)
    }

    pub(super) fn add_shape(&mut self, shape: ObjectShape<'gc>) -> usize {
        let duplicate = self
            .shapes
            .iter()
            .enumerate()
            .find(|item| item.1.eq(&shape))
            .map(|(idx, _)| idx);

        duplicate.unwrap_or_else(|| {
            let index = self.shapes.len();
            self.shapes.push(shape);
            index
        })
    }

    pub(super) fn add_instruction_with_immediate(
        &mut self,
        instruction: Instruction,
        immediate: usize,
    ) {
        self.push_instruction_with_operands(instruction, [immediate]);
    }

    pub(super) fn add_instruction_with_constant(
        &mut self,
        instruction: Instruction,
        constant: impl Into<Value<'gc>>,
    ) {
        debug_assert!(instruction.has_constant_index());
        let constant = self.add_constant(constant.into());
        self.push_instruction_with_operands(instruction, [constant]);
    }

    pub(super) fn add_instruction_with_identifier(
        &mut self,
        instruction: Instruction,
        identifier: PropertyKey<'gc>,
    ) {
        debug_assert!(instruction.has_identifier_index());
        let identifier = self.add_identifier(identifier);
        self.push_instruction_with_operands(instruction, [identifier]);
    }

    pub(super) fn add_instruction_with_cache(
        &mut self,
        instruction: Instruction,
        cache: PropertyLookupCache<'gc>,
    ) {
        debug_assert!(instruction.has_cache_index());
        let cache = self.add_cache(cache);
        self.push_instruction_with_operands(instruction, [cache]);
    }

    pub(super) fn add_instruction_with_identifier_and_cache(
        &mut self,
        instruction: Instruction,
        identifier: PropertyKey<'gc>,
        cache: PropertyLookupCache<'gc>,
    ) {
        debug_assert!(instruction.has_identifier_index() && instruction.has_cache_index());
        let identifier = self.add_identifier(identifier);
        let cache = self.add_cache(cache);
        self.push_instruction_with_operands(instruction, [identifier, cache]);
    }

    pub(super) fn add_instruction_with_identifier_and_constant(
        &mut self,
        instruction: Instruction,
        identifier: PropertyKey<'gc>,
        constant: impl Into<Value<'gc>>,
    ) {
        debug_assert!(instruction.has_identifier_index() && instruction.has_constant_index());
        let identifier = self.add_identifier(identifier);
        let constant = self.add_constant(constant.into());
        self.push_instruction_with_operands(instruction, [identifier, constant]);
    }

    pub(super) fn add_instruction_with_identifier_and_immediate(
        &mut self,
        instruction: Instruction,
        identifier: PropertyKey<'gc>,
        immediate: usize,
    ) {
        debug_assert!(instruction.has_identifier_index());
        let identifier = self.add_identifier(identifier);
        self.push_instruction_with_operands(instruction, [identifier, immediate]);
    }

    pub(super) fn add_instruction_with_immediate_and_immediate(
        &mut self,
        instruction: Instruction,
        immediate1: usize,
        immediate2: usize,
    ) {
        self.push_instruction_with_operands(instruction, [immediate1, immediate2]);
    }

    pub(super) fn add_instruction_with_immediate_and_constant(
        &mut self,
        instruction: Instruction,
        immediate: usize,
        constant: Value<'gc>,
    ) {
        debug_assert!(instruction.has_constant_index());
        let constant = self.add_constant(constant);
        self.push_instruction_with_operands(instruction, [immediate, constant]);
    }

    pub(super) fn add_instruction_with_function_expression(
        &mut self,
        instruction: Instruction,
        function_expression: FunctionExpression<'gc>,
    ) {
        debug_assert!(instruction.has_function_expression_index());
        let index = self.function_expressions.len();
        self.function_expressions.push(function_expression);
        self.push_instruction_with_operands(instruction, [index]);
    }

    /// Add an Instruction that takes a function expression and an immediate
    /// as its bytecode parameters.
    ///
    /// Returns the function expression's index.
    pub(super) fn add_instruction_with_function_expression_and_immediate(
        &mut self,
        instruction: Instruction,
        function_expression: FunctionExpression<'gc>,
        immediate: usize,
    ) -> IndexType {
        debug_assert!(instruction.has_function_expression_index());
        let index = self.function_expressions.len();
        self.function_expressions.push(function_expression);
        self.push_instruction_with_operands(instruction, [index, immediate]);
        // Note: the call above would have panicked if this was not a lossless
        // conversion.
        index as IndexType
    }

    pub(super) fn add_instruction_with_shape(
        &mut self,
        instruction: Instruction,
        shape: ObjectShape<'gc>,
    ) {
        debug_assert!(instruction.has_shape_index());
        let shape = self.add_shape(shape);
        self.push_instruction_with_operands(instruction, [shape]);
    }

    pub(super) fn add_arrow_function_expression(
        &mut self,
        arrow_function_expression: ArrowFunctionExpression,
    ) {
        let instruction = Instruction::InstantiateArrowFunctionExpression;
        debug_assert!(instruction.has_function_expression_index());
        let index = self.arrow_function_expressions.len();
        self.arrow_function_expressions
            .push(arrow_function_expression);
        self.push_instruction_with_operands(instruction, [index]);
    }

    pub(super) fn set_jump_target(&mut self, source: JumpIndex, target: JumpIndex) {
        assert!(target.index < u32::MAX as usize);
        let bytes: [u8; 4] = (target.index as u32).to_ne_bytes();
        self.instructions[source.index..source.index + 4].copy_from_slice(&bytes);
    }

    pub(super) fn set_jump_target_here(&mut self, jump: JumpIndex) {
        if self.current_instruction_pointer_is_unreachable
            && jump.index == self.instructions.len().saturating_sub(4)
        {
            // OPTIMISATION: An unconditional jump to next instruction
            // can be popped from the bytecode stream.
            self.instructions
                .truncate(self.instructions.len().saturating_sub(5));
            // After popping the Jump off, we're no longer on unreachable
            // ground.
            self.current_instruction_pointer_is_unreachable = false;
            return;
        }
        self.set_jump_target(
            jump,
            JumpIndex {
                index: self.instructions.len(),
            },
        );
        self.current_instruction_pointer_is_unreachable = false;
    }

    pub(super) fn set_function_expression_bytecode(
        &mut self,
        index: IndexType,
        executable: Executable<'gc>,
    ) {
        self.function_expressions[index as usize].compiled_bytecode = Some(executable);
    }

    pub(super) fn add_class_initializer(
        &mut self,
        class_initializer: ClassInitializer<'gc>,
    ) -> IndexType {
        let index = IndexType::try_from(self.class_initializers.len()).unwrap();
        self.class_initializers.push(class_initializer);
        index
    }

    pub(super) fn set_class_initializer_bytecode(
        &mut self,
        index: IndexType,
        executable: Executable<'gc>,
    ) {
        self.class_initializers[index as usize].bytecode = Some(executable);
    }

    pub(super) fn set_instance_initializer(&mut self, instance_initializer: Executable<'gc>) {
        self.instance_initializer = Some(instance_initializer);
    }

    fn push_instruction(&mut self, instruction: Instruction) {
        self.instructions.push(instruction.as_u8());
        self.current_instruction_pointer_is_unreachable = instruction.is_terminal();
    }

    fn push_instruction_with_operands<const N: usize>(
        &mut self,
        instruction: Instruction,
        operands: [usize; N],
    ) {
        debug_assert_eq!(instruction.argument_count() as usize, N);
        let operands = operands
            .map(|operand| IndexType::try_from(operand).expect("Immediate value is too large"));
        let is_wide = operands
            .iter()
            .any(|operand| *operand > u16::MAX as IndexType);
        if is_wide {
            self.instructions.push(WIDE_OPERANDS);
        }
        self.push_instruction(instruction);
        for operand in operands {
            if is_wide {
                self.instructions.extend_from_slice(&operand.to_ne_bytes());
            } else {
                self.instructions
                    .extend_from_slice(&(operand as u16).to_ne_bytes());
            }
        }
    }

    fn add_double_index(&mut self, index: usize) {
        let index = u32::try_from(index).expect("Immediate value is too large");
        let bytes: [u8; 4] = index.to_ne_bytes();
        self.instructions.extend_from_slice(&bytes);
    }

    fn add_jump_index(&mut self) -> JumpIndex {
        self.add_double_index(0);
        JumpIndex {
            index: self.instructions.len() - core::mem::size_of::<u32>(),
        }
    }
}
