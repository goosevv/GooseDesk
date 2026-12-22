//! Shared save handoff for tree exports, AI Markdown and workspace transfers.
use crate::{App, W};
use js_sys::{Function, JsString, Object, Promise, Reflect};
use leptos::prelude::Set;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, FileReader, HtmlAnchorElement, Url};

#[derive(Clone, Copy)]
pub(crate) enum Outcome {
    Saved,
    Cancelled,
    BrowserDownload,
}

pub(crate) fn text(text: &str, mime: &str) -> Result<Blob, W> {
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    Blob::new_with_str_sequence_and_options(&js_sys::Array::of1(&JsValue::from_str(text)), &options)
        .map_err(|_| W::ExportWriteFailed)
}

pub(crate) async fn save(blob: &Blob, name: &str, lang: &str) -> Result<Outcome, W> {
    let window = web_sys::window().ok_or(W::ExportWriteFailed)?;
    let marker = Reflect::get(
        &window,
        &JsValue::from_str("__GOOSEDESK_NATIVE_EXPORT_SAVE_AS"),
    )
    .ok()
    .and_then(|value| value.as_bool())
        == Some(true);
    let native_origin = window.location().origin().is_ok_and(|origin| {
        matches!(
            origin.as_str(),
            "http://127.0.0.1:4319" | "http://127.0.0.1:4320" | "http://127.0.0.1:4321"
        )
    });
    if marker && native_origin {
        // Do not silently fall back to Downloads if the native dialog is cancelled or fails.
        let bridge = Reflect::get(&window, &JsValue::from_str("__TAURI_INTERNALS__"))
            .map_err(|_| W::ExportWriteFailed)?;
        let invoke = Reflect::get(&bridge, &JsValue::from_str("invoke"))
            .ok()
            .and_then(|value| value.dyn_into::<Function>().ok())
            .ok_or(W::ExportWriteFailed)?;
        let max_bytes = match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("md") => 16 * 1024 * 1024,
            Some("png") => 66 * 1024 * 1024,
            Some("goosedesk") => goosedesk_core::transfer::MAX_BUNDLE_BYTES,
            _ => return Err(W::ExportWriteFailed),
        };
        if blob.size() == 0.0 || blob.size() > max_bytes as f64 {
            return Err(W::ExportWriteFailed);
        }
        let base64 = encode_blob(blob).await?;
        let payload = Object::new();
        for (key, value) in [
            ("version", JsValue::from_f64(1.0)),
            ("name", JsValue::from_str(name)),
            ("lang", JsValue::from_str(lang)),
            ("base64", base64.into()),
        ] {
            if !Reflect::set(&payload, &JsValue::from_str(key), &value)
                .map_err(|_| W::ExportWriteFailed)?
            {
                return Err(W::ExportWriteFailed);
            }
        }
        let promise = invoke
            .call2(&bridge, &JsValue::from_str("save_export_file"), &payload)
            .ok()
            .and_then(|value| value.dyn_into::<js_sys::Promise>().ok())
            .ok_or(W::ExportWriteFailed)?;
        return match JsFuture::from(promise).await {
            Ok(result) => match result.as_string().as_deref() {
                Some("saved") => Ok(Outcome::Saved),
                Some("cancelled") => Ok(Outcome::Cancelled),
                _ => Err(W::ExportWriteFailed),
            },
            Err(error) => Err(match error.as_string().as_deref() {
                Some("file_exists") => W::ExportFileExists,
                Some("invalid_destination") => W::ExportBadExtension,
                Some("busy") => W::ExportDialogBusy,
                _ => W::ExportWriteFailed,
            }),
        };
    }
    browser(blob, name, &window).map_err(|_| W::ExportWriteFailed)?;
    Ok(Outcome::BrowserDownload)
}

async fn encode_blob(blob: &Blob) -> Result<JsString, W> {
    // Keep large PNG data in JS. An ArrayBuffer would become a numeric JSON
    // array when Tauri's custom IPC fetch falls back to native postMessage.
    let reader = FileReader::new().map_err(|_| W::ExportWriteFailed)?;
    let mut listener = None;
    let promise = Promise::new(&mut |resolve, reject| {
        let source = reader.clone();
        listener = Some(Closure::<dyn FnMut()>::once(move || {
            let result = source.result().ok().filter(JsValue::is_string);
            if let Some(value) = result {
                let _ = resolve.call1(&JsValue::UNDEFINED, &value);
            } else {
                let _ = reject.call0(&JsValue::UNDEFINED);
            }
        }));
        reader.set_onloadend(listener.as_ref().map(|f| f.as_ref().unchecked_ref()));
    });
    let start = reader.read_as_data_url(blob);
    let result = if start.is_ok() {
        JsFuture::from(promise).await
    } else {
        Err(JsValue::UNDEFINED)
    };
    reader.set_onloadend(None);
    let url = result
        .ok()
        .and_then(|data| data.dyn_into::<JsString>().ok())
        .ok_or(W::ExportWriteFailed)?;
    let separator = url.index_of(",", 0);
    if separator < 0 {
        return Err(W::ExportWriteFailed);
    }
    Ok(url.slice(separator as u32 + 1, url.length()))
}

fn browser(blob: &Blob, name: &str, window: &web_sys::Window) -> Result<(), JsValue> {
    let doc = window.document().ok_or(JsValue::NULL)?;
    let body = doc.body().ok_or(JsValue::NULL)?;
    let anchor: HtmlAnchorElement = doc.create_element("a")?.dyn_into()?;
    anchor.set_download(name);
    anchor.set_attribute("hidden", "")?;
    let url = Url::create_object_url_with_blob(blob)?;
    anchor.set_href(&url);
    let result = body.append_child(&anchor).map(|_| {
        anchor.click();
        anchor.remove();
    });
    if result.is_err() {
        let _ = Url::revoke_object_url(&url);
    } else {
        let pending = url.clone();
        let release = Closure::once_into_js(move || {
            let _ = Url::revoke_object_url(&pending);
        });
        if window
            .set_timeout_with_callback_and_timeout_and_arguments_0(release.unchecked_ref(), 30_000)
            .is_err()
        {
            let _ = Url::revoke_object_url(&url);
        }
    }
    result
}
pub(crate) fn report(a: App, result: Result<Outcome, W>) {
    match result {
        Ok(Outcome::Saved) => a.notify(W::ExportSaved),
        Ok(Outcome::Cancelled) => a.notify(W::ExportCancelled),
        Ok(Outcome::BrowserDownload) => a.notify(W::ExportDownloadStarted),
        Err(message) => {
            a.notice.set(None);
            a.error.set(a.label(message).into());
        }
    }
}
