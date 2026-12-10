// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the walk reads from the realm: the intrinsics captured before any script ran, the class
//! ids of the ordinary kinds and the kind of a value.

use rquickjs::function::{Constructor, This};
use rquickjs::prelude::IntoArgs;
use rquickjs::{Array, Ctx, Exception, FromJs, Function, Object, Result as JsResult, Value};

use crate::buffer_source::{shared_class, store};
use crate::quickjs::{
    TYPED_ARRAY_NAMES, ValueExt, class_id, is_array_buffer, is_data_view, typed_array_name,
};
use crate::vault::vault;

/// The vault key of the captured intrinsics.
const KEY: &str = "structured-clone";

/// The names of the error constructors a clone may take.
pub(super) const ERRORS: [&str; 7] = [
    "Error",
    "EvalError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "TypeError",
    "URIError",
];

/// Reads the intrinsics before any script runs.
const INTRINSICS_JS: &str = r"
    (errorNames, typedNames) => {
        const get = (object, key) => Object.getOwnPropertyDescriptor(object, key).get;
        const typed = Object.getPrototypeOf(Uint8Array.prototype);
        const pick = (names) => {
            const out = { __proto__: null };
            for (const name of names) {
                out[name] = globalThis[name];
            }
            return out;
        };
        const flags = {
            __proto__: null,
            d: get(RegExp.prototype, 'hasIndices'),
            g: get(RegExp.prototype, 'global'),
            i: get(RegExp.prototype, 'ignoreCase'),
            m: get(RegExp.prototype, 'multiline'),
            s: get(RegExp.prototype, 'dotAll'),
            u: get(RegExp.prototype, 'unicode'),
            v: get(RegExp.prototype, 'unicodeSets'),
            y: get(RegExp.prototype, 'sticky'),
        };
        return {
            __proto__: null,
            Object,
            Map,
            Set,
            Date,
            RegExp,
            ArrayBuffer,
            DataView,
            DOMException,
            errors: pick(errorNames),
            typed: pick(typedNames),
            mapForEach: Map.prototype.forEach,
            mapSet: Map.prototype.set,
            mapGet: Map.prototype.get,
            setForEach: Set.prototype.forEach,
            setAdd: Set.prototype.add,
            numberValueOf: Number.prototype.valueOf,
            stringValueOf: String.prototype.valueOf,
            booleanValueOf: Boolean.prototype.valueOf,
            bigintValueOf: BigInt.prototype.valueOf,
            dateGetTime: Date.prototype.getTime,
            regexpSource: get(RegExp.prototype, 'source'),
            regexpFlags: flags,
            domName: get(DOMException.prototype, 'name'),
            domMessage: get(DOMException.prototype, 'message'),
            errorStack: get(Error.prototype, 'stack'),
            resize: ArrayBuffer.prototype.resize,
            byteLength: get(ArrayBuffer.prototype, 'byteLength'),
            maxByteLength: get(ArrayBuffer.prototype, 'maxByteLength'),
            typedLength: get(typed, 'length'),
            typedOffset: get(typed, 'byteOffset'),
            samples: {
                __proto__: null,
                ordinary: {},
                number: new Number(0),
                string: new String(''),
                boolean: new Boolean(false),
                bigint: Object(0n),
                dom: new DOMException(),
                plain: new DOMRect(),
            },
        };
    }
    ";

/// An array of `names`.
fn names<'js>(ctx: &Ctx<'js>, names: &[&str]) -> JsResult<Array<'js>> {
    let array = Array::new(ctx.clone())?;
    for (index, name) in names.iter().enumerate() {
        array.set(index, *name)?;
    }
    Ok(array)
}

/// The class ids of the kinds the walk tells apart by class.
#[derive(Clone, Copy)]
pub(super) struct Ids {
    ordinary: u32,
    number: u32,
    string: u32,
    boolean: u32,
    bigint: u32,
    dom: u32,
    plain: u32,
    shared: u32,
}

/// The kinds of value the walk tells apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Proxy,
    Function,
    Boxed,
    Date,
    RegExp,
    Buffer,
    Shared,
    View,
    Map,
    Set,
    Error,
    DomException,
    Rect,
    Blob,
    Array,
    Ordinary,
    Refused,
}

/// The intrinsics object of a realm and the class ids.
pub(super) struct Toolkit<'js> {
    object: Object<'js>,
    ids: Ids,
}

/// Captures the intrinsics of `ctx`'s realm and keeps them in the vault.
///
/// # Errors
///
/// Returns an error if the realm lacks an intrinsic or has no vault.
pub(crate) fn install(ctx: &Ctx<'_>) -> JsResult<()> {
    let build: Function = ctx.eval(INTRINSICS_JS)?;
    let object: Object = build.call((names(ctx, &ERRORS)?, names(ctx, &TYPED_ARRAY_NAMES)?))?;
    let samples: Object = object.get("samples")?;
    let id = |key: &str| -> JsResult<u32> { Ok(class_id(&samples.get::<_, Value>(key)?)) };
    let ids = Object::new(ctx.clone())?;
    for key in [
        "ordinary", "number", "string", "boolean", "bigint", "dom", "plain",
    ] {
        ids.set(key, id(key)?)?;
    }
    object.set("ids", ids)?;
    object.remove("samples")?;
    vault(ctx)?.set(KEY, object)
}

impl<'js> Toolkit<'js> {
    /// The toolkit of `ctx`'s realm.
    ///
    /// # Errors
    ///
    /// Returns a `TypeError` if the realm has no stored state.
    pub(super) fn load(ctx: &Ctx<'js>) -> JsResult<Self> {
        let object: Object = vault(ctx)?.get::<_, Option<Object>>(KEY)?.ok_or_else(|| {
            Exception::throw_type(ctx, "no structuredClone state is stored. install it first")
        })?;
        let ids: Object = object.get("ids")?;
        let id = |key: &str| ids.get::<_, u32>(key);
        let ids = Ids {
            ordinary: id("ordinary")?,
            number: id("number")?,
            string: id("string")?,
            boolean: id("boolean")?,
            bigint: id("bigint")?,
            dom: id("dom")?,
            plain: id("plain")?,
            shared: shared_class(&store(ctx)?)?,
        };
        Ok(Self { object, ids })
    }

    /// The captured value `key`.
    pub(super) fn get<T: FromJs<'js>>(&self, key: &str) -> JsResult<T> {
        self.object.get(key)
    }

    /// The captured value `name` of the group `group`.
    pub(super) fn member<T: FromJs<'js>>(&self, group: &str, name: &str) -> JsResult<T> {
        self.object.get::<_, Object>(group)?.get(name)
    }

    /// Calls the captured function `key` with `args`, which start with the `This` of the call.
    pub(super) fn call<A: IntoArgs<'js>, R: FromJs<'js>>(&self, key: &str, args: A) -> JsResult<R> {
        self.get::<Function>(key)?.call(args)
    }

    /// Calls the captured getter `key` of the group `group` on `this`.
    pub(super) fn call_member<R: FromJs<'js>>(
        &self,
        group: &str,
        name: &str,
        this: &Value<'js>,
    ) -> JsResult<R> {
        self.member::<Function>(group, name)?
            .call((This(this.clone()),))
    }

    /// Builds an object with the captured constructor `key`.
    pub(super) fn construct<A: IntoArgs<'js>>(&self, key: &str, args: A) -> JsResult<Object<'js>> {
        self.get::<Constructor>(key)?.construct(args)
    }

    /// Builds an object with the constructor `name` of the group `group`.
    pub(super) fn construct_member<A: IntoArgs<'js>>(
        &self,
        group: &str,
        name: &str,
        args: A,
    ) -> JsResult<Object<'js>> {
        self.member::<Constructor>(group, name)?.construct(args)
    }

    /// The kind of the object `object`. The first test that holds decides: a proxy, a function, an
    /// array, an error, then the class of the object.
    pub(super) fn kind_of(&self, object: &Object<'js>) -> Kind {
        let ids = &self.ids;
        let value = object.as_value();
        if value.is_proxy() {
            return Kind::Proxy;
        }
        if value.is_function() {
            return Kind::Function;
        }
        if value.is_array() {
            return Kind::Array;
        }
        if value.is_error() {
            return Kind::Error;
        }
        let class = class_id(value);
        if class == ids.dom {
            return Kind::DomException;
        }
        // The classes whose instances hold plain Rust data share one class id.
        if class == ids.plain && crate::geometry::is_rect(value) {
            return Kind::Rect;
        }
        if class == ids.plain && crate::blob::is_blob(value) {
            return Kind::Blob;
        }
        if [ids.number, ids.string, ids.boolean, ids.bigint].contains(&class) {
            return Kind::Boxed;
        }
        if value.is_date() {
            return Kind::Date;
        }
        if value.is_reg_exp() {
            return Kind::RegExp;
        }
        if value.is_map() {
            return Kind::Map;
        }
        if value.is_set() {
            return Kind::Set;
        }
        if is_array_buffer(value) {
            return Kind::Buffer;
        }
        if class == ids.shared {
            return Kind::Shared;
        }
        if typed_array_name(value).is_some() || is_data_view(value) {
            return Kind::View;
        }
        if class == ids.ordinary {
            return Kind::Ordinary;
        }
        Kind::Refused
    }

    /// The boxed kind's `valueOf` key.
    pub(super) fn value_of_key(&self, value: &Value<'js>) -> &'static str {
        let class = class_id(value);
        if class == self.ids.number {
            "numberValueOf"
        } else if class == self.ids.string {
            "stringValueOf"
        } else if class == self.ids.boolean {
            "booleanValueOf"
        } else {
            "bigintValueOf"
        }
    }
}
