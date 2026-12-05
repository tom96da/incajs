// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The store of object URLs: one map per realm from a `blob:` URL to the data it names.

use std::cell::RefCell;
use std::collections::HashMap;

// `BlobUrls` derives `JsLifetime`, and the map holds plain bytes and no JS value.
#[allow(clippy::disallowed_types)]
use rquickjs::JsLifetime;
use rquickjs::{Class, Ctx, Object, Result as JsResult};
use url::Url;

use super::data::BlobData;
use crate::class::plain_class;
use crate::vault::vault;

/// The vault key of the store.
const STORE: &str = "blobUrls";

/// The store of object URLs. The entries are plain data, so a `Blob` can be collected while its
/// URL lives.
// `BlobUrls` holds plain bytes and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
pub(super) struct BlobUrls(pub(super) RefCell<HashMap<String, BlobData>>);

plain_class!(BlobUrls, "BlobUrls");

/// Puts an empty store in the vault of `ctx`'s realm. A script cannot reach it.
///
/// # Errors
///
/// Returns an error if the realm has no vault.
pub(super) fn install(ctx: &Ctx<'_>) -> JsResult<()> {
    let proto = Object::new(ctx.clone())?;
    proto.set_prototype(None)?;
    let store = Class::instance_proto(BlobUrls(RefCell::default()), proto)?;
    vault(ctx)?.set(STORE, store)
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
    let entry = store.borrow().0.borrow().get(url.as_str()).cloned();
    Ok(entry)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::Engine;
    use crate::tests::with_realm;
    use crate::vault::create_vault;

    const URL: &str = "blob:null/0c1d2e3f-0000-4000-8000-000000000000";

    /// Puts the data of `bytes` in the store of the realm of `ctx` under `URL`.
    fn put(ctx: &Ctx<'_>, bytes: &[u8]) {
        let store: Class<'_, BlobUrls> = vault(ctx).unwrap().get(STORE).unwrap();
        store
            .borrow()
            .0
            .borrow_mut()
            .insert(URL.to_owned(), BlobData::new(bytes.to_vec(), "text/x"));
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
}
