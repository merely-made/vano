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

pub(crate) struct MapIteratorPrototype;

struct MapIteratorPrototypeNext;
impl Builtin for MapIteratorPrototypeNext {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.next;

    const LENGTH: u8 = 0;

    const BEHAVIOUR: Behaviour = Behaviour::Regular(MapIteratorPrototype::next);
}

impl MapIteratorPrototype {
    fn next<'gc>(
        agent: &mut Agent,
        this_value: Value,
        _arguments: ArgumentsList,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        let gc = gc.into_nogc();
        let this_value = this_value.bind(gc);
        // 27.5.3.2 GeneratorValidate ( generator, generatorBrand )
        // 3. If generator.[[GeneratorBrand]] is not generatorBrand, throw a TypeError exception.
        let Value::MapIterator(iterator) = this_value else {
            return Err(agent.throw_exception_with_static_message(
                ExceptionType::TypeError,
                "MapIterator expected",
                gc,
            ));
        };

        // 24.1.5.1 CreateMapIterator ( map, kind ), step 2
        // NOTE: We set `map` to None when the generator in the spec text has returned.
        let Some(map) = iterator.get(agent).map else {
            return create_iter_result_object(agent, Value::Undefined, true, gc.into_nogc())
                .map(|o| o.into());
        };

        // a. Let entries be map.[[MapData]].
        // c. Let numEntries be the number of elements in entries.
        // d. Repeat, while index < numEntries,
        // i. Let e be entries[index].
        // ii. Set index to index + 1.
        // iii. If e.[[Key]] is not EMPTY, then
        let position = iterator.get(agent).position;
        let Some(((key, value), position)) = map.entries(agent).next(position) else {
            // e. Return undefined.
            iterator.get_mut(agent).map = None;
            return create_iter_result_object(agent, Value::Undefined, true, gc).map(|o| o.into());
        };
        iterator.get_mut(agent).position = position;

        let result = match iterator.get(agent).kind {
            // 1. If kind is KEY, then
            //   a. Let result be e.[[Key]].
            CollectionIteratorKind::Key => key,
            // 2. If kind is VALUE, then
            //   a. Let result be e.[[Value]].
            CollectionIteratorKind::Value => value,
            // 3. Else,
            //   a. Assert: kind is KEY+VALUE.
            //   b. Let result be CreateArrayFromList(« e.[[Key]], e.[[Value]] »).
            CollectionIteratorKind::KeyAndValue => {
                create_array_from_list(agent, &[key, value], gc).into()
            }
        };
        // 4. Perform ? GeneratorYield(CreateIteratorResultObject(result, false)).
        create_iter_result_object(agent, result, false, gc).map(|o| o.into())
    }

    pub(crate) fn create_intrinsic(agent: &mut Agent, realm: Realm<'static>) {
        let intrinsics = agent.get_realm_record_by_id(realm).intrinsics();
        let this = intrinsics.map_iterator_prototype();
        let iterator_prototype = intrinsics.iterator_prototype();

        OrdinaryObjectBuilder::new_intrinsic_object(agent, realm, this)
            .with_property_capacity(2)
            .with_prototype(iterator_prototype)
            .with_builtin_function_property::<MapIteratorPrototypeNext>()
            .with_property(|builder| {
                builder
                    .with_key(WellKnownSymbols::ToStringTag.into())
                    .with_value_readonly(BUILTIN_STRING_MEMORY.Map_Iterator.into())
                    .with_enumerable(false)
                    .with_configurable(true)
                    .build()
            })
            .build();
    }
}
