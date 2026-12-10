//! Async HTTP/JSON API client and `localStorage` session helpers for WASM.

use crate::models::*;
use serde::de::DeserializeOwned;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, File, Headers, ProgressEvent, Request, RequestInit, RequestMode, Response, XmlHttpRequest};

const SESSION_KEY: &str = "snapbridges_studio_session";

pub fn load_session() -> Option<StudioSession> {
    let win = web_sys::window()?;
    let storage = win.local_storage().ok()??;
    let raw = storage.get_item(SESSION_KEY).ok()??;
    serde_json::from_str(&raw).ok()
}

pub fn save_session(session: &StudioSession) {
    if let Some(win) = web_sys::window() {
        if let Ok(Some(storage)) = win.local_storage() {
            if let Ok(json) = serde_json::to_string(session) {
                let _ = storage.set_item(SESSION_KEY, &json);
            }
        }
    }
}

pub fn clear_session() {
    if let Some(win) = web_sys::window() {
        if let Ok(Some(storage)) = win.local_storage() {
            let _ = storage.remove_item(SESSION_KEY);
        }
    }
}

fn auth_token() -> Option<String> {
    load_session().map(|s| s.token)
}

async fn fetch_json<T: DeserializeOwned>(
    method: &str,
    url: &str,
    body_json: Option<String>,
) -> Result<T, String> {
    let opts = RequestInit::new();
    opts.set_method(method);
    opts.set_mode(RequestMode::SameOrigin);

    let headers = Headers::new().map_err(|e| format!("{e:?}"))?;
    if let Some(tok) = auth_token() {
        let _ = headers.set("Authorization", &format!("Bearer {tok}"));
    }
    if let Some(body) = body_json {
        headers
            .set("Content-Type", "application/json")
            .map_err(|e| format!("{e:?}"))?;
        opts.set_body(&JsValue::from_str(&body));
    }
    opts.set_headers(&headers);

    let request = Request::new_with_str_and_init(url, &opts).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or_else(|| "missing window".to_string())?;
    let resp_val = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|e| format!("Network error: {e:?}"))?;
    let resp: Response = resp_val.dyn_into().map_err(|_| "Invalid response".to_string())?;

    let text_val = JsFuture::from(resp.text().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let text = text_val.as_string().unwrap_or_default();

    if !resp.ok() {
        if resp.status() == 401 && url.starts_with("/api/events") {
            clear_session();
        }
        return Err(format!("HTTP {}: {}", resp.status(), text));
    }

    serde_json::from_str(&text).map_err(|e| format!("JSON decode error: {e}"))
}

pub async fn login(email: String, studio_name: String, password: String) -> Result<StudioSession, String> {
    let body = serde_json::to_string(&LoginRequest {
        email,
        studio_name,
        password,
    })
    .map_err(|e| e.to_string())?;
    let session: StudioSession = fetch_json("POST", "/api/login", Some(body)).await?;
    save_session(&session);
    Ok(session)
}

pub async fn request_signup_otp(email: String, studio_name: String) -> Result<OtpRequestResponse, String> {
    let body = serde_json::to_string(&SignupOtpRequest { email, studio_name })
        .map_err(|e| e.to_string())?;
    fetch_json("POST", "/api/auth/signup-otp", Some(body)).await
}

pub async fn verify_signup(
    email: String,
    studio_name: String,
    password: String,
    otp: String,
) -> Result<StudioSession, String> {
    let body = serde_json::to_string(&SignupVerifyRequest {
        email,
        studio_name,
        password,
        otp,
    })
    .map_err(|e| e.to_string())?;
    let session: StudioSession = fetch_json("POST", "/api/auth/verify-signup", Some(body)).await?;
    save_session(&session);
    Ok(session)
}

pub async fn list_events(email: &str) -> Result<Vec<EventGallery>, String> {
    let encoded = js_sys::encode_uri_component(email)
        .as_string()
        .unwrap_or_else(|| email.to_string());
    fetch_json("GET", &format!("/api/events?email={encoded}"), None).await
}

pub async fn create_event(req: CreateEventRequest) -> Result<EventGallery, String> {
    let body = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    fetch_json("POST", "/api/events", Some(body)).await
}

pub async fn get_gallery_info(event_id: &str) -> Result<GalleryPublicInfo, String> {
    fetch_json("GET", &format!("/api/events/{event_id}"), None).await
}

pub async fn verify_gallery_pin(event_id: &str, pin: &str) -> Result<EventGallery, String> {
    let body = serde_json::to_string(&VerifyPinRequest {
        pin: pin.to_string(),
    })
    .map_err(|e| e.to_string())?;
    fetch_json("POST", &format!("/api/events/{event_id}/verify-pin"), Some(body)).await
}

pub async fn delete_event(event_id: &str) -> Result<(), String> {
    let _: serde_json::Value = fetch_json("DELETE", &format!("/api/events/{event_id}"), None).await?;
    Ok(())
}

pub async fn upload_thumb_blob(event_id: &str, filename: &str, blob: &Blob) -> Result<(), String> {
    let encoded = js_sys::encode_uri_component(filename)
        .as_string()
        .unwrap_or_else(|| filename.to_string());
    let url = format!("/api/events/{event_id}/upload?filename={encoded}&thumb=1");
    let opts = RequestInit::new();
    opts.set_method("POST");
    opts.set_mode(RequestMode::SameOrigin);
    if let Some(tok) = auth_token() {
        let headers = Headers::new().map_err(|e| format!("{e:?}"))?;
        let _ = headers.set("Authorization", &format!("Bearer {tok}"));
        opts.set_headers(&headers);
    }
    opts.set_body(blob);
    let request = Request::new_with_str_and_init(&url, &opts).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or_else(|| "missing window".to_string())?;
    let resp_val = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|e| format!("{e:?}"))?;
    let resp: Response = resp_val.dyn_into().map_err(|_| "Invalid response".to_string())?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    Ok(())
}

pub async fn upload_photo_with_progress<F>(
    event_id: &str,
    file: &File,
    active_xhr: Rc<RefCell<Option<XmlHttpRequest>>>,
    on_progress: F,
) -> Result<UploadPhotoResponse, String>
where
    F: Fn(u32) + 'static,
{
    let filename = file.name();
    let encoded = js_sys::encode_uri_component(&filename)
        .as_string()
        .unwrap_or_else(|| filename.clone());
    let url = format!("/api/events/{event_id}/upload?filename={encoded}");
    let token = auth_token();
    let file_clone = file.clone();
    let progress_cb = Rc::new(on_progress);

    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        let xhr = match XmlHttpRequest::new() {
            Ok(x) => x,
            Err(e) => {
                let _ = reject.call1(&JsValue::NULL, &e);
                return;
            }
        };
        *active_xhr.borrow_mut() = Some(xhr.clone());

        if let Err(e) = xhr.open_with_async("POST", &url, true) {
            let _ = reject.call1(&JsValue::NULL, &e);
            return;
        }
        if let Some(tok) = &token {
            let _ = xhr.set_request_header("Authorization", &format!("Bearer {tok}"));
        }

        if let Ok(upload) = xhr.upload() {
            let prog = Rc::clone(&progress_cb);
            let on_prog = Closure::<dyn FnMut(ProgressEvent)>::new(move |ev: ProgressEvent| {
                if ev.length_computable() && ev.total() > 0.0 {
                    let pct = ((ev.loaded() / ev.total()) * 100.0).round().clamp(0.0, 100.0) as u32;
                    prog(pct);
                }
            });
            upload.set_onprogress(Some(on_prog.as_ref().unchecked_ref()));
            on_prog.forget();
        }

        let xhr_load = xhr.clone();
        let res_fn = resolve.clone();
        let rej_fn = reject.clone();
        let prog_done = Rc::clone(&progress_cb);
        let slot_load = Rc::clone(&active_xhr);
        let on_load = Closure::<dyn FnMut()>::new(move || {
            *slot_load.borrow_mut() = None;
            let status = xhr_load.status().unwrap_or(0);
            let text = xhr_load.response_text().ok().flatten().unwrap_or_default();
            if (200..300).contains(&status) {
                prog_done(100);
                let _ = res_fn.call1(&JsValue::NULL, &JsValue::from_str(&text));
            } else {
                let _ = rej_fn.call1(
                    &JsValue::NULL,
                    &JsValue::from_str(&format!("HTTP {status}: {text}")),
                );
            }
        });
        xhr.set_onload(Some(on_load.as_ref().unchecked_ref()));
        on_load.forget();

        let rej_err = reject.clone();
        let slot_err = Rc::clone(&active_xhr);
        let on_err = Closure::<dyn FnMut()>::new(move || {
            *slot_err.borrow_mut() = None;
            let _ = rej_err.call1(&JsValue::NULL, &JsValue::from_str("Network upload error"));
        });
        xhr.set_onerror(Some(on_err.as_ref().unchecked_ref()));
        on_err.forget();

        let rej_ab = reject.clone();
        let slot_ab = Rc::clone(&active_xhr);
        let on_abort = Closure::<dyn FnMut()>::new(move || {
            *slot_ab.borrow_mut() = None;
            let _ = rej_ab.call1(&JsValue::NULL, &JsValue::from_str("Upload cancelled"));
        });
        xhr.set_onabort(Some(on_abort.as_ref().unchecked_ref()));
        on_abort.forget();

        if let Err(e) = xhr.send_with_opt_blob(Some(&file_clone)) {
            let _ = reject.call1(&JsValue::NULL, &e);
        }
    });

    let val = JsFuture::from(promise)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    let text = val.as_string().unwrap_or_default();
    serde_json::from_str(&text).map_err(|e| format!("JSON decode error: {e}"))
}

pub async fn save_selection(
    event_id: &str,
    pin: &str,
    photos: Vec<PhotoSelectionPatch>,
    submitted: bool,
) -> Result<EventGallery, String> {
    let body = serde_json::to_string(&SelectionUpdateRequest {
        pin: pin.to_string(),
        photos,
        submitted,
    })
    .map_err(|e| e.to_string())?;
    fetch_json("POST", &format!("/api/events/{event_id}/selection"), Some(body)).await
}

pub async fn copy_raws(event_id: &str, raw_dir: String) -> Result<CopyRawsResponse, String> {
    let body = serde_json::to_string(&CopyRawsRequest { raw_dir }).map_err(|e| e.to_string())?;
    fetch_json("POST", &format!("/api/events/{event_id}/copy-raws"), Some(body)).await
}

pub async fn submit_checkout(
    plan: String,
    method: String,
    reference_id: String,
) -> Result<PaymentRecord, String> {
    let body = serde_json::to_string(&CheckoutRequest {
        plan,
        method,
        reference_id,
    })
    .map_err(|e| e.to_string())?;
    fetch_json("POST", "/api/payments/checkout", Some(body)).await
}

pub async fn get_admin_overview() -> Result<AdminOverview, String> {
    fetch_json("GET", "/api/admin/overview", None).await
}

pub async fn review_payment(payment_id: String, approve: bool) -> Result<(), String> {
    let body = serde_json::to_string(&AdminApproveRequest {
        payment_id,
        approve,
    })
    .map_err(|e| e.to_string())?;
    let _: serde_json::Value = fetch_json("POST", "/api/admin/payments/review", Some(body)).await?;
    Ok(())
}

pub async fn update_studio_branding(
    studio_name: String,
    studio_phone: String,
) -> Result<StudioSession, String> {
    let body = serde_json::to_string(&BrandingUpdateRequest {
        studio_name,
        studio_phone,
    })
    .map_err(|e| e.to_string())?;
    let session: StudioSession = fetch_json("POST", "/api/studio/branding", Some(body)).await?;
    save_session(&session);
    Ok(session)
}

pub async fn upload_studio_logo(file: &File) -> Result<StudioSession, String> {
    let filename = file.name();
    let encoded = js_sys::encode_uri_component(&filename)
        .as_string()
        .unwrap_or_else(|| filename.clone());
    let url = format!("/api/studio/logo?filename={encoded}");

    let opts = RequestInit::new();
    opts.set_method("POST");
    opts.set_mode(RequestMode::SameOrigin);
    if let Some(tok) = auth_token() {
        let headers = Headers::new().map_err(|e| format!("{e:?}"))?;
        headers
            .set("Authorization", &format!("Bearer {tok}"))
            .map_err(|e| format!("{e:?}"))?;
        opts.set_headers(&headers);
    }
    opts.set_body(file);

    let request = Request::new_with_str_and_init(&url, &opts).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or_else(|| "missing window".to_string())?;
    let resp_val = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|e| format!("Logo upload failed: {e:?}"))?;
    let resp: Response = resp_val.dyn_into().map_err(|_| "Invalid response".to_string())?;
    let text_val = JsFuture::from(resp.text().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let text = text_val.as_string().unwrap_or_default();
    if !resp.ok() {
        return Err(format!("HTTP {}: {}", resp.status(), text));
    }
    let session: StudioSession = serde_json::from_str(&text).map_err(|e| format!("JSON decode error: {e}"))?;
    save_session(&session);
    Ok(session)
}
