// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ## [Legacy RegExp Features in JavaScript](https://github.com/tc39/proposal-regexp-legacy-features)
//!
//! The parts of the last match are properties of %RegExp%, `RegExp.$1` for
//! example.

use core::ops::Range;

use super::RegExp;
use crate::{
    ecmascript::{
        Agent, ArgumentsList, BUILTIN_STRING_MEMORY, Behaviour, Builtin, BuiltinGetter,
        ExceptionType, Function, JsResult, PropertyKey, Realm, String, Value, to_string,
    },
    engine::{Bindable, GcScope, NoGcScope, bindable_handle},
    heap::{ArenaAccess, ArenaAccessMut, CompactionLists, HeapMarkAndSweep, WorkQueues},
};

/// Where a RegExp object comes from.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct RegExpOrigin<'a> {
    /// ### \[\[Realm]]
    ///
    /// `None` until RegExpAlloc has set it.
    realm: Option<Realm<'a>>,
    /// ### \[\[LegacyFeaturesEnabled]]
    ///
    /// Objects that %RegExp% itself has created have the legacy features,
    /// those of its subclasses don't.
    legacy_features_enabled: bool,
}

impl RegExpOrigin<'_> {
    /// The steps that the proposal adds to RegExpAlloc.
    pub(super) fn new(agent: &Agent, new_target_is_reg_exp: bool) -> Self {
        Self {
            // 2. Let thisRealm be the current Realm Record.
            // 3. Set the value of obj's [[Realm]] internal slot to thisRealm.
            realm: Some(agent.current_realm_id_internal()),
            // 4. If SameValue(newTarget, thisRealm.[[Intrinsics]].[[%RegExp%]]) is true, then
            //    a. Set the value of obj's [[LegacyFeaturesEnabled]] internal slot to true.
            // 5. Else,
            //    a. Set the value of obj's [[LegacyFeaturesEnabled]] internal slot to false.
            legacy_features_enabled: new_target_is_reg_exp,
        }
    }
}

bindable_handle!(RegExpOrigin);

impl HeapMarkAndSweep for RegExpOrigin<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        self.realm.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        self.realm.sweep_values(compactions);
    }
}

/// The legacy static properties of a realm's %RegExp%.
#[derive(Debug, Clone)]
pub(crate) struct RegExpStatics<'a> {
    /// ### \[\[RegExpInput]]
    input: Option<String<'a>>,
    /// The other internal slots are parts of the last match. `None` stands for
    /// the value empty in all of them.
    last_match: Option<LastMatch<'a>>,
}

#[derive(Debug, Clone)]
struct LastMatch<'a> {
    text: String<'a>,
    range: Range<u32>,
    last_paren: Range<u32>,
    parens: [Range<u32>; 9],
}

impl Default for RegExpStatics<'_> {
    fn default() -> Self {
        Self {
            input: Some(String::EMPTY_STRING),
            last_match: Some(LastMatch {
                text: String::EMPTY_STRING,
                range: 0..0,
                last_paren: 0..0,
                parens: Default::default(),
            }),
        }
    }
}

impl HeapMarkAndSweep for RegExpStatics<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        self.input.mark_values(queues);
        if let Some(last_match) = &self.last_match {
            last_match.text.mark_values(queues);
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        self.input.sweep_values(compactions);
        if let Some(last_match) = &mut self.last_match {
            last_match.text.sweep_values(compactions);
        }
    }
}

/// The steps that the proposal adds to RegExpBuiltinExec.
pub(super) fn update_legacy_static_properties(
    agent: &mut Agent,
    r: RegExp,
    s: String,
    found: &regress::Match,
) {
    let RegExpOrigin {
        realm: r_realm,
        legacy_features_enabled,
    } = r.get(agent).origin;
    // 1. Let thisRealm be the current Realm Record.
    let this_realm = agent.current_realm_id_internal();
    // 2. Let rRealm be the value of R's [[Realm]] internal slot.
    // 3. If SameValue(thisRealm, rRealm) is true, then
    if r_realm != Some(this_realm) {
        return;
    }
    let statics = &mut this_realm.get_mut(agent).reg_exp_statics;
    if !legacy_features_enabled {
        // b. Else, perform InvalidateLegacyRegExpStaticProperties(%RegExp%).
        *statics = RegExpStatics {
            input: None,
            last_match: None,
        };
        return;
    }
    // a. If the value of R's [[LegacyFeaturesEnabled]] internal slot is true, then
    //    i. Perform UpdateLegacyRegExpStaticProperties(%RegExp%, S, lastIndex, e, capturedValues).
    // Note: a string has less than 2**30 code units.
    let range = |range: &Range<usize>| range.start as u32..range.end as u32;
    let capture = |capture: Option<&Option<Range<usize>>>| {
        capture
            .and_then(|capture| capture.as_ref())
            .map_or(0..0, range)
    };
    let captures = &found.captures;
    statics.input = Some(s.unbind());
    statics.last_match = Some(LastMatch {
        text: s.unbind(),
        range: range(&found.range),
        last_paren: capture(captures.last()),
        parens: core::array::from_fn(|i| capture(captures.get(i))),
    });
}

/// ### IsLegacyRegExp
///
/// Whether `RegExp.prototype.compile` of the current realm accepts the object.
pub(crate) fn has_legacy_features(agent: &Agent, r: RegExp) -> bool {
    let RegExpOrigin {
        realm,
        legacy_features_enabled,
    } = r.get(agent).origin;
    legacy_features_enabled && realm == Some(agent.current_realm_id_internal())
}

#[derive(Clone, Copy)]
enum Part {
    Input,
    LastMatch,
    LastParen,
    LeftContext,
    RightContext,
    Paren(usize),
}

/// The first steps of GetLegacyRegExpStaticProperty and
/// SetLegacyRegExpStaticProperty.
fn require_reg_exp<'a>(
    agent: &mut Agent,
    this_value: Value,
    gc: NoGcScope<'a, '_>,
) -> JsResult<'a, ()> {
    // 1. Assert: C is an object that has an internal slot named internalSlotName.
    let c: Function = agent.current_realm_record().intrinsics().reg_exp().into();
    // 2. If SameValue(C, thisValue) is false, throw a TypeError exception.
    if Value::from(c) == this_value {
        Ok(())
    } else {
        Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "Expected this to be the RegExp constructor",
            gc,
        ))
    }
}

/// ### GetLegacyRegExpStaticProperty ( C, thisValue, internalSlotName )
fn get_legacy_static_property<'gc>(
    agent: &mut Agent,
    this_value: Value,
    part: Part,
    gc: NoGcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    require_reg_exp(agent, this_value, gc)?;
    // 3. Let val be the value of the internal slot of C named internalSlotName.
    let RegExpStatics { input, last_match } = &agent.current_realm_record().reg_exp_statics;
    let value = if let Part::Input = part {
        input.map(|input| (input, 0..input.utf16_len_(agent)))
    } else {
        last_match.as_ref().map(|last_match| {
            let LastMatch {
                text,
                range,
                last_paren,
                parens,
            } = last_match;
            let range = match part {
                Part::LastMatch => range.clone(),
                Part::LastParen => last_paren.clone(),
                Part::LeftContext => 0..range.start,
                Part::RightContext => range.end..text.utf16_len_(agent) as u32,
                Part::Paren(index) => parens[index - 1].clone(),
                Part::Input => unreachable!(),
            };
            (*text, range.start as usize..range.end as usize)
        })
    };
    // 4. If val is empty, throw a TypeError exception.
    let Some((text, range)) = value else {
        return Err(agent.throw_exception_with_static_message(
            ExceptionType::TypeError,
            "The last match was made by an instance of a subclass of RegExp",
            gc,
        ));
    };
    // 5. Return val.
    Ok(text.substring_(agent, range, gc).into())
}

/// ### SetLegacyRegExpStaticProperty ( C, thisValue, internalSlotName, val )
fn set_input<'gc>(
    agent: &mut Agent,
    this_value: Value,
    arguments: ArgumentsList,
    mut gc: GcScope<'gc, '_>,
) -> JsResult<'gc, Value<'gc>> {
    let value = arguments.get(0).bind(gc.nogc());
    require_reg_exp(agent, this_value, gc.nogc()).unbind()?;
    // 3. Let strVal be ? ToString(val).
    let value = to_string(agent, value.unbind(), gc.reborrow()).unbind()?;
    // 4. Set the value of the internal slot of C named internalSlotName to strVal.
    let realm = agent.current_realm_id_internal();
    realm.get_mut(agent).reg_exp_statics.input = Some(value);
    Ok(Value::Undefined)
}

macro_rules! legacy_getter {
    ($getter: ident, $key: expr, $name: expr, $part: expr) => {
        pub(crate) struct $getter;
        impl Builtin for $getter {
            const NAME: String<'static> = $name;
            const KEY: Option<PropertyKey<'static>> = Some($key.to_property_key());
            const LENGTH: u8 = 0;
            const BEHAVIOUR: Behaviour = Behaviour::Regular(|agent, this_value, _, gc| {
                get_legacy_static_property(agent, this_value, $part, gc.into_nogc())
            });
        }
        impl BuiltinGetter for $getter {}
    };
    ($getter: ident, $key: literal, $part: expr) => {
        legacy_getter!(
            $getter,
            String::from_small_string($key),
            String::from_small_string(concat!("get ", $key)),
            $part
        );
    };
}

pub(crate) struct RegExpSetInput;
impl Builtin for RegExpSetInput {
    const NAME: String<'static> = BUILTIN_STRING_MEMORY.set_input;
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(set_input);
}
pub(crate) struct RegExpSetDollarUnderscore;
impl Builtin for RegExpSetDollarUnderscore {
    const NAME: String<'static> = String::from_small_string("set $_");
    const LENGTH: u8 = 1;
    const BEHAVIOUR: Behaviour = Behaviour::Regular(set_input);
}
legacy_getter!(
    RegExpGetInput,
    String::from_small_string("input"),
    BUILTIN_STRING_MEMORY.get_input,
    Part::Input
);
legacy_getter!(RegExpGetDollarUnderscore, "$_", Part::Input);
legacy_getter!(
    RegExpGetLastMatch,
    BUILTIN_STRING_MEMORY.lastMatch,
    BUILTIN_STRING_MEMORY.get_lastMatch,
    Part::LastMatch
);
legacy_getter!(RegExpGetDollarAmpersand, "$&", Part::LastMatch);
legacy_getter!(
    RegExpGetLastParen,
    BUILTIN_STRING_MEMORY.lastParen,
    BUILTIN_STRING_MEMORY.get_lastParen,
    Part::LastParen
);
legacy_getter!(RegExpGetDollarPlus, "$+", Part::LastParen);
legacy_getter!(
    RegExpGetLeftContext,
    BUILTIN_STRING_MEMORY.leftContext,
    BUILTIN_STRING_MEMORY.get_leftContext,
    Part::LeftContext
);
legacy_getter!(RegExpGetDollarBacktick, "$`", Part::LeftContext);
legacy_getter!(
    RegExpGetRightContext,
    BUILTIN_STRING_MEMORY.rightContext,
    BUILTIN_STRING_MEMORY.get_rightContext,
    Part::RightContext
);
legacy_getter!(RegExpGetDollarApostrophe, "$'", Part::RightContext);
legacy_getter!(RegExpGetDollar1, "$1", Part::Paren(1));
legacy_getter!(RegExpGetDollar2, "$2", Part::Paren(2));
legacy_getter!(RegExpGetDollar3, "$3", Part::Paren(3));
legacy_getter!(RegExpGetDollar4, "$4", Part::Paren(4));
legacy_getter!(RegExpGetDollar5, "$5", Part::Paren(5));
legacy_getter!(RegExpGetDollar6, "$6", Part::Paren(6));
legacy_getter!(RegExpGetDollar7, "$7", Part::Paren(7));
legacy_getter!(RegExpGetDollar8, "$8", Part::Paren(8));
legacy_getter!(RegExpGetDollar9, "$9", Part::Paren(9));
