// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A class whose instances answer own properties from Rust.
//!
//! `rquickjs::class::JsClass` in exotic mode installs `has_property` and leaves
//! `define_own_property` unset. This class sets the four own-property callbacks only, so
//! `QuickJS` runs its ordinary `get`, `set` and `has` over them: the prototype chain, with the
//! receiver, serves every key the object does not have.

use std::any::Any;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;

use rquickjs::class::PropertyDescriptor;
use rquickjs::{Atom, Ctx, Error, Exception, JsLifetime, Object, Result, Value, qjs};

/// The own properties that the instances of a class answer beside their ordinary ones. An
/// implementor is the data of one instance and holds no JS value.
///
/// Each key is a string or a symbol. A key is asked about only when the object has no ordinary
/// property of that name. A panic in a method becomes a JS exception.
pub trait OwnProperties: 'static {
    /// The descriptor of the property `key`, or `None` when the instance does not answer it.
    ///
    /// # Errors
    ///
    /// Returns the exception to throw.
    fn get_own_property<'js>(
        &self,
        object: &Object<'js>,
        key: &Value<'js>,
    ) -> Result<Option<PropertyDescriptor<'js>>>;

    /// The keys of the properties that the instance answers. They follow the ordinary keys.
    ///
    /// # Errors
    ///
    /// Returns the exception to throw.
    fn own_property_names<'js>(&self, object: &Object<'js>) -> Result<Vec<Atom<'js>>>;

    /// Defines the property `key`. `data` is the value of a data descriptor and `None` for any
    /// other descriptor. `None` leaves the key to the ordinary definition, and `Some(false)`
    /// refuses it. On an instance that is not extensible, a definition without a value is refused
    /// without a call.
    ///
    /// # Errors
    ///
    /// Returns the exception to throw.
    fn define_own_property<'js>(
        &self,
        object: &Object<'js>,
        key: &Value<'js>,
        data: Option<Value<'js>>,
    ) -> Result<Option<bool>>;

    /// Deletes the property `key`. `false` refuses it, and a key the instance does not answer
    /// is `true`.
    ///
    /// # Errors
    ///
    /// Returns the exception to throw.
    fn delete_property<'js>(&self, object: &Object<'js>, key: &Value<'js>) -> Result<bool>;
}

/// The class id of `T` in one runtime.
struct ClassId<T>(qjs::JSClassID, PhantomData<fn() -> T>);

// SAFETY: a `ClassId` holds a number and no value of a runtime, so it has no lifetime to change.
unsafe impl<T: 'static> JsLifetime<'_> for ClassId<T> {
    type Changed<'to> = ClassId<T>;
}

/// A new instance of the class of `T` on `proto`, which owns `data` until it is collected.
///
/// # Errors
///
/// Returns an error if the class cannot be registered or the object cannot be made.
pub fn exotic_object<'js, T: OwnProperties>(proto: &Object<'js>, data: T) -> Result<Object<'js>> {
    let ctx = proto.ctx();
    let id = class_id_of::<T>(ctx).map_or_else(|| register::<T>(ctx), Ok)?;
    // SAFETY: the context and the prototype are live and `id` is a registered class. The call
    // returns a new reference, or the exception value, which owns nothing. `Value::from_raw`
    // takes it over.
    let object = unsafe {
        Value::from_raw(
            ctx.clone(),
            qjs::JS_NewObjectProtoClass(ctx.as_raw().as_ptr(), proto.as_value().as_raw(), id),
        )
    };
    if object.is_exception() {
        return Err(Error::Exception);
    }
    let data = Box::into_raw(Box::new(data));
    // SAFETY: the object is a fresh instance of the class and has no opaque pointer yet. The
    // finalizer of the class frees the box once.
    unsafe { qjs::JS_SetOpaque(object.as_raw(), data.cast()) };
    Object::from_value(object)
}

/// The data of `value` when it is an instance that [`exotic_object`] made for `T`.
#[must_use]
pub fn exotic_data<'a, T: OwnProperties>(value: &'a Value<'_>) -> Option<&'a T> {
    let id = class_id_of::<T>(value.ctx())?;
    // SAFETY: the call reads the class and the pointer of the value, and returns null for any
    // value of another class. The pointer is the box of a `T`, which lives as long as the
    // object, and `value` holds the object for `'a`. Nothing writes the data.
    unsafe { qjs::JS_GetOpaque(value.as_raw(), id).cast::<T>().as_ref() }
}

fn class_id_of<T: 'static>(ctx: &Ctx<'_>) -> Option<qjs::JSClassID> {
    ctx.userdata::<ClassId<T>>().map(|class| class.0)
}

/// The exotic methods of the class of `T`.
struct Methods<T>(PhantomData<T>);

impl<T: OwnProperties> Methods<T> {
    const TABLE: qjs::JSClassExoticMethods = qjs::JSClassExoticMethods {
        get_own_property: Some(get_own_property::<T>),
        get_own_property_names: Some(get_own_property_names::<T>),
        delete_property: Some(delete_property::<T>),
        define_own_property: Some(define_own_property::<T>),
        has_property: None,
        get_property: None,
        set_property: None,
    };
}

/// Registers the class of `T` in the runtime of `ctx`.
fn register<T: OwnProperties>(ctx: &Ctx<'_>) -> Result<qjs::JSClassID> {
    let mut id = 0;
    let definition = qjs::JSClassDef {
        class_name: c"HostExotic".as_ptr(),
        finalizer: Some(finalize::<T>),
        gc_mark: None,
        call: None,
        // The engine only reads the table, which is promoted to a static.
        exotic: std::ptr::from_ref(&Methods::<T>::TABLE).cast_mut(),
    };
    // SAFETY: the context is live, `id` is zero so the runtime allocates a new one, and the
    // definition is read during the call. Its exotic table is static.
    let registered = unsafe {
        let runtime = qjs::JS_GetRuntime(ctx.as_raw().as_ptr());
        qjs::JS_NewClassID(runtime, &raw mut id);
        qjs::JS_NewClass(runtime, id, &raw const definition)
    };
    if registered != 0 {
        return Err(Error::Unknown);
    }
    ctx.store_userdata(ClassId::<T>(id, PhantomData))
        .map_err(|_| Error::Unknown)?;
    Ok(id)
}

unsafe extern "C" fn finalize<T: OwnProperties>(_: *mut qjs::JSRuntime, object: qjs::JSValue) {
    // SAFETY: the engine finalizes an instance of the class of `T` once. Its opaque pointer is
    // the box `exotic_object` made, or null when the object was never given one.
    let data = unsafe { qjs::JS_GetOpaque(object, qjs::JS_GetClassID(object)) }.cast::<T>();
    if let Some(data) = NonNull::new(data) {
        // A panic of a destructor stops here, and the panic hook has reported it.
        let _: std::result::Result<(), Box<dyn Any + Send>> =
            catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: as above, the box is freed here and nowhere else.
                drop(unsafe { Box::from_raw(data.as_ptr()) });
            }));
    }
}

/// Runs `callback` for a method of the class of `T` with the data of `object`. An error or a
/// panic is thrown, and -1 returned.
///
/// # Safety
///
/// `ctx` is live and `object` is an instance of the class of `T`, as the engine passes them to an
/// exotic method.
unsafe fn method<'js, T: OwnProperties>(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValueConst,
    callback: impl FnOnce(&Ctx<'js>, &T, &Object<'js>) -> Result<i32>,
) -> i32 {
    // SAFETY: the context is live, as the caller says.
    let ctx = unsafe { Ctx::from_raw(NonNull::new_unchecked(ctx)) };
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the object is live, and `Value::from_raw` takes over the duplicate.
        let value = unsafe {
            Value::from_raw(ctx.clone(), qjs::JS_DupValue(ctx.as_raw().as_ptr(), object))
        };
        let object = Object::from_value(value)?;
        // SAFETY: the object has the class of `T`, so its pointer is null or the box of a `T`
        // that lives as long as `object` holds it.
        let data = unsafe {
            qjs::JS_GetOpaque(object.as_raw(), qjs::JS_GetClassID(object.as_raw()))
                .cast::<T>()
                .as_ref()
        };
        let data = data.ok_or(Error::Unknown)?;
        callback(&ctx, data, &object)
    }));
    match result {
        Ok(Ok(done)) => done,
        Ok(Err(Error::Exception)) => -1,
        Ok(Err(error)) => {
            let _ = Exception::throw_type(&ctx, &error.to_string());
            -1
        }
        Err(_) => {
            let _ = Exception::throw_internal(&ctx, "a property of a host object panicked");
            -1
        }
    }
}

/// The key of `atom` as a value: a string or a symbol.
///
/// # Safety
///
/// `atom` is a live atom of the runtime of `ctx`.
unsafe fn key_of<'js>(ctx: &Ctx<'js>, atom: qjs::JSAtom) -> Result<Value<'js>> {
    // SAFETY: the atom is live. The call returns a new reference or the exception value, and
    // `Value::from_raw` takes it over.
    let key = unsafe {
        Value::from_raw(
            ctx.clone(),
            qjs::JS_AtomToValue(ctx.as_raw().as_ptr(), atom),
        )
    };
    if key.is_exception() {
        return Err(Error::Exception);
    }
    Ok(key)
}

/// A new reference to `value` for the engine.
fn owned(value: &Value<'_>) -> qjs::JSValue {
    // SAFETY: the value is live, and the engine releases the duplicate.
    unsafe { qjs::JS_DupValue(value.ctx().as_raw().as_ptr(), value.as_raw()) }
}

unsafe extern "C" fn get_own_property<T: OwnProperties>(
    ctx: *mut qjs::JSContext,
    descriptor: *mut qjs::JSPropertyDescriptor,
    object: qjs::JSValueConst,
    atom: qjs::JSAtom,
) -> i32 {
    // SAFETY: the engine calls this for an instance of the class of `T` with a live atom. A
    // non-null `descriptor` is writable, and the engine releases the values written to it.
    unsafe {
        method::<T>(ctx, object, |ctx, data, object| {
            let key = key_of(ctx, atom)?;
            let Some(found) = data.get_own_property(object, &key)? else {
                return Ok(0);
            };
            if !descriptor.is_null() {
                let mut flags = 0;
                for (set, flag) in [
                    (found.configurable, qjs::JS_PROP_CONFIGURABLE),
                    (found.enumerable, qjs::JS_PROP_ENUMERABLE),
                    (found.writable && !found.is_getset, qjs::JS_PROP_WRITABLE),
                    (found.is_getset, qjs::JS_PROP_GETSET),
                ] {
                    if set {
                        flags |= flag.cast_signed();
                    }
                }
                descriptor.write(qjs::JSPropertyDescriptor {
                    flags,
                    value: owned(&found.value),
                    getter: owned(&found.getter),
                    setter: owned(&found.setter),
                });
            }
            Ok(1)
        })
    }
}

unsafe extern "C" fn get_own_property_names<T: OwnProperties>(
    ctx: *mut qjs::JSContext,
    table: *mut *mut qjs::JSPropertyEnum,
    length: *mut u32,
    object: qjs::JSValueConst,
) -> i32 {
    // SAFETY: the engine calls this for an instance of the class of `T`. `table` and `length`
    // are writable, and the engine frees the table and each atom in it.
    unsafe {
        method::<T>(ctx, object, |ctx, data, object| {
            let keys = data.own_property_names(object)?;
            let count = u32::try_from(keys.len()).map_err(|_| Error::Unknown)?;
            let bytes = keys.len().max(1) * size_of::<qjs::JSPropertyEnum>();
            let raw = ctx.as_raw().as_ptr();
            let entries = qjs::js_malloc(raw, bytes as qjs::size_t).cast::<qjs::JSPropertyEnum>();
            if entries.is_null() {
                return Err(Error::Exception);
            }
            for (index, key) in keys.iter().enumerate() {
                let atom = atom_of(ctx, key).inspect_err(|_| {
                    // Only the first `index` entries are written.
                    qjs::JS_FreePropertyEnum(raw, entries, u32::try_from(index).unwrap_or(0));
                })?;
                entries.add(index).write(qjs::JSPropertyEnum {
                    is_enumerable: true,
                    atom,
                });
            }
            table.write(entries);
            length.write(count);
            Ok(0)
        })
    }
}

/// A new reference to the atom `key` for the engine.
fn atom_of(ctx: &Ctx<'_>, key: &Atom<'_>) -> Result<qjs::JSAtom> {
    let key = key.to_value()?;
    // SAFETY: the context and the value are live. The call returns a new reference to the atom,
    // which the caller hands to the engine.
    let atom = unsafe { qjs::JS_ValueToAtom(ctx.as_raw().as_ptr(), key.as_raw()) };
    if atom == qjs::JS_ATOM_NULL {
        return Err(Error::Exception);
    }
    Ok(atom)
}

unsafe extern "C" fn define_own_property<T: OwnProperties>(
    ctx: *mut qjs::JSContext,
    this: qjs::JSValueConst,
    atom: qjs::JSAtom,
    value: qjs::JSValueConst,
    getter: qjs::JSValueConst,
    setter: qjs::JSValueConst,
    flags: i32,
) -> i32 {
    let given = flags.cast_unsigned();
    // SAFETY: the engine calls this for an instance of the class of `T` with live values and a
    // live atom, and keeps its own references to them.
    unsafe {
        method::<T>(ctx, this, |ctx, data, object| {
            // QuickJS has no hook for [[PreventExtensions]], so a freeze would otherwise write
            // `undefined` to every key.
            if given & qjs::JS_PROP_HAS_VALUE == 0
                && qjs::JS_IsExtensible(ctx.as_raw().as_ptr(), this) == 0
            {
                return refuse(ctx, atom, flags);
            }
            let key = key_of(ctx, atom)?;
            let is_data = given & (qjs::JS_PROP_HAS_VALUE | qjs::JS_PROP_HAS_WRITABLE) != 0;
            let data_value = if is_data {
                Some(Value::from_raw(
                    ctx.clone(),
                    qjs::JS_DupValue(ctx.as_raw().as_ptr(), value),
                ))
            } else {
                None
            };
            match data.define_own_property(object, &key, data_value)? {
                Some(true) => Ok(1),
                Some(false) => refuse(ctx, atom, flags),
                None => {
                    let done = qjs::JS_DefineProperty(
                        ctx.as_raw().as_ptr(),
                        this,
                        atom,
                        value,
                        getter,
                        setter,
                        (given | qjs::JS_PROP_NO_EXOTIC).cast_signed(),
                    );
                    if done < 0 {
                        return Err(Error::Exception);
                    }
                    Ok(done)
                }
            }
        })
    }
}

/// Refuses the definition of `atom` as the engine does: a `TypeError` when `flags` ask for one,
/// else 0.
///
/// # Safety
///
/// `atom` is a live atom of the runtime of `ctx`.
unsafe fn refuse(ctx: &Ctx<'_>, atom: qjs::JSAtom, flags: i32) -> Result<i32> {
    // The engine alone knows whether the running code is strict, so it refuses the same
    // definition on an object that takes none.
    let sealed = Object::new(ctx.clone())?;
    let raw = ctx.as_raw().as_ptr();
    let undefined = qjs::JS_UNDEFINED;
    // SAFETY: the context, the object and the atom are live, and `undefined` holds no
    // reference.
    let done = unsafe {
        if qjs::JS_PreventExtensions(raw, sealed.as_value().as_raw()) < 0 {
            return Err(Error::Exception);
        }
        qjs::JS_DefineProperty(
            raw,
            sealed.as_value().as_raw(),
            atom,
            undefined,
            undefined,
            undefined,
            flags | qjs::JS_PROP_NO_EXOTIC.cast_signed(),
        )
    };
    if done < 0 {
        return Err(Error::Exception);
    }
    Ok(done)
}

unsafe extern "C" fn delete_property<T: OwnProperties>(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValueConst,
    atom: qjs::JSAtom,
) -> i32 {
    // SAFETY: the engine calls this for an instance of the class of `T` with a live atom.
    unsafe {
        method::<T>(ctx, object, |ctx, data, object| {
            let key = key_of(ctx, atom)?;
            data.delete_property(object, &key).map(i32::from)
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use rquickjs::{Context, Runtime};
    use rstest::rstest;

    use super::*;

    /// Two writable indices over `values`. A dropped instance raises `dropped`.
    struct Pair {
        values: [Cell<i32>; 2],
        dropped: Rc<Cell<u32>>,
    }

    impl Drop for Pair {
        fn drop(&mut self) {
            self.dropped.set(self.dropped.get() + 1);
        }
    }

    fn index_of(key: &Value<'_>) -> Option<usize> {
        key.as_string()?.to_string().ok()?.parse().ok()
    }

    impl OwnProperties for Pair {
        fn get_own_property<'js>(
            &self,
            object: &Object<'js>,
            key: &Value<'js>,
        ) -> Result<Option<PropertyDescriptor<'js>>> {
            match key
                .as_string()
                .map(rquickjs::String::to_string)
                .transpose()?
                .as_deref()
            {
                Some("failing") => return Err(Error::Unknown),
                Some("panicking") => panic!("a method of the test type panics"),
                _ => {}
            }
            index_of(key)
                .and_then(|index| self.values.get(index))
                .map(|value| {
                    let value = Value::new_int(object.ctx().clone(), value.get());
                    Ok(PropertyDescriptor::new_value(value, true, true, true))
                })
                .transpose()
        }

        fn own_property_names<'js>(&self, object: &Object<'js>) -> Result<Vec<Atom<'js>>> {
            (0..2)
                .map(|index| Atom::from_u32(object.ctx().clone(), index))
                .collect()
        }

        fn define_own_property<'js>(
            &self,
            _: &Object<'js>,
            key: &Value<'js>,
            data: Option<Value<'js>>,
        ) -> Result<Option<bool>> {
            let Some(index) = index_of(key) else {
                return Ok(None);
            };
            let Some((slot, value)) = self.values.get(index).zip(data) else {
                return Ok(Some(false));
            };
            slot.set(value.as_int().unwrap_or(-1));
            Ok(Some(true))
        }

        fn delete_property<'js>(&self, _: &Object<'js>, key: &Value<'js>) -> Result<bool> {
            Ok(index_of(key).is_none_or(|index| index >= self.values.len()))
        }
    }

    /// The JSON of `body` run with `pair`, an instance on a prototype with the members `twice`
    /// and `mine`, and the number of instances dropped once the runtime is gone.
    fn run(body: &str) -> (String, u32) {
        let dropped = Rc::new(Cell::new(0));
        let runtime = Runtime::new().unwrap();
        let context = Context::full(&runtime).unwrap();
        let got = context.with(|ctx| {
            let proto: Object = ctx
                .eval(
                    r"
                    ({
                        get twice() { return this[0] * 2; },
                        set mine(value) { this[1] = value; },
                    })
                    ",
                )
                .unwrap();
            let pair = Pair {
                values: [Cell::new(1), Cell::new(2)],
                dropped: dropped.clone(),
            };
            let object = exotic_object(&proto, pair).unwrap();
            assert!(exotic_data::<Pair>(object.as_value()).is_some());
            assert!(exotic_data::<Pair>(proto.as_value()).is_none());
            ctx.globals().set("pair", object).unwrap();
            ctx.eval::<String, _>(format!(
                "'use strict'; JSON.stringify((() => {{ {body} }})())"
            ))
            .unwrap()
        });
        drop(context);
        drop(runtime);
        (got, dropped.get())
    }

    #[rstest]
    #[case::read("return [pair[0], pair[1], pair[2] === undefined];", "[1,2,true]")]
    #[case::has("return [0 in pair, 2 in pair, 'twice' in pair];", "[true,false,true]")]
    #[case::has_own(
        "return [Object.hasOwn(pair, '1'), Object.hasOwn(pair, '2')];",
        "[true,false]"
    )]
    #[case::keys("pair.x = 0; return Object.keys(pair);", r#"["x","0","1"]"#)]
    #[case::array_method(
        "return Array.prototype.map.call({ 0: 0, __proto__: pair, length: 2 }, (v) => v);",
        "[0,2]"
    )]
    #[case::inherited_accessors("pair.mine = 7; return [pair.twice, pair[1]];", "[2,7]")]
    #[case::string_and_symbol_expandos(
        "const s = Symbol('0'); pair.a = 'b'; pair[s] = 3; return [pair.a, pair[s], pair[0]];",
        r#"["b",3,1]"#
    )]
    #[case::write_of_an_index("pair[0] = 5; return pair[0];", "5")]
    #[case::write_of_a_missing_index(
        "try { pair[9] = 5; } catch (e) { return [e.name, 9 in pair]; }",
        "[\"TypeError\",false]"
    )]
    #[case::define_of_an_index(
        "Object.defineProperty(pair, '1', { value: 8 }); return pair[1];",
        "8"
    )]
    #[case::define_of_another_key(
        "Object.defineProperty(pair, 'k', { value: 8 }); return [pair.k, Object.keys(pair)];",
        r#"[8,["0","1"]]"#
    )]
    #[case::define_of_a_new_key_on_a_non_extensible_instance(
        "Object.preventExtensions(pair); try { Object.defineProperty(pair, 'k', { value: 1 }); } catch (e) { return [e.name, 'k' in pair]; }",
        r#"["TypeError",false]"#
    )]
    #[case::accessor_on_an_index(
        "try { Object.defineProperty(pair, '0', { get: () => 9 }); } catch (e) { return [e.name, pair[0]]; }",
        r#"["TypeError",1]"#
    )]
    #[case::delete(
        "pair.a = 1; return [Reflect.deleteProperty(pair, '0'), delete pair[5], delete pair.a, 'a' in pair];",
        "[false,true,true,false]"
    )]
    #[case::freeze(
        "try { Object.freeze(pair); } catch (e) { const got = [e.name, pair[0], pair[1]]; pair[0] = 5; return [...got, pair[0]]; }",
        r#"["TypeError",1,2,5]"#
    )]
    #[case::error_of_a_method(
        "try { pair.failing; } catch (e) { return e.name; }",
        r#""TypeError""#
    )]
    #[case::panic_of_a_method(
        "try { pair.panicking; } catch (e) { return [e.name, pair[0]]; }",
        r#"["InternalError",1]"#
    )]
    fn an_instance_behaves_as_an_object_with_the_own_properties_of_its_class(
        #[case] body: &str,
        #[case] expected: &str,
    ) {
        let (got, dropped) = run(body);

        assert_eq!(got, expected);
        assert_eq!(dropped, 1);
    }
}
