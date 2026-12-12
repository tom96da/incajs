// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The checks a native function makes when a script calls it: that a class constructor got `new`,
//! that a method got an instance of its class, that enough arguments came, which prototype a new
//! instance takes and that an options argument is an object.

use rquickjs::class::JsClass;
use rquickjs::convert::Coerced;
use rquickjs::function::Params;
use rquickjs::{Class, Ctx, Exception, FromJs, Object, Result as JsResult, Value};

/// The `TypeError` message of an options argument that is no object.
pub(crate) const NOT_AN_OBJECT: &str =
    "the options are not an object. pass an object or leave them out";

/// The body of the constructors that always throw a `TypeError` with `message`.
pub(crate) fn illegal_constructor<'js>(
    message: &'static str,
) -> impl Fn(Ctx<'js>) -> JsResult<Value<'js>> {
    move |ctx| Err(Exception::throw_type(&ctx, message))
}

/// The `TypeError` of the class `name` called without `new`.
#[must_use]
pub fn needs_new(ctx: &Ctx<'_>, name: &str) -> rquickjs::Error {
    let message = format!("the {name} constructor needs new. write new {name}(...)");
    Exception::throw_type(ctx, &message)
}

/// The class instance `this` is, or a `TypeError` that names the class.
///
/// # Errors
///
/// Returns a `TypeError` if `this` is not an instance of `T`.
pub fn receiver<'js, T: JsClass<'js>>(
    ctx: &Ctx<'js>,
    this: &Value<'js>,
) -> JsResult<Class<'js, T>> {
    receiver_named(ctx, this, T::NAME)
}

/// The class instance `this` is, or a `TypeError` that names the interface `name`.
///
/// # Errors
///
/// Returns a `TypeError` if `this` is not an instance of `T`.
pub fn receiver_named<'js, T: JsClass<'js>>(
    ctx: &Ctx<'js>,
    this: &Value<'js>,
    name: &str,
) -> JsResult<Class<'js, T>> {
    Class::<T>::from_value(this).map_err(|_| not_a(ctx, name))
}

/// The `TypeError` of a receiver that is no instance of the interface `name`.
pub(crate) fn not_a(ctx: &Ctx<'_>, name: &str) -> rquickjs::Error {
    wrong_receiver(ctx, &format!("{} {name}", article(name)))
}

/// The `TypeError` of a receiver that is not `wanted`, a noun phrase with its article such as
/// "an Element".
#[must_use]
pub fn wrong_receiver(ctx: &Ctx<'_>, wanted: &str) -> rquickjs::Error {
    let message = format!("the receiver is not {wanted}. call the method on an instance");
    Exception::throw_type(ctx, &message)
}

/// "an" before a name that starts with an uppercase vowel and a lowercase letter, "a" otherwise.
fn article(name: &str) -> &'static str {
    let mut letters = name.chars();
    match (letters.next(), letters.next()) {
        (Some('A' | 'E' | 'I' | 'O' | 'U'), Some(second)) if second.is_lowercase() => "an",
        _ => "a",
    }
}

/// The object of a dictionary argument: `None` for an absent, `undefined` or `null` value.
///
/// # Errors
///
/// Returns a `TypeError` if the value is any other value that is no object.
pub(crate) fn options_of<'js>(
    ctx: &Ctx<'js>,
    value: Option<Value<'js>>,
) -> JsResult<Option<Object<'js>>> {
    match value {
        Some(value) if !value.is_undefined() && !value.is_null() => value
            .into_object()
            .map(Some)
            .ok_or_else(|| Exception::throw_type(ctx, NOT_AN_OBJECT)),
        _ => Ok(None),
    }
}

/// `value` converted with `ToString`.
///
/// # Errors
///
/// Returns the error `ToString` throws, as for a `Symbol`.
pub fn text<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> JsResult<String> {
    Ok(Coerced::<String>::from_js(ctx, value.clone())?.0)
}

/// `value` converted with `ToString`, with `null` as the empty string.
///
/// # Errors
///
/// Returns the error `ToString` throws, as for a `Symbol`.
pub fn text_or_empty<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> JsResult<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    text(ctx, value)
}

/// A `TypeError` unless `args` holds `count` arguments.
///
/// # Errors
///
/// Returns a `TypeError` if `args` holds fewer than `count` arguments.
pub fn require(ctx: &Ctx<'_>, method: &str, args: &[Value<'_>], count: usize) -> JsResult<()> {
    if args.len() < count {
        let message = format!("too few arguments for {method}. pass at least {count}");
        return Err(Exception::throw_type(ctx, &message));
    }
    Ok(())
}

/// The argument at `index`, `None` when it is absent or `undefined`.
pub(crate) fn given<'a, 'js>(args: &'a [Value<'js>], index: usize) -> Option<&'a Value<'js>> {
    args.get(index).filter(|value| !value.is_undefined())
}

/// The prototype for an instance a constructor builds: the `prototype` of the constructor that
/// `new` named, so a subclass keeps its own, and `default` when that is no object.
///
/// # Errors
///
/// Returns an error if reading `prototype` throws.
pub fn new_target_prototype<'js>(
    params: &Params<'_, 'js>,
    default: Object<'js>,
) -> JsResult<Object<'js>> {
    let proto = params
        .this()
        .as_object()
        .map(|target| target.get::<_, Value>("prototype"))
        .transpose()?
        .and_then(Value::into_object);
    Ok(proto.unwrap_or(default))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use rquickjs::function::{IntoJsFunc, ParamRequirement, Params};
    use rquickjs::{Object, Result as JsResult, Value};
    use rstest::rstest;

    use super::*;
    use crate::class::{define_class, define_global};
    use crate::tests::with_realm;

    #[test]
    fn illegal_constructor_throws_its_message_as_a_type_error() {
        with_realm(|ctx| {
            let proto = Object::new(ctx.clone()).unwrap();
            let body = illegal_constructor("no widget here");
            let widget = define_class(&ctx, &proto, "Widget", 0, body).unwrap();
            define_global(&ctx, "Widget", widget).unwrap();
            let source = r"
                try {
                    new Widget();
                } catch (e) {
                    `${e.name}: ${e.message}`;
                }
                ";

            assert_eq!(
                ctx.eval::<String, _>(source).unwrap(),
                "TypeError: no widget here"
            );
        });
    }

    /// A constructor body that builds an object with the prototype `new_target_prototype` picks,
    /// with `Widget.prototype` as the default.
    struct Build;

    impl<'js> IntoJsFunc<'js, ()> for Build {
        fn param_requirements() -> ParamRequirement {
            ParamRequirement::any()
        }

        fn call<'a>(&self, params: Params<'a, 'js>) -> JsResult<Value<'js>> {
            let object = Object::new(params.ctx().clone())?;
            let widget: Object = params.ctx().globals().get("Widget")?;
            let default: Object = widget.get("prototype")?;
            object.set_prototype(Some(&new_target_prototype(&params, default)?))?;
            Ok(object.into_value())
        }
    }

    #[rstest]
    #[case::plain("String(new Widget() instanceof Widget)", "true")]
    #[case::subclass_instance(
        r"
        class Sub extends Widget {}
        String(Object.getPrototypeOf(new Sub()) === Sub.prototype)
        ",
        "true"
    )]
    #[case::subclass_prototype(
        r"
        class Sub extends Widget {
            hello() {
                return 'hi';
            }
        }
        new Sub().hello()
        ",
        "hi"
    )]
    fn new_target_prototype_takes_the_prototype_of_new_target(
        #[case] source: &str,
        #[case] expected: &str,
    ) {
        with_realm(|ctx| {
            let proto = Object::new(ctx.clone()).unwrap();
            let widget = define_class(&ctx, &proto, "Widget", 0, Build).unwrap();
            define_global(&ctx, "Widget", widget).unwrap();

            assert_eq!(ctx.eval::<String, _>(source).unwrap(), expected);
        });
    }

    #[rstest]
    #[case::null_prototype(
        r"
        const target = function () {};
        target.prototype = null;
        const r = Reflect.construct(Widget, [], target);
        "
    )]
    #[case::plain_call("const r = Widget();")]
    fn new_target_prototype_falls_back_to_the_default(#[case] source: &str) {
        with_realm(|ctx| {
            let proto = Object::new(ctx.clone()).unwrap();
            let widget = define_class(&ctx, &proto, "Widget", 0, Build).unwrap();
            define_global(&ctx, "Widget", widget).unwrap();
            let script = format!("{source}\nString(Object.getPrototypeOf(r) === Widget.prototype)");

            assert_eq!(ctx.eval::<String, _>(script).unwrap(), "true");
        });
    }
}
