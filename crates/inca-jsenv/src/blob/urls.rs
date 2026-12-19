// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The store of object URLs: one map per realm from a `blob:` URL to the data it names.

use std::collections::HashMap;

use inca_jsfence::ScopedCell;

// `BlobUrls` derives `JsLifetime`, and the map holds plain bytes and no JS value.
#[allow(clippy::disallowed_types)]
use rquickjs::JsLifetime;
use rquickjs::{Class, Ctx, Exception, Object, Result as JsResult, Value};
use url::Url;

use super::data::{BlobData, BlobInstance};
use crate::class::plain_class;
use crate::crypto::random_uuid;
use crate::vault::vault;

/// The vault key of the store.
const STORE: &str = "blobUrls";

const NOT_A_BLOB: &str = "the object is not a Blob. pass a Blob";

/// The store of object URLs. The entries are plain data, so a `Blob` can be collected while its
/// URL lives.
// `BlobUrls` holds plain bytes and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
pub(super) struct BlobUrls(pub(super) ScopedCell<HashMap<String, BlobData>>);

plain_class!(BlobUrls, "BlobUrls");

/// Puts an empty store in the vault of `ctx`'s realm. A script cannot reach it.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub(super) fn install(ctx: &Ctx<'_>) -> JsResult<()> {
    let proto = Object::new(ctx.clone())?;
    proto.set_prototype(None)?;
    let entries = ScopedCell::new(HashMap::new());
    let store = Class::instance_proto(BlobUrls(entries), proto)?;
    vault(ctx)?.set(STORE, store)
}

/// Registers the data of the `Blob` `blob` under a new `blob:` URL and returns the URL.
///
/// # Errors
///
/// Throws a `TypeError` if `blob` is no `Blob` and an `OperationError` if the system random source
/// fails.
pub(crate) fn create<'js>(ctx: &Ctx<'js>, blob: &Value<'js>) -> JsResult<String> {
    let data = Class::<BlobInstance>::from_value(blob)
        .map_err(|_| Exception::throw_type(ctx, NOT_A_BLOB))?
        .borrow()
        .0
        .clone();
    let url = format!("blob:null/{}", random_uuid(ctx)?);
    store(ctx)?.borrow().0.with_mut(
        |entries, (url, data)| {
            entries.insert(url, data);
        },
        (url.clone(), data),
    );
    Ok(url)
}

/// Removes the entry that `url` names, if there is one. The serialization is the key, so a
/// fragment or a query makes a URL that matches nothing.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub(crate) fn revoke(ctx: &Ctx<'_>, url: &str) -> JsResult<()> {
    if let Ok(url) = Url::parse(url)
        && url.scheme() == "blob"
    {
        store(ctx)?.borrow().0.with_mut(
            |entries, url: Url| {
                entries.remove(url.as_str());
            },
            url,
        );
    }
    Ok(())
}

/// The store of the realm of `ctx`.
fn store<'js>(ctx: &Ctx<'js>) -> JsResult<Class<'js, BlobUrls>> {
    vault(ctx)?.get(STORE)
}

/// The data that the object URL `url` names, with its fragment dropped, or `None` when `url`
/// does not parse, is no `blob:` URL or is not in the store.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub fn resolve_blob_url(ctx: &Ctx<'_>, url: &str) -> JsResult<Option<BlobData>> {
    let Some(store) = vault(ctx)?.get::<_, Option<Class<'_, BlobUrls>>>(STORE)? else {
        return Ok(None);
    };
    let Ok(mut url) = Url::parse(url) else {
        return Ok(None);
    };
    if url.scheme() != "blob" {
        return Ok(None);
    }
    url.set_fragment(None);
    let entry = store
        .borrow()
        .0
        .with(|entries, url: Url| entries.get(url.as_str()).cloned(), url);
    Ok(entry)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::Engine;
    use crate::tests::{around, counters, run, thrown, with_realm};
    use crate::vault::create_vault;

    const URL: &str = "blob:null/0c1d2e3f-0000-4000-8000-000000000000";

    /// Puts the data of `bytes` in the store of the realm of `ctx` under `URL`.
    fn put(ctx: &Ctx<'_>, bytes: &[u8]) {
        let store: Class<'_, BlobUrls> = vault(ctx).unwrap().get(STORE).unwrap();
        store.borrow().0.with_mut(
            |entries, data| {
                entries.insert(URL.to_owned(), data);
            },
            BlobData::new(bytes.to_vec(), "text/x"),
        );
    }

    #[rstest]
    #[case::plain(URL)]
    #[case::fragment(&format!("{URL}#frag"))]
    fn resolve_blob_url_gives_the_bytes_and_the_type_of_the_entry(#[case] url: &str) {
        Engine::new().unwrap().with(|ctx| {
            put(&ctx, b"abc");

            let data = resolve_blob_url(&ctx, url).unwrap().unwrap();

            assert_eq!(
                (data.bytes(), data.content_type()),
                (b"abc".as_slice(), "text/x")
            );
        });
    }

    #[rstest]
    #[case::unparsable("not a url")]
    #[case::other_scheme("https://example.com/")]
    #[case::unknown("blob:null/00000000-0000-4000-8000-000000000000")]
    fn resolve_blob_url_gives_none_for_a_miss(#[case] url: &str) {
        Engine::new().unwrap().with(|ctx| {
            put(&ctx, b"abc");

            assert!(resolve_blob_url(&ctx, url).unwrap().is_none());
        });
    }

    #[test]
    fn resolve_blob_url_gives_none_when_the_vault_holds_no_store() {
        with_realm(|ctx| {
            create_vault(&ctx).unwrap();

            assert!(resolve_blob_url(&ctx, URL).unwrap().is_none());
        });
    }

    /// Whether `resolve_blob_url` finds the URL `u` of a new `Blob` after the script `source`.
    fn resolves_after(source: &str) -> bool {
        Engine::new().unwrap().with(|ctx| {
            ctx.eval::<(), _>("const u = URL.createObjectURL(new Blob(['abc']));")
                .unwrap();
            ctx.eval::<(), _>(source).unwrap();
            let url: String = ctx.eval("u").unwrap();
            resolve_blob_url(&ctx, &url).unwrap().is_some()
        })
    }

    #[test]
    fn create_object_url_gives_a_null_origin_blob_url() {
        assert_eq!(
            run(r"
                const u = URL.createObjectURL(new Blob(['a']));
                const shaped = /^blob:null\/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(u);
                `${shaped} ${new URL(u).origin}`;
                "),
            "true null"
        );
    }

    #[test]
    fn create_object_url_gives_a_new_url_for_each_call() {
        assert_eq!(
            run(r"
                const b = new Blob(['a']);
                String(URL.createObjectURL(b) !== URL.createObjectURL(b));
                "),
            "true"
        );
    }

    #[test]
    fn create_object_url_resolves_to_the_blob_data() {
        Engine::new().unwrap().with(|ctx| {
            let url: String = ctx
                .eval("URL.createObjectURL(new Blob(['abc'], { type: 'Text/X' }))")
                .unwrap();

            let data = resolve_blob_url(&ctx, &url).unwrap().unwrap();

            assert_eq!(
                (data.bytes(), data.content_type()),
                (b"abc".as_slice(), "text/x")
            );
        });
    }

    #[rstest]
    #[case::no_argument(
        "URL.createObjectURL()",
        "too few arguments for URL.createObjectURL. pass at least 1"
    )]
    #[case::null("URL.createObjectURL(null)", NOT_A_BLOB)]
    #[case::object("URL.createObjectURL({})", NOT_A_BLOB)]
    #[case::string("URL.createObjectURL('blob:null/x')", NOT_A_BLOB)]
    #[case::prototype_only("URL.createObjectURL(Object.create(Blob.prototype))", NOT_A_BLOB)]
    fn create_object_url_throws_for_what_is_no_blob(#[case] call: &str, #[case] message: &str) {
        assert_eq!(thrown(call), format!("TypeError: {message}"));
    }

    #[test]
    fn create_object_url_accepts_a_blob_subclass_instance() {
        assert_eq!(
            run(r"
                class Sub extends Blob {}
                String(URL.createObjectURL(new Sub(['a'])).startsWith('blob:null/'));
                "),
            "true"
        );
    }

    #[test]
    fn revoke_object_url_removes_only_the_named_entry() {
        Engine::new().unwrap().with(|ctx| {
            ctx.eval::<(), _>(
                r"
                const a = URL.createObjectURL(new Blob(['a']));
                const b = URL.createObjectURL(new Blob(['b']));
                URL.revokeObjectURL(a);
                ",
            )
            .unwrap();
            let (a, b): (String, String) = (ctx.eval("a").unwrap(), ctx.eval("b").unwrap());

            assert!(resolve_blob_url(&ctx, &a).unwrap().is_none());
            assert!(resolve_blob_url(&ctx, &b).unwrap().is_some());
        });
    }

    #[rstest]
    #[case::url_instance("new URL(u)")]
    #[case::object_with_to_string("{ toString: () => u }")]
    fn revoke_object_url_converts_its_argument_to_a_string(#[case] argument: &str) {
        assert!(!resolves_after(&format!("URL.revokeObjectURL({argument})")));
    }

    #[test]
    fn revoke_object_url_throws_for_a_symbol() {
        assert!(thrown("URL.revokeObjectURL(Symbol())").starts_with("TypeError: "));
    }

    #[test]
    fn revoke_object_url_throws_without_an_argument() {
        assert_eq!(
            thrown("URL.revokeObjectURL()"),
            "TypeError: too few arguments for URL.revokeObjectURL. pass at least 1"
        );
    }

    #[rstest]
    #[case::unparsable("'not a url'")]
    #[case::other_scheme("'https://example.com/'")]
    #[case::unknown("'blob:null/00000000-0000-4000-8000-000000000000'")]
    #[case::null("null")]
    #[case::undefined("undefined")]
    fn revoke_object_url_ignores_what_names_no_entry(#[case] argument: &str) {
        assert_eq!(
            run(&format!(
                r"
                URL.createObjectURL(new Blob(['a']));
                String(URL.revokeObjectURL({argument}));
                "
            )),
            "undefined"
        );
    }

    #[test]
    fn revoke_object_url_ignores_a_revoked_url() {
        assert_eq!(
            run(r"
                const u = URL.createObjectURL(new Blob(['a']));
                URL.revokeObjectURL(u);
                String(URL.revokeObjectURL(u));
                "),
            "undefined"
        );
    }

    #[test]
    fn a_blob_with_a_revoked_url_is_cloned() {
        assert_eq!(
            run(r"
                const b = new Blob(['abc']);
                URL.revokeObjectURL(URL.createObjectURL(b));
                const c = structuredClone(b);
                `${c !== b}${c.size}`;
                "),
            "true3"
        );
    }

    #[rstest]
    #[case::fragment("u + '#x'", true)]
    #[case::query("u + '?x'", true)]
    #[case::upper_case_scheme("'BLOB:' + u.slice(5)", false)]
    #[case::upper_case_uuid("u.slice(0, 10) + u.slice(10).toUpperCase()", true)]
    #[case::upper_case_origin("'blob:NULL/' + u.slice(10)", true)]
    fn revoke_object_url_matches_the_serialization_as_parsed(
        #[case] argument: &str,
        #[case] resolves: bool,
    ) {
        assert_eq!(
            resolves_after(&format!("URL.revokeObjectURL({argument})")),
            resolves
        );
    }

    #[test]
    fn an_entry_keeps_its_bytes_when_the_blob_is_collected() {
        let engine = Engine::new().unwrap();
        let url: String = engine
            .eval("URL.createObjectURL(new Blob(['abc']))")
            .unwrap();
        counters(&engine);

        engine.with(|ctx| {
            let data = resolve_blob_url(&ctx, &url).unwrap().unwrap();

            assert_eq!(data.bytes(), b"abc");
        });
    }

    #[test]
    fn engines_do_not_share_entries() {
        let url: String = Engine::new()
            .unwrap()
            .with(|ctx| ctx.eval("URL.createObjectURL(new Blob(['a']))").unwrap());

        Engine::new()
            .unwrap()
            .with(|ctx| assert!(resolve_blob_url(&ctx, &url).unwrap().is_none()));
    }

    #[test]
    fn the_statics_are_enumerable_methods_of_length_one() {
        assert_eq!(
            run(r"
                const d = (n) => Object.getOwnPropertyDescriptor(URL, n);
                const shape = (n) => {
                    const x = d(n);
                    return `${x.writable} ${x.enumerable} ${x.configurable} ${URL[n].length} ${URL[n].name}`;
                };
                [shape('createObjectURL'), shape('revokeObjectURL'), Object.keys(URL).join()].join('|');
                "),
            "true true true 1 createObjectURL|true true true 1 revokeObjectURL|canParse,parse,createObjectURL,revokeObjectURL"
        );
    }

    #[test]
    fn revoking_a_created_url_leaves_the_counters_at_the_baseline() {
        let engine = Engine::new().unwrap();
        let (before, after) = around(&engine, |ctx| {
            ctx.eval::<(), _>(
                r"
                URL.revokeObjectURL(URL.createObjectURL(new Blob(['abc'])));
                ",
            )
            .unwrap();
        });

        assert_eq!(before, after);
    }
}
