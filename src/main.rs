//! Native Rust static file server + REST API backend for IclickforYou WASM.
//!
//! Run with `cargo run --release -- [port]` (defaults to 8080).
//! Binds to `0.0.0.0` for local Wi-Fi / LAN access, enforces studio auth
//! (Password + 6-digit OTP) and 4-digit client PIN gates on galleries, and
//! persists state in `data/snapbridges_db.json`.

use serde::{Deserialize, Serialize};
use snapbridges_wasm::models::*;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UserAccount {
    email: String,
    studio_name: String,
    password_hash: String,
    #[serde(default = "default_free_plan")]
    active_plan: String,
    #[serde(default)]
    plan_expires_at: u64,
    #[serde(default)]
    studio_phone: String,
    #[serde(default)]
    studio_logo_url: String,
    #[serde(default = "default_true")]
    email_verified: bool,
}

fn default_free_plan() -> String {
    "free".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone)]
struct OtpEntry {
    code: String,
    studio_name: String,
    expires_at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Database {
    events: Vec<EventGallery>,
    #[serde(default)]
    users: Vec<UserAccount>,
    #[serde(default)]
    sessions: HashMap<String, String>,
    #[serde(default)]
    payments: Vec<PaymentRecord>,
    #[serde(default)]
    login_logs: Vec<LoginLog>,
    #[serde(default = "default_next_id")]
    next_id: u64,
}

fn default_next_id() -> u64 {
    1001
}

impl Database {
    fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|_| Self {
                events: Vec::new(),
                users: Vec::new(),
                sessions: HashMap::new(),
                payments: Vec::new(),
                login_logs: Vec::new(),
                next_id: 1001,
            }),
            Err(_) => Self {
                events: Vec::new(),
                users: Vec::new(),
                sessions: HashMap::new(),
                payments: Vec::new(),
                login_logs: Vec::new(),
                next_id: 1001,
            },
        }
    }

    fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

struct AppContext {
    root: PathBuf,
    db_path: PathBuf,
    db: Mutex<Database>,
    otps: Mutex<HashMap<String, OtpEntry>>,
}

fn main() {
    let port = env::args()
        .nth(1)
        .or_else(|| env::var("PORT").ok())
        .unwrap_or_else(|| "8080".to_string());
    let addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&addr).expect("failed to bind server port");
    let root = env::current_dir().expect("failed to resolve working directory");
    let db_path = root.join("data").join("snapbridges_db.json");
    let db = Database::load(&db_path);

    let ctx = Arc::new(AppContext {
        root,
        db_path,
        db: Mutex::new(db),
        otps: Mutex::new(HashMap::new()),
    });

    println!("IclickforYou Rust backend + WASM server listening on:");
    println!("  Local: http://127.0.0.1:{port}");
    if let Some(lan_ip) = detect_lan_ip() {
        println!("  Wi-Fi: http://{lan_ip}:{port}");
    }

    for stream in listener.incoming().flatten() {
        let ctx_clone = Arc::clone(&ctx);
        thread::spawn(move || {
            handle_connection(stream, &ctx_clone);
        });
    }
}

fn detect_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_loopback() {
        None
    } else {
        Some(ip.to_string())
    }
}

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    auth_token: Option<String>,
    body: Vec<u8>,
}

fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    let mut buf = Vec::with_capacity(8192);
    let mut tmp = [0_u8; 4096];
    let header_end;

    loop {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = header_str.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_target = parts.next().unwrap_or("/");
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.to_string(), String::new()),
    };

    let mut content_length: usize = 0;
    let mut auth_token: Option<String> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            } else if k.trim().eq_ignore_ascii_case("authorization") {
                let val = v.trim();
                if let Some(tok) = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer ")) {
                    auth_token = Some(tok.trim().to_string());
                }
            }
        }
    }

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_length);

    Some(HttpRequest {
        method,
        path,
        query,
        auth_token,
        body,
    })
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn handle_connection(mut stream: TcpStream, ctx: &AppContext) {
    let Some(req) = read_http_request(&mut stream) else {
        return;
    };

    if req.path.starts_with("/api/") {
        handle_api(&mut stream, &req, ctx);
        return;
    }

    let rel_path = if req.path == "/" {
        "index.html"
    } else {
        req.path.trim_start_matches('/')
    };

    let Some(target) = safe_join(&ctx.root, rel_path) else {
        let _ = write_response(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
        return;
    };

    match fs::read(&target) {
        Ok(contents) => {
            let mime = content_type_for(&target);
            let _ = write_response(&mut stream, "200 OK", mime, &contents);
        }
        Err(_) => {
            if Path::new(rel_path).extension().is_none() {
                if let Ok(index_html) = fs::read(ctx.root.join("index.html")) {
                    let _ = write_response(&mut stream, "200 OK", "text/html; charset=utf-8", &index_html);
                    return;
                }
            }
            let _ = write_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn unique_event_id(seq: u64) -> String {
    let secs_part = (now_secs() & 0x000f_ffff) as u32;
    let rand_part = ((now_nanos() as u64 ^ seq.wrapping_mul(0x9e37_79b9)) & 0x0fff) as u32;
    format!("evt-{secs_part:05x}{rand_part:03x}")
}

/// Deterministic salted FNV-1a + mixing hash for local password verification.
fn hash_password(email: &str, password: &str) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    let combined = format!("iclickforyou:{}:{password}", email.to_ascii_lowercase());
    for (idx, b) in combined.as_bytes().iter().enumerate() {
        h1 ^= (*b as u64).wrapping_add(idx as u64);
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.rotate_left(7) ^ (*b as u64).wrapping_mul(0x9e3779b97f4a7c15);
    }
    format!("{h1:016x}{h2:016x}")
}

fn admin_email() -> String {
    env::var("ICLICKFORYOU_ADMIN_EMAIL")
        .unwrap_or_else(|_| "idpkkashyap500@gmail.com".to_string())
        .to_ascii_lowercase()
}

fn is_admin_user(email: &str) -> bool {
    email.eq_ignore_ascii_case(&admin_email())
        || email.eq_ignore_ascii_case("idpkkashyap500@gmail.com")
        || email.eq_ignore_ascii_case("kashyapd105@gmail.com")
}

fn plan_limits(email: &str, plan: &str) -> (Option<usize>, Option<usize>) {
    if is_admin_user(email) {
        return (None, None);
    }
    match plan {
        "event" => (Some(2), Some(5000)),
        "wedding" => (Some(2), Some(8000)),
        "monthly" | "annual" => (None, None),
        _ => (Some(1), Some(3000)),
    }
}

/// Sends a 6-digit verification OTP via Brevo HTTPS API (`BREVO_API_KEY`) or SMTPS (`SMTP_USER`/`SMTP_PASS`).
fn send_otp_email(to_email: &str, code: &str) -> (bool, String) {
    if let Ok(brevo_key) = env::var("BREVO_API_KEY") {
        let key = brevo_key.trim();
        if !key.is_empty() {
            let sender_email = env::var("BREVO_SENDER_EMAIL")
                .unwrap_or_else(|_| admin_email());
            let body = serde_json::json!({
                "sender": { "name": "IclickforYou", "email": sender_email },
                "to": [{ "email": to_email }],
                "subject": format!("Your IclickforYou Email Verification OTP: {code}"),
                "htmlContent": format!(
                    "<div style=\"font-family:sans-serif;padding:20px;background:#0b0d14;color:#faf8f5;border-radius:12px\"><h2 style=\"color:#e8a849\">IclickforYou</h2><p>Your one-time email verification code is:</p><p style=\"font-size:28px;font-weight:bold;letter-spacing:6px;color:#e8a849\">{code}</p><p style=\"color:#a1a1aa;font-size:12px\">This code expires in 10 minutes.</p></div>"
                )
            })
            .to_string();

            return match Command::new("curl")
                .args([
                    "-sS",
                    "-w",
                    "\n%{http_code}",
                    "-X",
                    "POST",
                    "https://api.brevo.com/v3/smtp/email",
                    "-H",
                    &format!("api-key: {key}"),
                    "-H",
                    "Content-Type: application/json",
                    "-d",
                    &body,
                ])
                .output()
            {
                Ok(out) => {
                    let full = String::from_utf8_lossy(&out.stdout).to_string();
                    let status_line = full.lines().last().unwrap_or("").trim().to_string();
                    let ok = status_line.starts_with('2');
                    if !ok {
                        eprintln!("[Brevo] HTTP {status_line}: {full}");
                        (false, format!("Brevo error HTTP {status_line}: {full}"))
                    } else {
                        (true, "sent".to_string())
                    }
                }
                Err(e) => (false, format!("curl error: {e}")),
            };
        }
    }

    let Ok(smtp_user) = env::var("SMTP_USER") else {
        return (false, "BREVO_API_KEY / SMTP_USER not set in Render Environment".to_string());
    };
    let Ok(smtp_pass) = env::var("SMTP_PASS") else {
        return (false, "SMTP_PASS not set in Render Environment".to_string());
    };
    let smtp_url = env::var("SMTP_URL").unwrap_or_else(|_| "smtps://smtp.gmail.com:465".to_string());
    let payload = format!(
        "From: IclickforYou <{smtp_user}>\r\nTo: <{to_email}>\r\nSubject: Your IclickforYou Email Verification OTP: {code}\r\n\r\nWelcome to IclickforYou!\r\n\r\nYour one-time verification code is: {code}\r\nThis code expires in 10 minutes.\r\n"
    );
    let Ok(mut child) = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--ssl-reqd",
            "--url",
            &smtp_url,
            "--user",
            &format!("{smtp_user}:{smtp_pass}"),
            "--mail-from",
            &smtp_user,
            "--mail-rcpt",
            to_email,
            "--upload-file",
            "-",
        ])
        .stdin(Stdio::piped())
        .spawn()
    else {
        return (false, "Failed to run curl SMTP".to_string());
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    (ok, if ok { "sent".to_string() } else { "SMTP send failed".to_string() })
}

fn plan_details(plan: &str) -> (u32, u64) {
    match plan {
        "event" => (99, 30 * 86400),
        "wedding" => (149, 60 * 86400),
        "monthly" => (299, 30 * 86400),
        "annual" => (1499, 365 * 86400),
        _ => (0, 15 * 86400),
    }
}

fn issue_session(
    db: &mut Database,
    db_path: &Path,
    email: &str,
    studio_name: &str,
    method: &str,
) -> StudioSession {
    let ts = now_secs();
    let token = format!("icfy_{ts}_{:x}", now_nanos() & 0xffff_ffff);
    db.sessions.insert(token.clone(), email.to_string());
    db.login_logs.insert(
        0,
        LoginLog {
            email: email.to_string(),
            studio_name: studio_name.to_string(),
            method: method.to_string(),
            timestamp: ts,
        },
    );
    if db.login_logs.len() > 200 {
        db.login_logs.truncate(200);
    }
    let (active_plan, studio_phone, studio_logo_url) = db
        .users
        .iter()
        .find(|u| u.email.eq_ignore_ascii_case(email))
        .map(|u| (u.active_plan.clone(), u.studio_phone.clone(), u.studio_logo_url.clone()))
        .unwrap_or_else(|| ("free".to_string(), String::new(), String::new()));
    db.save(db_path);
    StudioSession {
        email: email.to_string(),
        studio_name: studio_name.to_string(),
        token,
        is_admin: is_admin_user(email),
        active_plan,
        studio_phone,
        studio_logo_url,
    }
}

fn authenticated_email(db: &Database, req: &HttpRequest) -> Option<String> {
    let tok = req.auth_token.as_deref()?;
    db.sessions.get(tok).cloned()
}

fn handle_api(stream: &mut TcpStream, req: &HttpRequest, ctx: &AppContext) {
    let path = req.path.as_str();

    // Login with verified email + PIN/password (privileged Admin/Founder can also sign in directly)
    if req.method == "POST" && path == "/api/login" {
        let Ok(payload) = serde_json::from_slice::<LoginRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid login payload");
        };
        let email = payload.email.trim().to_ascii_lowercase();
        let password = payload.password.trim();
        if email.is_empty() || password.len() < 4 {
            return send_json_error(
                stream,
                "400 Bad Request",
                "Email and a 4+ character PIN or password are required",
            );
        }

        let pw_hash = hash_password(&email, password);
        let mut db = ctx.db.lock().unwrap();
        if let Some(existing) = db.users.iter().find(|u| u.email.eq_ignore_ascii_case(&email)).cloned() {
            if !existing.email_verified && !is_admin_user(&email) {
                return send_json_error(
                    stream,
                    "403 Forbidden",
                    "Email not verified yet. Please complete the one-time OTP in Sign Up.",
                );
            }
            if existing.password_hash != pw_hash {
                return send_json_error(stream, "401 Unauthorized", "Incorrect PIN or password for this studio account");
            }
            let session = issue_session(&mut db, &ctx.db_path, &existing.email, &existing.studio_name, "password");
            return send_json(stream, "200 OK", &session);
        }

        if !is_admin_user(&email) {
            return send_json_error(
                stream,
                "404 Not Found",
                "Account not found. Please use the Create Account (Verify Email) tab first.",
            );
        }

        let studio_name = if payload.studio_name.trim().is_empty() {
            email.split('@').next().unwrap_or("IclickforYou").to_string()
        } else {
            payload.studio_name.trim().to_string()
        };
        db.users.push(UserAccount {
            email: email.clone(),
            studio_name: studio_name.clone(),
            password_hash: pw_hash,
            active_plan: "annual".to_string(),
            plan_expires_at: 0,
            studio_phone: String::new(),
            studio_logo_url: String::new(),
            email_verified: true,
        });
        let session = issue_session(&mut db, &ctx.db_path, &email, &studio_name, "password");
        return send_json(stream, "200 OK", &session);
    }

    // One-time Signup Email OTP request
    if req.method == "POST" && path == "/api/auth/signup-otp" {
        let Ok(payload) = serde_json::from_slice::<SignupOtpRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid signup OTP request");
        };
        let email = payload.email.trim().to_ascii_lowercase();
        if email.is_empty() || !email.contains('@') {
            return send_json_error(stream, "400 Bad Request", "Please enter a valid email address");
        }
        {
            let db = ctx.db.lock().unwrap();
            if let Some(u) = db.users.iter().find(|u| u.email.eq_ignore_ascii_case(&email)) {
                if u.email_verified {
                    return send_json_error(
                        stream,
                        "409 Conflict",
                        "This email is already verified. Please use the Sign In tab with your PIN or password.",
                    );
                }
            }
        }
        let studio_name = if payload.studio_name.trim().is_empty() {
            email.split('@').next().unwrap_or("My Studio").to_string()
        } else {
            payload.studio_name.trim().to_string()
        };
        let code = (100000 + ((now_nanos() % 900000) as u32)).to_string();
        let (emailed, reason) = send_otp_email(&email, &code);
        println!("[IclickforYou Signup OTP] {email} -> {code} (emailed={emailed}, info={reason})");

        let mut otps = ctx.otps.lock().unwrap();
        otps.insert(
            email.clone(),
            OtpEntry {
                code: code.clone(),
                studio_name,
                expires_at: now_secs() + 600,
            },
        );
        let msg = if emailed {
            format!("6-digit verification OTP sent to {email}. Check your inbox (and spam folder).")
        } else {
            format!("OTP generated for {email}, but email failed ({reason}).")
        };
        return send_json(stream, "200 OK", &OtpRequestResponse { sent: true, message: msg });
    }

    // One-time Signup OTP verification + PIN/Password creation
    if req.method == "POST" && path == "/api/auth/verify-signup" {
        let Ok(payload) = serde_json::from_slice::<SignupVerifyRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid signup verify payload");
        };
        let email = payload.email.trim().to_ascii_lowercase();
        let password = payload.password.trim();
        let otp = payload.otp.trim();
        if email.is_empty() || password.len() < 4 || otp.len() < 6 {
            return send_json_error(
                stream,
                "400 Bad Request",
                "Enter your email, a 4+ char Login PIN/Password, and the 6-digit OTP.",
            );
        }

        let mut otps = ctx.otps.lock().unwrap();
        let Some(entry) = otps.get(&email).cloned() else {
            return send_json_error(stream, "401 Unauthorized", "No active OTP. Click Send Verification OTP first.");
        };
        if now_secs() > entry.expires_at {
            otps.remove(&email);
            return send_json_error(stream, "401 Unauthorized", "OTP expired. Request a new verification code.");
        }
        if entry.code != otp {
            return send_json_error(stream, "401 Unauthorized", "Incorrect 6-digit verification OTP.");
        }
        otps.remove(&email);
        drop(otps);

        let studio_name = if payload.studio_name.trim().is_empty() {
            entry.studio_name
        } else {
            payload.studio_name.trim().to_string()
        };
        let pw_hash = hash_password(&email, password);
        let mut db = ctx.db.lock().unwrap();
        if let Some(u) = db.users.iter_mut().find(|u| u.email.eq_ignore_ascii_case(&email)) {
            u.studio_name = studio_name.clone();
            u.password_hash = pw_hash;
            u.email_verified = true;
        } else {
            db.users.push(UserAccount {
                email: email.clone(),
                studio_name: studio_name.clone(),
                password_hash: pw_hash,
                active_plan: if is_admin_user(&email) { "annual".to_string() } else { "free".to_string() },
                plan_expires_at: 0,
                studio_phone: String::new(),
                studio_logo_url: String::new(),
                email_verified: true,
            });
        }
        let session = issue_session(&mut db, &ctx.db_path, &email, &studio_name, "signup_verified");
        return send_json(stream, "200 OK", &session);
    }

    // 6-digit OTP request (prints OTP in server terminal for local verification)
    if req.method == "POST" && path == "/api/auth/request-otp" {
        let Ok(payload) = serde_json::from_slice::<OtpRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid OTP request");
        };
        let email = payload.email.trim().to_ascii_lowercase();
        if email.is_empty() {
            return send_json_error(stream, "400 Bad Request", "Studio email or WhatsApp number is required");
        }
        let studio_name = if payload.studio_name.trim().is_empty() {
            email.split('@').next().unwrap_or("My Studio").to_string()
        } else {
            payload.studio_name.trim().to_string()
        };
        let code_num = 100000 + ((now_nanos() % 900000) as u32);
        let code = code_num.to_string();
        println!("[IclickforYou OTP] {email} -> {code} (valid 10 min)");

        let mut otps = ctx.otps.lock().unwrap();
        otps.insert(
            email,
            OtpEntry {
                code,
                studio_name,
                expires_at: now_secs() + 600,
            },
        );
        return send_json(
            stream,
            "200 OK",
            &OtpRequestResponse {
                sent: true,
                message: "6-digit OTP generated! Check your server terminal window and enter it below.".to_string(),
            },
        );
    }

    // 6-digit OTP verification
    if req.method == "POST" && path == "/api/auth/verify-otp" {
        let Ok(payload) = serde_json::from_slice::<OtpVerifyRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid OTP verify payload");
        };
        let email = payload.email.trim().to_ascii_lowercase();
        let otp = payload.otp.trim();
        let mut otps = ctx.otps.lock().unwrap();
        let Some(entry) = otps.get(&email).cloned() else {
            return send_json_error(stream, "401 Unauthorized", "No active OTP for this email. Request a new code.");
        };
        if now_secs() > entry.expires_at {
            otps.remove(&email);
            return send_json_error(stream, "401 Unauthorized", "OTP expired. Please request a new code.");
        }
        if entry.code != otp {
            return send_json_error(stream, "401 Unauthorized", "Invalid 6-digit OTP code.");
        }
        otps.remove(&email);
        drop(otps);

        let mut db = ctx.db.lock().unwrap();
        let studio_name = db
            .users
            .iter()
            .find(|u| u.email.eq_ignore_ascii_case(&email))
            .map(|u| u.studio_name.clone())
            .unwrap_or(entry.studio_name);
        let session = issue_session(&mut db, &ctx.db_path, &email, &studio_name, "otp");
        return send_json(stream, "200 OK", &session);
    }

    // Submit UPI / Razorpay checkout for a plan
    if req.method == "POST" && path == "/api/payments/checkout" {
        let Ok(payload) = serde_json::from_slice::<CheckoutRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid checkout payload");
        };
        let mut db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in to complete payment");
        };
        let ref_id = payload.reference_id.trim();
        if ref_id.len() < 4 {
            return send_json_error(stream, "400 Bad Request", "Enter a valid UPI UTR / transaction reference");
        }
        let (amount_inr, duration_secs) = plan_details(&payload.plan);
        if amount_inr == 0 {
            return send_json_error(stream, "400 Bad Request", "Starter Trial is already free");
        }
        let studio_name = db
            .users
            .iter()
            .find(|u| u.email.eq_ignore_ascii_case(&auth_email))
            .map(|u| u.studio_name.clone())
            .unwrap_or_else(|| auth_email.clone());

        let ts = now_secs();
        db.next_id += 1;
        let status = if payload.method == "razorpay_verified" { "paid" } else { "pending" };
        let record = PaymentRecord {
            id: format!("pay-{}", db.next_id),
            email: auth_email.clone(),
            studio_name,
            plan: payload.plan.clone(),
            amount_inr,
            method: payload.method.clone(),
            reference_id: ref_id.to_string(),
            status: status.to_string(),
            created_at: ts,
        };
        if status == "paid" {
            if let Some(u) = db.users.iter_mut().find(|u| u.email.eq_ignore_ascii_case(&auth_email)) {
                u.active_plan = payload.plan;
                u.plan_expires_at = ts + duration_secs;
            }
        }
        db.payments.insert(0, record.clone());
        db.save(&ctx.db_path);
        return send_json(stream, "201 Created", &record);
    }

    // Automated Razorpay / Cashfree payment webhook endpoint
    if req.method == "POST" && path == "/api/payments/webhook" {
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid webhook JSON");
        };
        let email = val.get("email").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
        let plan = val.get("plan").and_then(|v| v.as_str()).unwrap_or("event");
        let ref_id = val.get("payment_id").and_then(|v| v.as_str()).unwrap_or("webhook_ref");
        if email.is_empty() {
            return send_json_error(stream, "400 Bad Request", "Missing email in webhook");
        }
        let (amount_inr, duration_secs) = plan_details(plan);
        let ts = now_secs();
        let mut db = ctx.db.lock().unwrap();
        db.next_id += 1;
        let studio_name = db
            .users
            .iter()
            .find(|u| u.email.eq_ignore_ascii_case(&email))
            .map(|u| u.studio_name.clone())
            .unwrap_or_else(|| email.clone());
        let record = PaymentRecord {
            id: format!("pay-{}", db.next_id),
            email: email.clone(),
            studio_name,
            plan: plan.to_string(),
            amount_inr,
            method: "webhook".to_string(),
            reference_id: ref_id.to_string(),
            status: "paid".to_string(),
            created_at: ts,
        };
        if let Some(u) = db.users.iter_mut().find(|u| u.email.eq_ignore_ascii_case(&email)) {
            u.active_plan = plan.to_string();
            u.plan_expires_at = ts + duration_secs;
        }
        db.payments.insert(0, record.clone());
        db.save(&ctx.db_path);
        return send_json(stream, "200 OK", &record);
    }

    // Admin Overview (locked to ADMIN_EMAIL)
    if req.method == "GET" && path == "/api/admin/overview" {
        let db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in");
        };
        if !is_admin_user(&auth_email) {
            return send_json_error(stream, "403 Forbidden", "Admin access required");
        }

        let total_revenue_inr: u64 = db
            .payments
            .iter()
            .filter(|p| p.status == "paid")
            .map(|p| p.amount_inr as u64)
            .sum();

        let users: Vec<UserSummary> = db
            .users
            .iter()
            .map(|u| {
                let user_events: Vec<&EventGallery> = db
                    .events
                    .iter()
                    .filter(|e| e.owner_email.eq_ignore_ascii_case(&u.email))
                    .collect();
                let total_photos: usize = user_events.iter().map(|e| e.photos.len()).sum();
                let last_login = db
                    .login_logs
                    .iter()
                    .find(|l| l.email.eq_ignore_ascii_case(&u.email))
                    .map(|l| l.timestamp)
                    .unwrap_or(0);
                UserSummary {
                    email: u.email.clone(),
                    studio_name: u.studio_name.clone(),
                    active_plan: u.active_plan.clone(),
                    plan_expires_at: u.plan_expires_at,
                    event_count: user_events.len(),
                    total_photos,
                    last_login,
                }
            })
            .collect();

        let active_paid_users = users.iter().filter(|u| u.active_plan != "free").count();
        let total_events = db.events.len();
        let total_photos: usize = db.events.iter().map(|e| e.photos.len()).sum();

        let overview = AdminOverview {
            total_revenue_inr,
            total_users: users.len(),
            active_paid_users,
            total_events,
            total_photos,
            users,
            payments: db.payments.clone(),
            login_logs: db.login_logs.clone(),
        };
        return send_json(stream, "200 OK", &overview);
    }

    // Admin approve/reject pending UPI payment
    if req.method == "POST" && path == "/api/admin/payments/review" {
        let Ok(payload) = serde_json::from_slice::<AdminApproveRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid review payload");
        };
        let mut db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in");
        };
        if !is_admin_user(&auth_email) {
            return send_json_error(stream, "403 Forbidden", "Admin access required");
        }

        let mut target_email = String::new();
        let mut target_plan = String::new();
        let mut found = false;
        if let Some(p) = db.payments.iter_mut().find(|p| p.id == payload.payment_id) {
            p.status = if payload.approve { "paid" } else { "rejected" }.to_string();
            target_email = p.email.clone();
            target_plan = p.plan.clone();
            found = true;
        }
        if !found {
            return send_json_error(stream, "404 Not Found", "Payment record not found");
        }
        if payload.approve {
            let (_, duration_secs) = plan_details(&target_plan);
            let ts = now_secs();
            if let Some(u) = db.users.iter_mut().find(|u| u.email.eq_ignore_ascii_case(&target_email)) {
                u.active_plan = target_plan;
                u.plan_expires_at = ts + duration_secs;
            }
            for evt in db.events.iter_mut().filter(|e| e.owner_email.eq_ignore_ascii_case(&target_email)) {
                evt.show_branding = true;
            }
        }
        db.save(&ctx.db_path);
        return send_json(stream, "200 OK", &serde_json::json!({ "ok": true }));
    }

    // Update studio branding (name + contact phone) and sync to all owned galleries
    if req.method == "POST" && path == "/api/studio/branding" {
        let Ok(payload) = serde_json::from_slice::<BrandingUpdateRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid branding payload");
        };
        let mut db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in");
        };
        let s_name = payload.studio_name.trim().to_string();
        let s_phone = payload.studio_phone.trim().to_string();
        let mut out_plan = "free".to_string();
        let mut out_logo = String::new();
        if let Some(u) = db.users.iter_mut().find(|u| u.email.eq_ignore_ascii_case(&auth_email)) {
            if !s_name.is_empty() {
                u.studio_name = s_name.clone();
            }
            u.studio_phone = s_phone.clone();
            out_plan = u.active_plan.clone();
            out_logo = u.studio_logo_url.clone();
        }
        let show = out_plan != "free" || is_admin_user(&auth_email);
        for evt in db.events.iter_mut().filter(|e| e.owner_email.eq_ignore_ascii_case(&auth_email)) {
            if !s_name.is_empty() {
                evt.studio_name = s_name.clone();
            }
            evt.studio_phone = s_phone.clone();
            evt.show_branding = show;
        }
        db.save(&ctx.db_path);
        let tok = req.auth_token.clone().unwrap_or_default();
        return send_json(
            stream,
            "200 OK",
            &StudioSession {
                email: auth_email.clone(),
                studio_name: s_name,
                token: tok,
                is_admin: is_admin_user(&auth_email),
                active_plan: out_plan,
                studio_phone: s_phone,
                studio_logo_url: out_logo,
            },
        );
    }

    // Upload studio logo image and sync to all owned galleries
    if req.method == "POST" && path == "/api/studio/logo" {
        let mut db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in");
        };
        let raw_name = query_param(&req.query, "filename").unwrap_or_else(|| "logo.png".to_string());
        let clean_name = Path::new(&raw_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("logo.png")
            .to_string();
        let slug: String = auth_email
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let logo_dir = ctx.root.join("data").join("uploads").join("logos").join(&slug);
        if fs::create_dir_all(&logo_dir).is_err() {
            return send_json_error(stream, "500 Internal Server Error", "Failed to create logo dir");
        }
        if fs::write(logo_dir.join(&clean_name), &req.body).is_err() {
            return send_json_error(stream, "500 Internal Server Error", "Failed to save logo");
        }
        let logo_url = format!("/data/uploads/logos/{slug}/{clean_name}");
        let mut out_name = auth_email.clone();
        let mut out_phone = String::new();
        let mut out_plan = "free".to_string();
        if let Some(u) = db.users.iter_mut().find(|u| u.email.eq_ignore_ascii_case(&auth_email)) {
            u.studio_logo_url = logo_url.clone();
            out_name = u.studio_name.clone();
            out_phone = u.studio_phone.clone();
            out_plan = u.active_plan.clone();
        }
        let show = out_plan != "free" || is_admin_user(&auth_email);
        for evt in db.events.iter_mut().filter(|e| e.owner_email.eq_ignore_ascii_case(&auth_email)) {
            evt.studio_logo_url = logo_url.clone();
            evt.show_branding = show;
        }
        db.save(&ctx.db_path);
        let tok = req.auth_token.clone().unwrap_or_default();
        return send_json(
            stream,
            "200 OK",
            &StudioSession {
                email: auth_email.clone(),
                studio_name: out_name,
                token: tok,
                is_admin: is_admin_user(&auth_email),
                active_plan: out_plan,
                studio_phone: out_phone,
                studio_logo_url: logo_url,
            },
        );
    }

    // List studio's events (requires valid Bearer session token)
    if req.method == "GET" && path == "/api/events" {
        let db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in to view studio galleries");
        };
        let events: Vec<EventGallery> = db
            .events
            .iter()
            .filter(|e| e.owner_email.eq_ignore_ascii_case(&auth_email))
            .cloned()
            .collect();
        return send_json(stream, "200 OK", &events);
    }

    // Create new event (requires valid Bearer session token)
    if req.method == "POST" && path == "/api/events" {
        let Ok(payload) = serde_json::from_slice::<CreateEventRequest>(&req.body) else {
            return send_json_error(stream, "400 Bad Request", "Invalid event payload");
        };
        let mut db = ctx.db.lock().unwrap();
        let Some(auth_email) = authenticated_email(&db, req) else {
            return send_json_error(stream, "401 Unauthorized", "Please sign in to create a gallery");
        };

        // Enforce per-plan gallery quota (bypassed for Admin/Founder and Studio Monthly/Annual)
        let active_plan = db
            .users
            .iter()
            .find(|u| u.email.eq_ignore_ascii_case(&auth_email))
            .map(|u| u.active_plan.clone())
            .unwrap_or_else(|| "free".to_string());
        let (max_events, _) = plan_limits(&auth_email, &active_plan);
        if let Some(limit) = max_events {
            let existing_count = db
                .events
                .iter()
                .filter(|e| e.owner_email.eq_ignore_ascii_case(&auth_email))
                .count();
            if existing_count >= limit {
                return send_json_error(
                    stream,
                    "403 Forbidden",
                    &format!(
                        "Your {active_plan} plan allows at most {limit} event gallery. Upgrade to Studio Monthly or Annual for unlimited galleries."
                    ),
                );
            }
        }

        db.next_id += 1;
        let id = unique_event_id(db.next_id);
        let photos = if payload.seed_demo {
            vec![
                ("ICFY_1001.jpg", "/demo/icfy_01.jpg"),
                ("ICFY_1002.jpg", "/demo/icfy_02.jpg"),
                ("ICFY_1003.jpg", "/demo/icfy_03.jpg"),
                ("ICFY_1004.jpg", "/demo/icfy_04.jpg"),
                ("ICFY_1005.jpg", "/demo/icfy_05.jpg"),
                ("ICFY_1006.jpg", "/demo/icfy_06.jpg"),
            ]
            .into_iter()
            .map(|(f, u)| GalleryPhoto {
                filename: f.to_string(),
                url: u.to_string(),
                thumb_url: u.to_string(),
                selected: false,
                note: String::new(),
            })
            .collect()
        } else {
            Vec::new()
        };

        let (u_name, u_phone, u_logo, show_branding) = db
            .users
            .iter()
            .find(|u| u.email.eq_ignore_ascii_case(&auth_email))
            .map(|u| {
                (
                    u.studio_name.clone(),
                    u.studio_phone.clone(),
                    u.studio_logo_url.clone(),
                    u.active_plan != "free" || is_admin_user(&u.email),
                )
            })
            .unwrap_or_else(|| (payload.studio_name.clone(), String::new(), String::new(), is_admin_user(&auth_email)));

        let evt = EventGallery {
            id,
            owner_email: auth_email,
            studio_name: if u_name.is_empty() { payload.studio_name } else { u_name },
            studio_phone: u_phone,
            studio_logo_url: u_logo,
            show_branding,
            couple_name: payload.couple_name,
            pin: payload.pin,
            max_picks: payload.max_picks,
            plan: payload.plan,
            submitted: false,
            photos,
        };
        db.events.insert(0, evt.clone());
        db.save(&ctx.db_path);
        return send_json(stream, "201 Created", &evt);
    }

    if let Some(rest) = path.strip_prefix("/api/events/") {
        let parts: Vec<&str> = rest.split('/').collect();
        let event_id = parts[0];

        // Delete gallery (studio owner only)
        if parts.len() == 1 && req.method == "DELETE" {
            let mut db = ctx.db.lock().unwrap();
            let Some(auth_email) = authenticated_email(&db, req) else {
                return send_json_error(stream, "401 Unauthorized", "Please sign in");
            };
            let Some(pos) = db.events.iter().position(|e| e.id == event_id) else {
                return send_json_error(stream, "404 Not Found", "Event not found");
            };
            if !db.events[pos].owner_email.eq_ignore_ascii_case(&auth_email) {
                return send_json_error(stream, "403 Forbidden", "Not gallery owner");
            }
            db.events.remove(pos);
            db.save(&ctx.db_path);
            drop(db);
            let upload_dir = ctx.root.join("data").join("uploads").join(event_id);
            let _ = fs::remove_dir_all(upload_dir);
            return send_json(stream, "200 OK", &serde_json::json!({ "deleted": true }));
        }

        // Public gallery metadata (does NOT leak photos or PIN before PIN verification)
        if parts.len() == 1 && req.method == "GET" {
            let db = ctx.db.lock().unwrap();
            let Some(evt) = db.events.iter().find(|e| e.id == event_id) else {
                return send_json_error(stream, "404 Not Found", "Event not found");
            };
            let info = GalleryPublicInfo {
                id: evt.id.clone(),
                studio_name: evt.studio_name.clone(),
                studio_phone: evt.studio_phone.clone(),
                studio_logo_url: evt.studio_logo_url.clone(),
                show_branding: evt.show_branding,
                couple_name: evt.couple_name.clone(),
                max_picks: evt.max_picks,
                photo_count: evt.photos.len(),
                requires_pin: !evt.pin.trim().is_empty(),
            };
            return send_json(stream, "200 OK", &info);
        }

        // Verify 4-digit client PIN (or studio owner token) to unlock photos
        if parts.len() == 2 && parts[1] == "verify-pin" && req.method == "POST" {
            let Ok(payload) = serde_json::from_slice::<VerifyPinRequest>(&req.body) else {
                return send_json_error(stream, "400 Bad Request", "Invalid PIN payload");
            };
            let db = ctx.db.lock().unwrap();
            let Some(evt) = db.events.iter().find(|e| e.id == event_id) else {
                return send_json_error(stream, "404 Not Found", "Event not found");
            };
            let is_owner = authenticated_email(&db, req)
                .map(|em| em.eq_ignore_ascii_case(&evt.owner_email))
                .unwrap_or(false);
            if !is_owner && evt.pin.trim() != payload.pin.trim() {
                return send_json_error(
                    stream,
                    "403 Forbidden",
                    "Incorrect PIN. Please check the 4-digit PIN from your photographer.",
                );
            }
            return send_json(stream, "200 OK", evt);
        }

        // Upload proof photos or thumbnails (`?thumb=1`) (studio owner only)
        if parts.len() == 2 && parts[1] == "upload" && req.method == "POST" {
            let is_thumb = query_param(&req.query, "thumb").as_deref() == Some("1");
            {
                let db = ctx.db.lock().unwrap();
                let Some(auth_email) = authenticated_email(&db, req) else {
                    return send_json_error(stream, "401 Unauthorized", "Please sign in to upload photos");
                };
                if let Some(evt) = db.events.iter().find(|e| e.id == event_id) {
                    if !evt.owner_email.eq_ignore_ascii_case(&auth_email) {
                        return send_json_error(stream, "403 Forbidden", "Not gallery owner");
                    }
                }
                if !is_thumb {
                    let active_plan = db
                        .users
                        .iter()
                        .find(|u| u.email.eq_ignore_ascii_case(&auth_email))
                        .map(|u| u.active_plan.clone())
                        .unwrap_or_else(|| "free".to_string());
                    let (_, max_photos) = plan_limits(&auth_email, &active_plan);
                    if let Some(limit) = max_photos {
                        let total_photos: usize = db
                            .events
                            .iter()
                            .filter(|e| e.owner_email.eq_ignore_ascii_case(&auth_email))
                            .map(|e| e.photos.len())
                            .sum();
                        if total_photos >= limit {
                            return send_json_error(
                                stream,
                                "403 Forbidden",
                                &format!(
                                    "Cumulative photo limit ({limit} photos) reached on your {active_plan} plan. Upgrade to upload more."
                                ),
                            );
                        }
                    }
                }
            }

            let raw_name = query_param(&req.query, "filename").unwrap_or_else(|| "photo.jpg".to_string());
            let clean_name = Path::new(&raw_name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("photo.jpg")
                .to_string();

            let upload_dir = if is_thumb {
                ctx.root.join("data").join("uploads").join(event_id).join("thumbs")
            } else {
                ctx.root.join("data").join("uploads").join(event_id)
            };
            if fs::create_dir_all(&upload_dir).is_err() {
                return send_json_error(stream, "500 Internal Server Error", "Failed to create upload dir");
            }
            let file_path = upload_dir.join(&clean_name);
            if fs::write(&file_path, &req.body).is_err() {
                return send_json_error(stream, "500 Internal Server Error", "Failed to write uploaded file");
            }

            let url = if is_thumb {
                format!("/data/uploads/{event_id}/thumbs/{clean_name}")
            } else {
                format!("/data/uploads/{event_id}/{clean_name}")
            };
            let mut db = ctx.db.lock().unwrap();
            let Some(evt) = db.events.iter_mut().find(|e| e.id == event_id) else {
                return send_json_error(stream, "404 Not Found", "Event not found");
            };
            if let Some(existing) = evt.photos.iter_mut().find(|p| p.filename == clean_name) {
                if is_thumb {
                    existing.thumb_url = url;
                } else {
                    existing.url = url;
                }
            } else {
                evt.photos.push(GalleryPhoto {
                    filename: clean_name.clone(),
                    url: if is_thumb { format!("/data/uploads/{event_id}/{clean_name}") } else { url.clone() },
                    thumb_url: if is_thumb { url } else { String::new() },
                    selected: false,
                    note: String::new(),
                });
            }
            let photo_count = evt.photos.len();
            db.save(&ctx.db_path);
            return send_json(
                stream,
                "200 OK",
                &UploadPhotoResponse {
                    filename: clean_name,
                    photo_count,
                },
            );
        }

        // Save couple selection (requires matching PIN or studio owner token)
        if parts.len() == 2 && parts[1] == "selection" && req.method == "POST" {
            let Ok(payload) = serde_json::from_slice::<SelectionUpdateRequest>(&req.body) else {
                return send_json_error(stream, "400 Bad Request", "Invalid selection payload");
            };
            let mut db = ctx.db.lock().unwrap();
            let is_owner = authenticated_email(&db, req);
            let Some(evt) = db.events.iter_mut().find(|e| e.id == event_id) else {
                return send_json_error(stream, "404 Not Found", "Event not found");
            };
            let owner_ok = is_owner
                .map(|em| em.eq_ignore_ascii_case(&evt.owner_email))
                .unwrap_or(false);
            if !owner_ok && evt.pin.trim() != payload.pin.trim() {
                return send_json_error(stream, "403 Forbidden", "Invalid gallery PIN");
            }
            for patch in payload.photos {
                if let Some(p) = evt.photos.iter_mut().find(|p| p.filename == patch.filename) {
                    p.selected = patch.selected;
                    p.note = patch.note;
                }
            }
            evt.submitted = payload.submitted;
            let updated = evt.clone();
            db.save(&ctx.db_path);
            return send_json(stream, "200 OK", &updated);
        }

        // Auto-copy picked RAWs or JPGs into Selected_<N>_RAWs/Photos (studio owner only)
        if parts.len() == 2 && parts[1] == "copy-raws" && req.method == "POST" {
            let Ok(payload) = serde_json::from_slice::<CopyRawsRequest>(&req.body) else {
                return send_json_error(stream, "400 Bad Request", "Invalid copy-raws payload");
            };
            let raw_dir = PathBuf::from(payload.raw_dir.trim());
            if !raw_dir.is_dir() {
                return send_json_error(stream, "400 Bad Request", "Folder path does not exist");
            }

            let db = ctx.db.lock().unwrap();
            let Some(auth_email) = authenticated_email(&db, req) else {
                return send_json_error(stream, "401 Unauthorized", "Please sign in to copy files");
            };
            let Some(evt) = db.events.iter().find(|e| e.id == event_id).cloned() else {
                return send_json_error(stream, "404 Not Found", "Event not found");
            };
            if !evt.owner_email.eq_ignore_ascii_case(&auth_email) {
                return send_json_error(stream, "403 Forbidden", "Not gallery owner");
            }
            drop(db);

            let selected: Vec<&GalleryPhoto> = evt.photos.iter().filter(|p| p.selected).collect();
            let raw_exts = ["arw", "cr3", "cr2", "nef", "dng", "raf", "orf", "rw2", "pef", "srw"];
            let img_exts = ["jpg", "jpeg", "png", "webp", "tif", "tiff"];

            let mut raw_map: HashMap<String, PathBuf> = HashMap::new();
            let mut img_map: HashMap<String, PathBuf> = HashMap::new();
            if let Ok(entries) = fs::read_dir(&raw_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            let key = stem.to_ascii_lowercase();
                            if raw_exts.contains(&ext.as_str()) {
                                raw_map.insert(key, p);
                            } else if img_exts.contains(&ext.as_str()) {
                                img_map.insert(key, p);
                            }
                        }
                    }
                }
            }

            let has_any_raw = selected.iter().any(|photo| {
                let stem = Path::new(&photo.filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&photo.filename)
                    .to_ascii_lowercase();
                raw_map.contains_key(&stem)
            });

            let folder_label = if has_any_raw { "RAWs" } else { "Photos" };
            let dest_dir = raw_dir.join(format!("Selected_{}_{}", selected.len(), folder_label));
            if fs::create_dir_all(&dest_dir).is_err() {
                return send_json_error(stream, "500 Internal Server Error", "Cannot create destination folder");
            }

            let mut copied = Vec::new();
            let mut missing = Vec::new();
            let mut notes_lines = Vec::new();

            for photo in &selected {
                let stem = Path::new(&photo.filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&photo.filename)
                    .to_ascii_lowercase();
                if let Some(src_path) = raw_map.get(&stem).or_else(|| img_map.get(&stem)) {
                    if let Some(fname) = src_path.file_name() {
                        let dst_path = dest_dir.join(fname);
                        if fs::copy(src_path, &dst_path).is_ok() {
                            copied.push(fname.to_string_lossy().to_string());
                        }
                    }
                } else {
                    missing.push(photo.filename.clone());
                }
                if !photo.note.trim().is_empty() {
                    notes_lines.push(format!("{} - {}", photo.filename, photo.note.trim()));
                }
            }

            let mut notes_written = false;
            if !notes_lines.is_empty() {
                notes_written = fs::write(dest_dir.join("Client_Notes.txt"), notes_lines.join("\n")).is_ok();
            }

            let resp = CopyRawsResponse {
                copied,
                missing,
                dest_dir: dest_dir.to_string_lossy().to_string(),
                notes_written,
            };
            return send_json(stream, "200 OK", &resp);
        }
    }

    send_json_error(stream, "404 Not Found", "Unknown API route")
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for kv in query.split('&') {
        if let Some((k, v)) = kv.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn send_json<T: Serialize>(stream: &mut TcpStream, status: &str, value: &T) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    let _ = write_response(stream, status, "application/json; charset=utf-8", &body);
}

fn send_json_error(stream: &mut TcpStream, status: &str, message: &str) {
    let body = serde_json::json!({ "error": message }).to_string();
    let _ = write_response(stream, status, "application/json; charset=utf-8", body.as_bytes());
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let decoded = percent_decode(rel);
    let mut joined = root.to_path_buf();
    for component in Path::new(&decoded).components() {
        match component {
            Component::Normal(part) => joined.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(joined)
}

fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "json" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn write_response(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> std::io::Result<()> {
    let cache_ctrl = if mime.starts_with("text/html")
        || mime.contains("javascript")
        || mime == "application/wasm"
    {
        "no-store, no-cache, must-revalidate"
    } else {
        "no-cache"
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: {cache_ctrl}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
