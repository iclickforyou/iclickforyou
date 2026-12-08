//! Async HTTP/JSON API client and `localStorage` session helpers for WASM.

use crate::models::*;
use serde::de::DeserializeOwned;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use web_sys::{File, Headers, Request, RequestInit, RequestMode, Response};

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

pub async fn request_otp(email: String, studio_name: String) -> Result<OtpRequestResponse, String> {
    let body = serde_json::to_string(&OtpRequest { email, studio_name }).map_err(|e| e.to_string())?;
    fetch_json("POST", "/api/auth/request-otp", Some(body)).await
}

pub async fn verify_otp(email: String, otp: String) -> Result<StudioSession, String> {
    let body = serde_json::to_string(&OtpVerifyRequest { email, otp }).map_err(|e| e.to_string())?;
    let session: StudioSession = fetch_json("POST", "/api/auth/verify-otp", Some(body)).await?;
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

pub async fn upload_photo(event_id: &str, file: &File) -> Result<EventGallery, String> {
    let filename = file.name();
    let encoded = js_sys::encode_uri_component(&filename)
        .as_string()
        .unwrap_or_else(|| filename.clone());
    let url = format!("/api/events/{event_id}/upload?filename={encoded}");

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
        .map_err(|e| format!("Upload failed: {e:?}"))?;
    let resp: Response = resp_val.dyn_into().map_err(|_| "Invalid response".to_string())?;
    let text_val = JsFuture::from(resp.text().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let text = text_val.as_string().unwrap_or_default();
    if !resp.ok() {
        return Err(format!("HTTP {}: {}", resp.status(), text));
    }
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
