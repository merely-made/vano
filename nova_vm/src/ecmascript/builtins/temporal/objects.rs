// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What the objects of all Temporal types have in common.

use temporal_rs::TemporalResult;

use crate::{
    ecmascript::{
        Agent, ExceptionType, Function, JsResult, Object, OrdinaryObject, ProtoIntrinsics, String,
        Value, ordinary_object_populate_with_intrinsics, ordinary_populate_from_constructor,
        temporal_err_to_js_err,
    },
    engine::{Bindable, GcScope, NoGcScope},
    heap::{CompactionLists, HeapMarkAndSweep, WorkQueues},
};

/// The data of an object of one of the Temporal types: a value that never
/// changes, and the object that holds the prototype and own properties.
#[derive(Debug, Clone)]
pub(crate) struct TemporalRecord<'a, T> {
    pub(crate) object_index: Option<OrdinaryObject<'a>>,
    pub(crate) value: T,
}

// SAFETY: The value holds no handles.
unsafe impl<T: 'static> Bindable for TemporalRecord<'_, T> {
    type Of<'a> = TemporalRecord<'a, T>;

    fn unbind(self) -> Self::Of<'static> {
        TemporalRecord {
            object_index: self.object_index.unbind(),
            value: self.value,
        }
    }

    fn bind<'a>(self, gc: NoGcScope<'a, '_>) -> Self::Of<'a> {
        TemporalRecord {
            object_index: self.object_index.bind(gc),
            value: self.value,
        }
    }
}

impl<T> HeapMarkAndSweep for TemporalRecord<'static, T> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        self.object_index.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        self.object_index.sweep_values(compactions);
    }
}

/// A value that an object of one of the Temporal types holds.
pub(crate) trait TemporalValue: Clone + 'static {
    /// The name of the type in error messages.
    const NAME: &'static str;
    /// The prototype of the type's objects.
    const PROTOTYPE: ProtoIntrinsics;

    /// The value of an object of this type.
    fn from_value(agent: &Agent, value: Value) -> Option<Self>;

    /// An object that holds this value and doesn't know its prototype yet.
    fn into_object<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> Object<'gc>;
}

/// Defines the handle and the data of the objects of a Temporal type.
macro_rules! temporal_object {
    (
        $(#[$doc:meta])*
        $handle:ident, $variant:ident, $record:ident, $arena:ident, $value:ident
    ) => {
        pub(crate) type $record<'a> =
            crate::ecmascript::TemporalRecord<'a, temporal_rs::$value>;

        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(transparent)]
        pub struct $handle<'a>(crate::heap::BaseIndex<'a, $record<'static>>);
        crate::ecmascript::object_handle!($handle, $variant);
        crate::heap::arena_vec_access!($handle, 'a, $record, $arena);

        impl<'a> crate::ecmascript::InternalSlots<'a> for $handle<'a> {
            const DEFAULT_PROTOTYPE: crate::ecmascript::ProtoIntrinsics =
                crate::ecmascript::ProtoIntrinsics::$handle;

            fn get_backing_object(
                self,
                agent: &crate::ecmascript::Agent,
            ) -> Option<crate::ecmascript::OrdinaryObject<'static>> {
                use crate::{engine::Bindable, heap::ArenaAccess};
                self.get(agent).object_index.unbind()
            }

            fn set_backing_object(
                self,
                agent: &mut crate::ecmascript::Agent,
                backing_object: crate::ecmascript::OrdinaryObject<'static>,
            ) {
                use crate::heap::ArenaAccessMut;
                assert!(
                    self.get_mut(agent)
                        .object_index
                        .replace(backing_object)
                        .is_none()
                );
            }
        }

        impl<'a> crate::ecmascript::InternalMethods<'a> for $handle<'a> {}

        impl crate::heap::HeapMarkAndSweep for $handle<'static> {
            fn mark_values(&self, queues: &mut crate::heap::WorkQueues) {
                queues.$arena.push(*self);
            }

            fn sweep_values(&mut self, compactions: &crate::heap::CompactionLists) {
                compactions.$arena.shift_index(&mut self.0);
            }
        }

        impl crate::heap::HeapSweepWeakReference for $handle<'static> {
            fn sweep_weak_reference(
                self,
                compactions: &crate::heap::CompactionLists,
            ) -> Option<Self> {
                compactions.$arena.shift_weak_index(self.0).map(Self)
            }
        }

        impl<'a> crate::heap::CreateHeapData<$record<'a>, $handle<'a>> for crate::heap::Heap {
            fn create(&mut self, data: $record<'a>) -> $handle<'a> {
                use crate::engine::Bindable;
                self.$arena.push(data.unbind());
                self.alloc_counter += core::mem::size_of::<$record<'static>>();
                $handle(crate::heap::BaseIndex::last(&self.$arena))
            }
        }

        impl crate::ecmascript::TemporalValue for temporal_rs::$value {
            const NAME: &'static str = concat!("Temporal.", stringify!($value));
            const PROTOTYPE: crate::ecmascript::ProtoIntrinsics =
                crate::ecmascript::ProtoIntrinsics::$handle;

            fn from_value(
                agent: &crate::ecmascript::Agent,
                value: crate::ecmascript::Value,
            ) -> Option<Self> {
                use crate::{engine::Bindable, heap::ArenaAccess};
                match value.unbind() {
                    crate::ecmascript::Value::$variant(object) => {
                        Some(Clone::clone(&object.get(agent).value))
                    }
                    _ => None,
                }
            }

            fn into_object<'gc>(
                self,
                agent: &mut crate::ecmascript::Agent,
                gc: crate::engine::NoGcScope<'gc, '_>,
            ) -> crate::ecmascript::Object<'gc> {
                use crate::{engine::Bindable, heap::CreateHeapData};
                let object: $handle = agent.heap.create($record {
                    object_index: None,
                    value: self,
                });
                object.bind(gc).into()
            }
        }
    };
}
pub(crate) use temporal_object;

/// Defines a function of a Temporal object by its name, length and behaviour.
macro_rules! temporal_function {
    ($type:ident, $name:ident, $length:literal, $function:expr) => {
        struct $type;
        impl crate::ecmascript::Builtin for $type {
            const NAME: crate::ecmascript::String<'static> =
                crate::ecmascript::BUILTIN_STRING_MEMORY.$name;
            const LENGTH: u8 = $length;
            const BEHAVIOUR: crate::ecmascript::Behaviour =
                crate::ecmascript::Behaviour::Regular($function);
        }
    };
}
pub(crate) use temporal_function;

/// Defines the constructor of a Temporal type by its name and length.
macro_rules! temporal_constructor {
    ($type:ident, $index:ident, $name:ident, $length:literal) => {
        pub(crate) struct $type;
        impl crate::ecmascript::Builtin for $type {
            const NAME: crate::ecmascript::String<'static> =
                crate::ecmascript::BUILTIN_STRING_MEMORY.$name;
            const LENGTH: u8 = $length;
            const BEHAVIOUR: crate::ecmascript::Behaviour =
                crate::ecmascript::Behaviour::Constructor($type::constructor);
        }
        impl crate::ecmascript::BuiltinIntrinsicConstructor for $type {
            const INDEX: crate::heap::IntrinsicConstructorIndexes =
                crate::heap::IntrinsicConstructorIndexes::$index;
        }
    };
}
pub(crate) use temporal_constructor;

/// RequireInternalSlot for the types of Temporal: the value that the receiver
/// of a function holds.
pub(crate) fn require_temporal<'gc, T: TemporalValue>(
    agent: &mut Agent,
    receiver: Value,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, T> {
    match T::from_value(agent, receiver) {
        Some(value) => Ok(value),
        None => Err(agent.throw_exception(
            ExceptionType::TypeError,
            format!("the receiver is not a {}", T::NAME),
            gc,
        )),
    }
}

/// The first step of the constructors: they can't be called without `new`.
pub(crate) fn require_new_target<'gc, T: TemporalValue>(
    agent: &mut Agent,
    new_target: Option<Object>,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, Function<'gc>> {
    match new_target {
        Some(new_target) => Ok(Function::from_new_target(new_target).bind(gc)),
        None => Err(agent.throw_exception(
            ExceptionType::TypeError,
            format!("{} can only be called with new", T::NAME),
            gc,
        )),
    }
}

/// The result of a constructor.
pub(crate) fn construct_temporal<'gc, T: TemporalValue>(
    agent: &mut Agent,
    value: TemporalResult<T>,
    new_target: Function,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let value = match value {
        Ok(value) => value,
        Err(error) => return Err(temporal_err_to_js_err(agent, error, gc.into_nogc())),
    };
    let object = value.into_object(agent, gc.nogc());
    ordinary_populate_from_constructor(agent, object.unbind(), new_target, T::PROTOTYPE, gc)
        .map(Value::from)
}

/// Creates an object of the current realm.
pub(crate) fn create_temporal<'gc, T: TemporalValue>(
    agent: &mut Agent,
    value: T,
    gc: NoGcScope<'gc, '_>,
) -> Value<'gc> {
    let object = value.into_object(agent, gc);
    // The object keeps the prototype of this realm when another one uses it.
    ordinary_object_populate_with_intrinsics(agent, object, None).into()
}

/// The value of a calculation, or its error as an exception.
pub(crate) fn temporal_value<'gc, T>(
    agent: &mut Agent,
    result: TemporalResult<T>,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, T> {
    result.map_err(|error| temporal_err_to_js_err(agent, error, gc))
}

/// The object for the value of a calculation, or its error as an exception.
pub(crate) fn temporal_result<'gc, T: TemporalValue>(
    agent: &mut Agent,
    result: TemporalResult<T>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    let value = temporal_value(agent, result, gc)?;
    Ok(create_temporal(agent, value, gc))
}

/// The text of a value, or the error of making it as an exception.
pub(crate) fn temporal_text<'gc>(
    agent: &mut Agent,
    result: TemporalResult<std::string::String>,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let gc = gc.into_nogc();
    let text = temporal_value(agent, result, gc)?;
    Ok(String::from_string(agent, text, gc).into())
}

/// The valueOf functions, which keep the operators from comparing two objects
/// by something other than their values.
pub(crate) fn throw_value_of<'gc, T: TemporalValue>(
    agent: &mut Agent,
    instead: &'static str,
    gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    Err(agent.throw_exception(
        ExceptionType::TypeError,
        format!("a {} has no primitive value, use {instead}", T::NAME),
        gc.into_nogc(),
    ))
}

/// The text of a value that must be a String.
pub(crate) fn require_string<'gc>(
    agent: &mut Agent,
    value: Value,
    what: &'static str,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, String<'gc>> {
    String::try_from(value.bind(gc)).map_err(|_| {
        agent.throw_exception(
            ExceptionType::TypeError,
            format!("{what} must be a string or an object"),
            gc,
        )
    })
}

/// The result of a check that fails with a RangeError.
pub(crate) fn throw_range_error<'gc, T>(
    agent: &mut Agent,
    message: std::string::String,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, T> {
    Err(agent.throw_exception(ExceptionType::RangeError, message, gc))
}
