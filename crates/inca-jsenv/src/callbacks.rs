// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The callback table: the functions a script registered, kept in the vault under ids.

use rquickjs::{Ctx, Function, Object, Result as JsResult, Value};

use crate::vault::vault;

/// The vault key of the table of strong entries.
const TABLE: &str = "callbacks";
/// The vault key of the table of weak entries.
const WEAK: &str = "weakCallbacks";
/// The vault key of the helper that makes and reads a weak reference.
const WEAK_HELPER: &str = "weakHelper";
/// The vault key of the id the next [`store`] hands out.
const NEXT: &str = "nextCallback";
/// The last id [`store`] returns. A script reads an id as `id | 0`, which keeps every id up to
/// this one.
pub const LAST_ID: u32 = 0x7fff_ffff;

/// Makes the helper. The functions bind the built-ins once, so no call of the helper reads a
/// property that a script can replace.
const HELPER_JS: &str = r"
    (() => {
        const Weak = WeakRef;
        const deref = WeakRef.prototype.deref;
        const apply = Reflect.apply;
        return Object.freeze({
            __proto__: null,
            make: (value) => new Weak(value),
            read: (ref) => apply(deref, ref, []),
        });
    })()
    ";

/// The tables of one realm.
pub struct Table<'js> {
    strong: Object<'js>,
    weak: Object<'js>,
    read: Function<'js>,
}

/// Creates the empty tables and starts the ids at 1.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub(crate) fn install(ctx: &Ctx<'_>) -> JsResult<()> {
    let vault = vault(ctx)?;
    vault.set(TABLE, empty(ctx)?)?;
    vault.set(WEAK, empty(ctx)?)?;
    vault.set(WEAK_HELPER, ctx.eval::<Object, _>(HELPER_JS)?)?;
    vault.set(NEXT, 1)
}

/// An object with no prototype.
fn empty<'js>(ctx: &Ctx<'js>) -> JsResult<Object<'js>> {
    let table = Object::new(ctx.clone())?;
    table.set_prototype(None)?;
    Ok(table)
}

/// Sets the allocator so that the next [`store`] finds no id left.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
#[cfg(any(test, feature = "test-support"))]
pub fn exhaust_ids(ctx: &Ctx<'_>) -> JsResult<()> {
    vault(ctx)?.set(NEXT, LAST_ID + 1)
}

/// Takes the next id, `None` after the id [`LAST_ID`].
fn next_id(vault: &Object<'_>) -> JsResult<Option<u32>> {
    let next: i64 = vault.get(NEXT)?;
    let Some(id) = u32::try_from(next).ok().filter(|&id| id <= LAST_ID) else {
        return Ok(None);
    };
    vault.set(NEXT, next + 1)?;
    Ok(Some(id))
}

/// Stores `value` under the next id and returns it. Ids start at 1 and are never reused in one
/// context. `None` after the id [`LAST_ID`].
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub fn store<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> JsResult<Option<u32>> {
    let vault = vault(ctx)?;
    let Some(id) = next_id(&vault)? else {
        return Ok(None);
    };
    vault.get::<_, Object>(TABLE)?.set(id, value)?;
    Ok(Some(id))
}

/// Stores a weak reference to `value` under the next id of the allocator [`store`] uses, and
/// returns it. The entry reads as long as the engine keeps `value` alive. `None` after the id
/// [`LAST_ID`].
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub fn store_weak<'js>(ctx: &Ctx<'js>, value: Object<'js>) -> JsResult<Option<u32>> {
    let vault = vault(ctx)?;
    let Some(id) = next_id(&vault)? else {
        return Ok(None);
    };
    let reference: Value = vault
        .get::<_, Object>(WEAK_HELPER)?
        .get::<_, Function>("make")?
        .call((value,))?;
    vault.get::<_, Object>(WEAK)?.set(id, reference)?;
    Ok(Some(id))
}

/// The value stored under `id`, or `None` for an id that was never stored, was released, or
/// whose weak entry was collected.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub fn get<'js>(ctx: &Ctx<'js>, id: u32) -> JsResult<Option<Value<'js>>> {
    get_in(&table(ctx)?, id)
}

/// The tables, for a caller that reads several ids in one call with [`get_in`].
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub fn table<'js>(ctx: &Ctx<'js>) -> JsResult<Table<'js>> {
    let vault = vault(ctx)?;
    Ok(Table {
        strong: vault.get(TABLE)?,
        weak: vault.get(WEAK)?,
        read: vault.get::<_, Object>(WEAK_HELPER)?.get("read")?,
    })
}

/// The value `table` holds under `id`, as [`get`] returns it.
///
/// # Errors
///
/// Returns an error if `table` throws on the read.
pub fn get_in<'js>(table: &Table<'js>, id: u32) -> JsResult<Option<Value<'js>>> {
    let value: Value = table.strong.get(id)?;
    if !value.is_undefined() {
        return Ok(Some(value));
    }
    let reference: Value = table.weak.get(id)?;
    if reference.is_undefined() {
        return Ok(None);
    }
    let value: Value = table.read.call((reference,))?;
    Ok((!value.is_undefined()).then_some(value))
}

/// Drops the values stored under `ids`, strong and weak alike. An id nothing holds does nothing.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub fn release(ctx: &Ctx<'_>, ids: &[u32]) -> JsResult<()> {
    let table = table(ctx)?;
    ids.iter().try_for_each(|&id| {
        table.strong.remove(id)?;
        table.weak.remove(id)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Engine;

    /// The id `store` returns for a number.
    fn stored(engine: &Engine, n: i32) -> Option<u32> {
        engine.with(|ctx| store(&ctx, Value::new_int(ctx.clone(), n)).unwrap())
    }

    #[test]
    fn ids_rise_from_one_and_are_unique() {
        let engine = Engine::new().unwrap();

        let ids = [stored(&engine, 0), stored(&engine, 0), stored(&engine, 0)];

        assert_eq!(ids, [Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn a_released_id_returns_nothing() {
        let engine = Engine::new().unwrap();
        let id = stored(&engine, 7).unwrap();

        engine.with(|ctx| release(&ctx, &[id]).unwrap());

        assert!(engine.with(|ctx| get(&ctx, id).unwrap().is_none()));
    }

    #[test]
    fn a_released_id_is_not_reused() {
        let engine = Engine::new().unwrap();
        let id = stored(&engine, 7).unwrap();

        engine.with(|ctx| release(&ctx, &[id]).unwrap());

        assert_eq!(stored(&engine, 8), Some(id + 1));
    }

    #[test]
    fn releasing_an_unknown_id_does_nothing() {
        let engine = Engine::new().unwrap();
        let id = stored(&engine, 7).unwrap();

        engine.with(|ctx| release(&ctx, &[99]).unwrap());

        assert!(engine.with(|ctx| get(&ctx, id).unwrap().is_some()));
    }

    #[test]
    fn a_stored_value_comes_back() {
        let engine = Engine::new().unwrap();
        let id = stored(&engine, 7).unwrap();

        assert_eq!(
            engine.with(|ctx| get(&ctx, id).unwrap().unwrap().as_int()),
            Some(7)
        );
    }

    #[test]
    fn the_last_id_is_stored() {
        let engine = Engine::new().unwrap();
        engine.with(|ctx| vault(&ctx).unwrap().set(NEXT, LAST_ID).unwrap());

        assert_eq!(stored(&engine, 1), Some(LAST_ID));
    }

    #[test]
    fn store_after_the_last_id_returns_none() {
        let engine = Engine::new().unwrap();
        engine.with(|ctx| vault(&ctx).unwrap().set(NEXT, LAST_ID + 1).unwrap());

        assert_eq!(stored(&engine, 2), None);
    }

    #[test]
    fn store_after_the_last_id_stores_nothing() {
        let engine = Engine::new().unwrap();
        engine.with(|ctx| vault(&ctx).unwrap().set(NEXT, LAST_ID + 1).unwrap());
        stored(&engine, 2);

        let entries: u32 = engine.with(|ctx| {
            let table: Object = vault(&ctx).unwrap().get(TABLE).unwrap();
            table.keys::<String>().count().try_into().unwrap()
        });
        assert_eq!(entries, 0);
    }

    #[test]
    fn no_global_names_the_table() {
        let engine = Engine::new().unwrap();
        stored(&engine, 7);

        let reachable: bool = engine
            .eval(
                r"
                Object.getOwnPropertyNames(globalThis).some((name) => {
                    const value = globalThis[name];
                    return value !== null && typeof value === 'object' && value[1] === 7;
                });
                ",
            )
            .unwrap();

        assert!(!reachable);
    }

    #[test]
    fn a_new_engine_starts_at_one() {
        let first = Engine::new().unwrap();
        stored(&first, 0);
        stored(&first, 0);
        let second = Engine::new().unwrap();

        assert_eq!(stored(&second, 0), Some(1));
    }

    /// The id `store_weak` returns for the function `() => n`, which nothing else holds.
    fn stored_weak(engine: &Engine, n: i32) -> Option<u32> {
        engine.with(|ctx| {
            let function: Object = ctx.eval(format!("() => {n}")).unwrap();
            store_weak(&ctx, function).unwrap()
        })
    }

    /// The result of calling the object under `id`, `None` when nothing is stored there.
    fn called(engine: &Engine, id: u32) -> Option<i32> {
        engine.with(|ctx| {
            let function = get(&ctx, id).unwrap()?.into_function()?;
            Some(function.call::<_, i32>(()).unwrap())
        })
    }

    fn collect(engine: &Engine) {
        engine.with(|ctx| ctx.run_gc());
    }

    #[test]
    fn a_weak_entry_gives_its_object_while_the_object_lives() {
        let engine = Engine::new().unwrap();
        engine.eval::<()>("globalThis.kept = () => 5;").unwrap();
        let id = engine.with(|ctx| {
            let kept: Object = ctx.globals().get("kept").unwrap();
            store_weak(&ctx, kept).unwrap().unwrap()
        });

        collect(&engine);

        assert_eq!(called(&engine, id), Some(5));
    }

    #[test]
    fn a_weak_entry_gives_none_after_its_object_is_collected() {
        let engine = Engine::new().unwrap();
        let id = stored_weak(&engine, 5).unwrap();

        collect(&engine);

        assert_eq!(called(&engine, id), None);
    }

    #[test]
    fn strong_and_weak_entries_share_one_allocator() {
        let engine = Engine::new().unwrap();

        let ids = [
            stored(&engine, 0),
            stored_weak(&engine, 0),
            stored(&engine, 0),
            stored_weak(&engine, 0),
        ];

        assert_eq!(ids, [Some(1), Some(2), Some(3), Some(4)]);
    }

    #[test]
    fn store_weak_after_the_last_id_returns_none() {
        let engine = Engine::new().unwrap();
        engine.with(|ctx| exhaust_ids(&ctx).unwrap());

        assert_eq!(stored_weak(&engine, 2), None);
    }

    #[test]
    fn release_drops_a_weak_entry() {
        let engine = Engine::new().unwrap();
        engine.eval::<()>("globalThis.kept = () => 5;").unwrap();
        let id = engine.with(|ctx| {
            let kept: Object = ctx.globals().get("kept").unwrap();
            store_weak(&ctx, kept).unwrap().unwrap()
        });

        engine.with(|ctx| release(&ctx, &[id]).unwrap());

        assert_eq!(called(&engine, id), None);
    }

    #[test]
    fn get_in_gives_none_for_an_id_in_neither_table() {
        let engine = Engine::new().unwrap();

        assert!(engine.with(|ctx| get(&ctx, 99).unwrap().is_none()));
    }

    #[test]
    fn a_weak_entry_reads_after_the_script_replaced_weakref() {
        let engine = Engine::new().unwrap();
        engine.eval::<()>("globalThis.kept = () => 5;").unwrap();
        engine
            .eval::<()>(
                r"
                const original = WeakRef;
                globalThis.WeakRef = class {};
                original.prototype.deref = () => undefined;
                ",
            )
            .unwrap();
        let id = engine.with(|ctx| {
            let kept: Object = ctx.globals().get("kept").unwrap();
            store_weak(&ctx, kept).unwrap().unwrap()
        });

        assert_eq!(called(&engine, id), Some(5));
    }
}
