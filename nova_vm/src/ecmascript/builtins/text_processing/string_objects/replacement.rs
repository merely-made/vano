use memchr::memchr;
use wtf8::Wtf8Buf;

use crate::{
    ecmascript::{
        Agent, ArgumentsList, ExceptionType, JsError, JsResult, Number, Object, String, Value,
        call, get, is_callable_value, to_object, to_property_key_primitive, to_string,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable, Scoped, trivially_bindable},
};

pub(crate) const MAX_STRING_BYTES: usize = (1 << 30) - 2;

pub(crate) fn throw_invalid_string_length<'gc>(
    agent: &mut Agent,
    gc: NoGcScope<'gc, '_>,
) -> JsError<'gc> {
    agent.throw_exception_with_static_message(
        ExceptionType::RangeError,
        "Invalid string length",
        gc,
    )
}

#[derive(Clone)]
pub(crate) enum Replacer<'scope> {
    Function(Scoped<'scope, Value<'static>>),
    Template(Scoped<'scope, String<'static>>),
}

trivially_bindable!(Replacer<'_>);

pub(crate) struct Replaced<'a, 'scope> {
    pub(crate) string: &'a Scoped<'scope, String<'static>>,
    pub(crate) matched: &'a Scoped<'scope, String<'static>>,
    pub(crate) position: usize,
    pub(crate) captures: &'a [Option<Scoped<'scope, String<'static>>>],
    pub(crate) named_captures: Option<Scoped<'scope, Value<'static>>>,
}

impl<'scope> Replacer<'scope> {
    pub(crate) fn new<'gc>(
        agent: &mut Agent,
        value: Scoped<'scope, Value<'static>>,
        mut gc: GcScope<'gc, 'scope>,
    ) -> JsResult<'gc, Self> {
        if is_callable_value(agent, value.get(agent), gc.nogc()) {
            return Ok(Self::Function(value));
        }
        let template = to_string(agent, value.get(agent), gc.reborrow()).unbind()?;
        Ok(Self::Template(template.scope(agent, gc.nogc())))
    }

    pub(crate) fn push_replacement<'gc>(
        &self,
        agent: &mut Agent,
        result: &mut Wtf8Buf,
        replaced: Replaced<'_, 'scope>,
        mut gc: GcScope<'gc, 'scope>,
    ) -> JsResult<'gc, ()> {
        if result.len() > MAX_STRING_BYTES {
            return Err(throw_invalid_string_length(agent, gc.into_nogc()));
        }
        let function = match self {
            Self::Function(function) => function,
            Self::Template(template) => {
                let named_captures = match &replaced.named_captures {
                    Some(value) => {
                        let object = to_object(agent, value.get(agent), gc.nogc()).unbind()?;
                        Some(object.scope(agent, gc.nogc()))
                    }
                    None => None,
                };
                return push_substitution(agent, result, template, replaced, named_captures, gc);
            }
        };
        let mut arguments: Vec<Value<'static>> = Vec::with_capacity(replaced.captures.len() + 4);
        arguments.push(replaced.matched.get(agent).into());
        for capture in replaced.captures {
            arguments.push(
                capture
                    .as_ref()
                    .map_or(Value::Undefined, |capture| capture.get(agent).into()),
            );
        }
        arguments.push(Number::try_from(replaced.position).unwrap().into());
        arguments.push(replaced.string.get(agent).into());
        if let Some(named_captures) = &replaced.named_captures {
            arguments.push(named_captures.get(agent));
        }
        let replacement = call(
            agent,
            function.get(agent),
            Value::Undefined,
            Some(ArgumentsList::from_mut_slice(&mut arguments)),
            gc.reborrow(),
        )
        .unbind()?;
        let replacement = to_string(agent, replacement, gc.reborrow())
            .unbind()?
            .bind(gc.into_nogc());
        result.push_wtf8(replacement.as_wtf8_(agent));
        Ok(())
    }
}

fn push_substitution<'gc, 'scope>(
    agent: &mut Agent,
    result: &mut Wtf8Buf,
    template: &Scoped<'scope, String<'static>>,
    replaced: Replaced<'_, 'scope>,
    named_captures: Option<Scoped<'scope, Object<'static>>>,
    mut gc: GcScope<'gc, 'scope>,
) -> JsResult<'gc, ()> {
    let Replaced {
        string,
        matched,
        position,
        captures,
        ..
    } = replaced;
    let mut offset = 0;
    loop {
        if result.len() > MAX_STRING_BYTES {
            return Err(throw_invalid_string_length(agent, gc.into_nogc()));
        }
        let template = template.get(agent);
        let text = template.as_wtf8_(agent);
        let bytes = template.as_bytes_(agent);
        let Some(dollar) = memchr(b'$', &bytes[offset..]).map(|found| offset + found) else {
            result.push_wtf8(text.slice_from(offset));
            return Ok(());
        };
        result.push_wtf8(text.slice(offset, dollar));
        offset = dollar + 2;
        match bytes.get(dollar + 1).copied() {
            Some(b'$') => result.push_char('$'),
            Some(b'`') => string.get(agent).push_range_(agent, result, 0..position),
            Some(b'&') => result.push_wtf8(matched.get(agent).as_wtf8_(agent)),
            Some(b'\'') => {
                let string = string.get(agent);
                let length = string.utf16_len_(agent);
                let tail = position.saturating_add(matched.get(agent).utf16_len_(agent));
                string.push_range_(agent, result, tail.min(length)..length);
            }
            Some(first @ b'0'..=b'9') => {
                let mut index = usize::from(first - b'0');
                if let Some(second @ b'0'..=b'9') = bytes.get(dollar + 2) {
                    let both = index * 10 + usize::from(second - b'0');
                    if both <= captures.len() {
                        index = both;
                        offset += 1;
                    }
                }
                match index.checked_sub(1).and_then(|index| captures.get(index)) {
                    Some(Some(capture)) => result.push_wtf8(capture.get(agent).as_wtf8_(agent)),
                    Some(None) => {}
                    None => result.push_wtf8(text.slice(dollar, offset)),
                }
            }
            Some(b'<') => {
                let group_end = memchr(b'>', &bytes[offset..]).map(|found| offset + found);
                let (Some(named_captures), Some(group_end)) = (&named_captures, group_end) else {
                    result.push_str("$<");
                    continue;
                };
                let mut name = Wtf8Buf::with_capacity(group_end - offset);
                name.push_wtf8(text.slice(offset, group_end));
                offset = group_end + 1;
                let name = String::from_wtf8_buf(agent, name, gc.nogc());
                let name = to_property_key_primitive(agent, name.into(), gc.nogc()).unbind();
                let capture =
                    get(agent, named_captures.get(agent), name, gc.reborrow()).unbind()?;
                if !capture.is_undefined() {
                    let capture = to_string(agent, capture, gc.reborrow())
                        .unbind()?
                        .bind(gc.nogc());
                    result.push_wtf8(capture.as_wtf8_(agent));
                }
            }
            _ => {
                result.push_char('$');
                offset = dollar + 1;
            }
        }
    }
}
