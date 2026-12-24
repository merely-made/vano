// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, CollectionIteratorKind,
        ExceptionType, JsResult, Realm, String, Value, builders::OrdinaryObjectBuilder,
        create_array_from_list, create_iter_result_object,
    },
    engine::{Bindable, GcScope},
    heap::{ArenaAccess, ArenaAccessMut, WellKnownSymbols},
};

pub(crate) struct SetIteratorPrototype;

pub(crate) struct SetIteratorPrototypeNext;
impl Builtin for SetIteratorPrototypeNext {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.next;

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(SetIteratorPrototype::next);
}

impl SetIteratorPrototype {
    fn next<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        // 27.5.3.2 GeneratorValidate ( generator, generatorBrand )
        // 3. If generator.[[GeneratorBrand]] is not generatorBrand, throw a TypeError exception.
        let Value::SetIterator(iterator) = this_value else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "SetIterator expected",
                gc,
            ));
        };
        let iterator = iterator.bind(gc);

        // 24.2.6.1 CreateSetIterator ( set, kind )
        // NOTE: We set `set` to None when the generator in the spec text has returned.
        let Some(set) = iterator.get(agent).set else {
            return create_iter_result_object(agent, Value::Undefined, true, gc.into_nogc())
                .map(|o| o.into());
        };

        // b. Let entries be set.[[SetData]].
        // c. Let numEntries be the number of elements in entries.
        // d. Repeat, while index < numEntries,
        // i. Let e be entries[index].
        // ii. Set index to index + 1.
        // iii. if e is not EMPTY, then
        let position = iterator.get(agent).position;
        let Some((e, position)) = set.entries(agent).next(position) else {
            // e. Return undefined.
            iterator.get_mut(agent).set = None;
            return create_iter_result_object(agent, Value::Undefined, true, gc).map(|o| o.into());
        };
        iterator.get_mut(agent).position = position;

        let result = match iterator.get(agent).kind {
            CollectionIteratorKind::Key => unreachable!(),
            CollectionIteratorKind::KeyAndValue => {
                // 1. If kind is KEY+VALUE, then
                //   a. Let result be CreateArrayFromList(« e, e »).
                //   b. Perform ? GeneratorYield(CreateIteratorResultObject(result, false)).
                create_array_from_list(agent, &[e, e], gc).into()
            }
            CollectionIteratorKind::Value => {
                // 2. Else,
                //   a. Assert: kind is VALUE.
                //   b. Perform ? GeneratorYield(CreateIteratorResultObject(e, false)).
                e
            }
        };
        create_iter_result_object(agent, result, false, gc).map(|o| o.into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.set_iterator_prototype();
        let iterator_prototype = intrinsics.iterator_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(2)
            .with_prototype(iterator_prototype)
            .with_builtin_function_property::<SetIteratorPrototypeNext>()
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Set_Iterator.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}
