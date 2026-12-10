//! Shared serializable data models for both the WASM frontend and native Rust backend.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioSession {
    pub email: String,
    pub studio_name: String,
    pub token: String,
    #[serde(default)]
    pub is_admin: bool,
    #[serde(default = "default_free_plan")]
    pub active_plan: String,
    #[serde(default)]
    pub studio_phone: String,
    #[serde(default)]
    pub studio_logo_url: String,
}

fn default_free_plan() -> String {
    "free".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryPhoto {
    pub filename: String,
    pub url: String,
    #[serde(default)]
    pub thumb_url: String,
    pub selected: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventGallery {
    pub id: String,
    pub owner_email: String,
    pub studio_name: String,
    #[serde(default)]
    pub studio_phone: String,
    #[serde(default)]
    pub studio_logo_url: String,
    #[serde(default)]
    pub show_branding: bool,
    pub couple_name: String,
    pub pin: String,
    pub max_picks: usize,
    pub plan: String,
    pub submitted: bool,
    pub photos: Vec<GalleryPhoto>,
}

/// Public summary returned before the 4-digit client PIN is verified.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryPublicInfo {
    pub id: String,
    pub studio_name: String,
    #[serde(default)]
    pub studio_phone: String,
    #[serde(default)]
    pub studio_logo_url: String,
    #[serde(default)]
    pub show_branding: bool,
    pub couple_name: String,
    pub max_picks: usize,
    pub photo_count: usize,
    pub requires_pin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandingUpdateRequest {
    pub studio_name: String,
    pub studio_phone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadPhotoResponse {
    pub filename: String,
    pub photo_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyPinRequest {
    pub pin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub studio_name: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtpRequest {
    pub email: String,
    pub studio_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtpVerifyRequest {
    pub email: String,
    pub otp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtpRequestResponse {
    pub sent: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupOtpRequest {
    pub email: String,
    pub studio_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupVerifyRequest {
    pub email: String,
    pub studio_name: String,
    pub password: String,
    pub otp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateEventRequest {
    pub owner_email: String,
    pub studio_name: String,
    pub couple_name: String,
    pub pin: String,
    pub max_picks: usize,
    pub plan: String,
    pub seed_demo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoSelectionPatch {
    pub filename: String,
    pub selected: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectionUpdateRequest {
    pub pin: String,
    pub photos: Vec<PhotoSelectionPatch>,
    pub submitted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyRawsRequest {
    pub raw_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyRawsResponse {
    pub copied: Vec<String>,
    pub missing: Vec<String>,
    pub dest_dir: String,
    pub notes_written: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentRecord {
    pub id: String,
    pub email: String,
    pub studio_name: String,
    pub plan: String,
    pub amount_inr: u32,
    pub method: String,
    pub reference_id: String,
    pub status: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginLog {
    pub email: String,
    pub studio_name: String,
    pub method: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckoutRequest {
    pub plan: String,
    pub method: String,
    pub reference_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminApproveRequest {
    pub payment_id: String,
    pub approve: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSummary {
    pub email: String,
    pub studio_name: String,
    pub active_plan: String,
    pub plan_expires_at: u64,
    pub event_count: usize,
    pub total_photos: usize,
    pub last_login: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminOverview {
    pub total_revenue_inr: u64,
    pub total_users: usize,
    pub active_paid_users: usize,
    pub total_events: usize,
    pub total_photos: usize,
    pub users: Vec<UserSummary>,
    pub payments: Vec<PaymentRecord>,
    pub login_logs: Vec<LoginLog>,
}
