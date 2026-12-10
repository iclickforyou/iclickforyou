//! Studio Dashboard, Auth (Password + OTP), Photo Uploader, File Auto-Copy, and PIN-Gated Client Gallery.

use crate::api;
use crate::models::*;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Event, HtmlInputElement, Window};

pub fn render_login_view(
    window: &Window,
    document: &Document,
    on_success: Rc<dyn Fn()>,
    default_signup: bool,
) -> Result<(), JsValue> {
    let root = document
        .get_element_by_id("app")
        .ok_or_else(|| JsValue::from_str("missing #app"))?;

    let (tab_pw_cls, tab_otp_cls, pw_panel_cls, otp_panel_cls) = if default_signup {
        (
            "rounded-full py-2 text-zinc-400 transition hover:text-ivory",
            "rounded-full bg-gold py-2 text-black transition",
            "hidden space-y-4",
            "space-y-4",
        )
    } else {
        (
            "rounded-full bg-gold py-2 text-black transition",
            "rounded-full py-2 text-zinc-400 transition hover:text-ivory",
            "space-y-4",
            "hidden space-y-4",
        )
    };

    root.set_inner_html(&format!(
        r##"<div class="min-h-screen bg-room text-ivory flex flex-col">
  {nav}
  <main class="flex-1 flex items-center justify-center px-4 py-16">
    <div class="w-full max-w-md rounded-2xl border border-room-line bg-room-card p-8 shadow-[0_0_80px_-30px_rgba(232,168,73,0.35)]">
      <h1 class="font-serif text-3xl font-semibold text-ivory text-center">Photographer Studio Access</h1>
      <p class="mt-2 text-center text-sm text-zinc-400">Sign in with your email &amp; PIN/password, or verify your email once to sign up.</p>

      <div class="mt-5 grid grid-cols-2 gap-2 rounded-full border border-room-line bg-room p-1 text-xs font-semibold">
        <button id="tab-pw" type="button" class="{tab_pw_cls}">Sign In</button>
        <button id="tab-otp" type="button" class="{tab_otp_cls}">Create Account</button>
      </div>

      <div class="mt-5 space-y-4">
        <div>
          <label for="login-email" class="block text-xs font-medium text-zinc-300 mb-1.5">Studio Email</label>
          <input id="login-email" type="email" placeholder="studio@example.com" class="w-full rounded-lg border border-room-line bg-room px-3.5 py-2.5 text-sm text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
        </div>

        <div id="pw-panel" class="{pw_panel_cls}">
          <div>
            <label for="login-password" class="block text-xs font-medium text-zinc-300 mb-1.5">Login PIN or Password</label>
            <input id="login-password" type="password" placeholder="Enter your 4+ char PIN or password" class="w-full rounded-lg border border-room-line bg-room px-3.5 py-2.5 text-sm text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
          </div>
          <button id="login-submit-btn" type="button" class="w-full rounded-full bg-gold py-3 text-sm font-semibold text-black transition hover:brightness-110">Sign In →</button>
        </div>

        <div id="otp-panel" class="{otp_panel_cls}">
          <div>
            <label for="login-studio" class="block text-xs font-medium text-zinc-300 mb-1.5">Studio Name</label>
            <input id="login-studio" type="text" placeholder="e.g. Royal Frames Studio" class="w-full rounded-lg border border-room-line bg-room px-3.5 py-2.5 text-sm text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
          </div>
          <div>
            <label for="signup-password" class="block text-xs font-medium text-zinc-300 mb-1.5">Create Login PIN or Password (min 4 chars)</label>
            <input id="signup-password" type="password" placeholder="e.g. 4-digit PIN or password" class="w-full rounded-lg border border-room-line bg-room px-3.5 py-2.5 text-sm text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
          </div>
          <button id="otp-request-btn" type="button" class="w-full rounded-full border border-gold/60 py-2.5 text-xs font-semibold text-gold transition hover:bg-gold hover:text-black">Send Verification OTP to Email</button>
          <div>
            <label for="login-otp" class="block text-xs font-medium text-zinc-300 mb-1.5">Enter 6-Digit Email OTP (one-time verification)</label>
            <input id="login-otp" type="text" maxlength="6" placeholder="123456" class="w-full rounded-lg border border-room-line bg-room px-3.5 py-2.5 text-sm tracking-widest text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
          </div>
          <button id="otp-verify-btn" type="button" class="w-full rounded-full bg-gold py-3 text-sm font-semibold text-black transition hover:brightness-110">Verify Email &amp; Create Account →</button>
        </div>
      </div>

      <p id="login-status" class="hidden mt-4 rounded-lg border border-gold/40 bg-room px-3.5 py-2.5 text-xs text-gold"></p>
      <p class="mt-6 text-center text-xs text-zinc-500">Email verification is required once at signup. Future logins use your Email + PIN/Password.</p>
    </div>
  </main>
</div>"##,
        nav = crate::render_subpage_nav()
    ));

    // Tab switching
    if let (Some(tab_pw), Some(tab_otp)) = (
        document.get_element_by_id("tab-pw"),
        document.get_element_by_id("tab-otp"),
    ) {
        let doc = document.clone();
        let cb_pw = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            set_hidden(&doc, "pw-panel", false);
            set_hidden(&doc, "otp-panel", true);
            set_class(&doc, "tab-pw", "rounded-full bg-gold py-2 text-black transition");
            set_class(&doc, "tab-otp", "rounded-full py-2 text-zinc-400 transition hover:text-ivory");
        });
        tab_pw.add_event_listener_with_callback("click", cb_pw.as_ref().unchecked_ref())?;
        cb_pw.forget();

        let doc = document.clone();
        let cb_otp = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            set_hidden(&doc, "pw-panel", true);
            set_hidden(&doc, "otp-panel", false);
            set_class(&doc, "tab-otp", "rounded-full bg-gold py-2 text-black transition");
            set_class(&doc, "tab-pw", "rounded-full py-2 text-zinc-400 transition hover:text-ivory");
        });
        tab_otp.add_event_listener_with_callback("click", cb_otp.as_ref().unchecked_ref())?;
        cb_otp.forget();
    }

    // Sign In with Email + PIN/Password
    if let Some(btn) = document.get_element_by_id("login-submit-btn") {
        let doc = document.clone();
        let win = window.clone();
        let on_ok = Rc::clone(&on_success);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let email = input_val(&doc, "login-email");
            let password = input_val(&doc, "login-password");
            if email.trim().is_empty() || password.trim().len() < 4 {
                set_status(&doc, "login-status", "Enter your email and a 4+ char PIN or password.");
                return;
            }
            set_status(&doc, "login-status", "Signing in...");
            let doc2 = doc.clone();
            let win2 = win.clone();
            let ok = Rc::clone(&on_ok);
            spawn_local(async move {
                match api::login(email, String::new(), password).await {
                    Ok(_) => {
                        if let Ok(h) = win2.history() {
                            let _ = h.push_state_with_url(&JsValue::NULL, "", Some("/dashboard"));
                        }
                        ok();
                    }
                    Err(err) => set_status(&doc2, "login-status", &format!("Sign in failed: {err}")),
                }
            });
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // Signup OTP request
    if let Some(btn) = document.get_element_by_id("otp-request-btn") {
        let doc = document.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let email = input_val(&doc, "login-email");
            let studio = input_val(&doc, "login-studio");
            if email.trim().is_empty() || !email.contains('@') {
                set_status(&doc, "login-status", "Enter a valid email address first.");
                return;
            }
            set_status(&doc, "login-status", "Sending 6-digit verification OTP...");
            let doc2 = doc.clone();
            spawn_local(async move {
                match api::request_signup_otp(email, studio).await {
                    Ok(res) => set_status(&doc2, "login-status", &res.message),
                    Err(err) => set_status(&doc2, "login-status", &format!("OTP error: {err}")),
                }
            });
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // Signup OTP verification + PIN/Password creation
    if let Some(btn) = document.get_element_by_id("otp-verify-btn") {
        let doc = document.clone();
        let win = window.clone();
        let on_ok = Rc::clone(&on_success);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let email = input_val(&doc, "login-email");
            let studio = input_val(&doc, "login-studio");
            let password = input_val(&doc, "signup-password");
            let otp = input_val(&doc, "login-otp");
            if email.trim().is_empty() || password.trim().len() < 4 || otp.trim().len() < 6 {
                set_status(&doc, "login-status", "Enter your email, a 4+ char Login PIN/Password, and the 6-digit OTP.");
                return;
            }
            set_status(&doc, "login-status", "Verifying email & creating account...");
            let doc2 = doc.clone();
            let win2 = win.clone();
            let ok = Rc::clone(&on_ok);
            spawn_local(async move {
                match api::verify_signup(email, studio, password, otp).await {
                    Ok(_) => {
                        if let Ok(h) = win2.history() {
                            let _ = h.push_state_with_url(&JsValue::NULL, "", Some("/dashboard"));
                        }
                        ok();
                    }
                    Err(err) => set_status(&doc2, "login-status", &format!("Verification failed: {err}")),
                }
            });
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}

pub fn render_dashboard_view(
    window: &Window,
    document: &Document,
    session: &StudioSession,
    default_plan: &str,
    on_navigate: Rc<dyn Fn(&str)>,
) -> Result<(), JsValue> {
    let root = document
        .get_element_by_id("app")
        .ok_or_else(|| JsValue::from_str("missing #app"))?;

    let admin_btn_html = if session.is_admin {
        r##"<a href="/admin" class="rounded-full bg-gold/15 border border-gold/50 px-3.5 py-1.5 text-xs font-semibold text-gold transition hover:bg-gold hover:text-black">Admin Panel</a>"##
    } else {
        ""
    };

    let checkout_html = match default_plan {
        "event" | "wedding" | "monthly" | "annual" => {
            let (plan_title, plan_amt) = match default_plan {
                "wedding" => ("Mega Wedding Pass", 149),
                "monthly" => ("Studio Monthly", 299),
                "annual" => ("Studio Annual", 1499),
                _ => ("Event Pass", 99),
            };
            let upi_href = format!(
                "upi://pay?pa=kashyapd105@upi&pn=IclickforYou&am={plan_amt}&cu=INR&tn=Plan-{default_plan}"
            );
            format!(
                r##"<section class="rounded-2xl border border-room-line bg-room-card p-6 flex flex-wrap items-center justify-between gap-4">
      <div>
        <span class="text-xs font-semibold text-gold uppercase tracking-wider">UPI Plan Checkout</span>
        <h2 class="mt-1 font-serif text-2xl font-semibold text-ivory">{plan_title} — ₹{plan_amt}</h2>
        <p class="mt-1 text-xs text-zinc-400">Pay ₹{plan_amt} via any UPI app to <span class="font-mono text-zinc-200">kashyapd105@upi</span> and enter your 12-digit UTR to activate.</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <a href="{upi_href}" class="rounded-full border border-gold/60 px-4 py-2 text-xs font-semibold text-gold transition hover:bg-gold hover:text-black">Pay ₹{plan_amt} via UPI</a>
        <input id="upi-utr-input" type="text" placeholder="Enter UPI UTR / Ref ID" class="rounded-lg border border-room-line bg-room px-3 py-2 text-xs text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
        <button id="upi-submit-btn" type="button" class="rounded-full bg-gold px-4 py-2 text-xs font-semibold text-black transition hover:brightness-110">Submit Payment</button>
      </div>
      <p id="upi-checkout-status" class="hidden w-full text-xs text-gold"></p>
    </section>"##
            )
        }
        _ => String::new(),
    };

    let branding_badge = if session.active_plan != "free" || session.is_admin {
        r#"<span class="rounded-full bg-emerald-600/20 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-400">Active on Client Galleries</span>"#
    } else {
        r#"<span class="rounded-full bg-gold/15 px-2.5 py-0.5 text-[11px] font-semibold text-gold">Unlocks when you purchase any Pass</span>"#
    };
    let logo_preview_src = if session.studio_logo_url.trim().is_empty() {
        "/demo/iclickforyou_logo.jpg"
    } else {
        session.studio_logo_url.as_str()
    };

    let plan_badge = if session.email.eq_ignore_ascii_case("kashyapd105@gmail.com") {
        "Founder · Unlimited".to_string()
    } else if session.is_admin {
        "Admin · Unlimited".to_string()
    } else {
        match session.active_plan.as_str() {
            "event" => "Event Pass (5,000 photos)".to_string(),
            "wedding" => "Mega Wedding (8,000 photos)".to_string(),
            "monthly" => "Studio Monthly (Unlimited)".to_string(),
            "annual" => "Studio Annual (Unlimited)".to_string(),
            _ => "Free (1 gallery · 3,000 photos)".to_string(),
        }
    };

    root.set_inner_html(&format!(
        r##"<div class="min-h-screen bg-room text-ivory flex flex-col">
  <nav class="sticky top-0 z-40 border-b border-room-line bg-room/85 backdrop-blur-md">
    <div class="mx-auto flex max-w-6xl items-center justify-between px-4 py-3">
      <a class="flex items-center gap-2 font-serif text-2xl" href="/">{aperture} IclickforYou</a>
      <div class="flex items-center gap-3 text-sm">
        <span class="hidden md:inline rounded-full border border-room-line bg-room-card px-3 py-1 text-xs text-gold">{plan_badge}</span>
        <span class="hidden sm:inline text-zinc-400">{studio} <span class="text-zinc-600">({email})</span></span>
        {admin_btn_html}
        <button id="logout-btn" class="rounded-full border border-room-line px-4 py-1.5 text-xs text-zinc-300 transition hover:border-gold">Sign out</button>
      </div>
    </div>
  </nav>

  <main class="mx-auto w-full max-w-6xl flex-1 px-4 py-10 space-y-10">
    {checkout_html}

    <section class="rounded-2xl border border-room-line bg-room-card p-6 space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 class="font-serif text-2xl font-semibold text-ivory">Studio Branding (Client Gallery Header)</h2>
          <p class="mt-0.5 text-xs text-zinc-400">Your studio name, uploaded logo, and contact number appear on your clients' galleries once you purchase a pass.</p>
        </div>
        {branding_badge}
      </div>
      <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4 items-end">
        <div>
          <label class="block text-xs text-zinc-400 mb-1">Studio Name</label>
          <input id="brand-name-input" type="text" value="{studio}" placeholder="Your Studio Name" class="w-full rounded-lg border border-room-line bg-room px-3 py-2 text-sm text-ivory focus:border-gold focus:outline-none">
        </div>
        <div>
          <label class="block text-xs text-zinc-400 mb-1">Contact Number (WhatsApp / Call)</label>
          <input id="brand-phone-input" type="text" value="{studio_phone}" placeholder="e.g. 9876543210" class="w-full rounded-lg border border-room-line bg-room px-3 py-2 text-sm text-ivory focus:border-gold focus:outline-none">
        </div>
        <div>
          <label class="block text-xs text-zinc-400 mb-1">Studio Logo</label>
          <div class="flex items-center gap-3">
            <img id="brand-logo-preview" src="{logo_preview_src}" alt="Studio Logo" class="h-10 w-10 rounded-full object-cover border border-gold/50 shrink-0">
            <input id="brand-logo-input" type="file" accept="image/*" class="block w-full text-xs text-zinc-400 file:mr-2 file:rounded-full file:border-0 file:bg-room file:px-3 file:py-1.5 file:text-xs file:font-semibold file:text-gold hover:file:bg-zinc-800">
          </div>
        </div>
        <div>
          <button id="brand-save-btn" type="button" class="w-full rounded-full bg-gold px-5 py-2.5 text-xs font-semibold text-black transition hover:brightness-110">Save Studio Branding</button>
        </div>
      </div>
      <p id="brand-status" class="hidden text-xs text-gold"></p>
    </section>

    <section class="rounded-2xl border border-gold/40 bg-room-card p-6 md:p-8">
      <h1 class="font-serif text-3xl font-semibold text-ivory">Create Event Gallery</h1>
      <p class="mt-1 text-sm text-zinc-400">Create a 4-digit PIN-protected gallery for your couple, then upload exported JPG proofs or seed with 6 demo photos.</p>
      <div class="mt-6 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <div>
          <label class="block text-xs text-zinc-400 mb-1">Couple / Event Name</label>
          <input id="evt-couple" type="text" placeholder="Rahul &amp; Priya" value="Rahul &amp; Priya" class="w-full rounded-lg border border-room-line bg-room px-3 py-2 text-sm text-ivory focus:border-gold focus:outline-none">
        </div>
        <div>
          <label class="block text-xs text-zinc-400 mb-1">4-Digit Client PIN</label>
          <input id="evt-pin" type="text" maxlength="6" value="2026" class="w-full rounded-lg border border-room-line bg-room px-3 py-2 text-sm text-ivory focus:border-gold focus:outline-none">
        </div>
        <div>
          <label class="block text-xs text-zinc-400 mb-1">Max Album Picks</label>
          <input id="evt-limit" type="number" value="250" class="w-full rounded-lg border border-room-line bg-room px-3 py-2 text-sm text-ivory focus:border-gold focus:outline-none">
        </div>
        <div class="flex items-end">
          <label class="flex items-center gap-2 text-xs text-zinc-300 pb-2 cursor-pointer">
            <input id="evt-seed-demo" type="checkbox" checked class="accent-gold">
            Include 6 sample wedding JPGs
          </label>
        </div>
      </div>
      <div class="mt-5 flex flex-wrap items-center gap-4">
        <button id="create-evt-btn" type="button" class="rounded-full bg-gold px-6 py-2.5 text-sm font-semibold text-black transition hover:brightness-110">+ Create Gallery</button>
        <span id="create-evt-status" class="text-xs text-gold"></span>
      </div>
    </section>

    <section>
      <div class="flex items-center justify-between mb-4">
        <h2 class="font-serif text-2xl font-semibold text-ivory">Your Studio Galleries</h2>
        <span id="events-count" class="text-xs text-zinc-400">Loading...</span>
      </div>
      <div id="events-list" class="grid gap-6"></div>
    </section>
  </main>
</div>"##,
        aperture = crate::svg_aperture(),
        studio = html_escape(&session.studio_name),
        email = html_escape(&session.email),
        plan_badge = html_escape(&plan_badge),
        studio_phone = html_escape(&session.studio_phone),
        logo_preview_src = html_escape(logo_preview_src),
    ));

    if let Some(brand_btn) = document.get_element_by_id("brand-save-btn") {
        let doc = document.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let s_name = input_val(&doc, "brand-name-input");
            let s_phone = input_val(&doc, "brand-phone-input");
            set_status(&doc, "brand-status", "Saving studio branding...");
            let doc2 = doc.clone();
            spawn_local(async move {
                match api::update_studio_branding(s_name, s_phone).await {
                    Ok(_) => set_status(&doc2, "brand-status", "Studio branding saved and synced to your galleries!"),
                    Err(e) => set_status(&doc2, "brand-status", &format!("Error: {e}")),
                }
            });
        });
        brand_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(logo_in) = document.get_element_by_id("brand-logo-input") {
        let doc = document.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let Some(t) = ev.target() else { return };
            let Ok(input) = t.dyn_into::<HtmlInputElement>() else { return };
            let Some(files) = input.files() else { return };
            let Some(file) = files.get(0) else { return };
            set_status(&doc, "brand-status", "Uploading studio logo...");
            let doc2 = doc.clone();
            spawn_local(async move {
                match api::upload_studio_logo(&file).await {
                    Ok(sess) => {
                        if let Some(img) = doc2.get_element_by_id("brand-logo-preview") {
                            let _ = img.set_attribute("src", &sess.studio_logo_url);
                        }
                        set_status(&doc2, "brand-status", "Studio logo uploaded and synced to your galleries!");
                    }
                    Err(e) => set_status(&doc2, "brand-status", &format!("Logo upload failed: {e}")),
                }
            });
        });
        logo_in.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(upi_btn) = document.get_element_by_id("upi-submit-btn") {
        let doc = document.clone();
        let plan_name = default_plan.to_string();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let utr = input_val(&doc, "upi-utr-input");
            if utr.trim().len() < 4 {
                set_status(&doc, "upi-checkout-status", "Please enter a valid UPI UTR / transaction reference (min 4 chars).");
                return;
            }
            set_status(&doc, "upi-checkout-status", "Submitting payment...");
            let doc2 = doc.clone();
            let p = plan_name.clone();
            spawn_local(async move {
                match api::submit_checkout(p, "upi_utr".to_string(), utr).await {
                    Ok(rec) => set_status(
                        &doc2,
                        "upi-checkout-status",
                        &format!("Payment {} submitted (₹{} · status: {}). Admin will approve shortly.", rec.id, rec.amount_inr, rec.status),
                    ),
                    Err(err) => set_status(&doc2, "upi-checkout-status", &format!("Checkout error: {err}")),
                }
            });
        });
        upi_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(logout_btn) = document.get_element_by_id("logout-btn") {
        let nav = Rc::clone(&on_navigate);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            api::clear_session();
            nav("/login");
        });
        logout_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    let doc_load = document.clone();
    let win_load = window.clone();
    let email_load = session.email.clone();
    let nav_load = Rc::clone(&on_navigate);
    let refresh_events = Rc::new(move || {
        let doc = doc_load.clone();
        let win = win_load.clone();
        let email = email_load.clone();
        let nav = Rc::clone(&nav_load);
        spawn_local(async move {
            match api::list_events(&email).await {
                Ok(events) => {
                    let _ = render_events_list(&win, &doc, &events, nav);
                }
                Err(e) => {
                    if let Some(el) = doc.get_element_by_id("events-count") {
                        el.set_text_content(Some(&format!("Session expired or error: {e}")));
                    }
                }
            }
        });
    });

    refresh_events();

    if let Some(create_btn) = document.get_element_by_id("create-evt-btn") {
        let doc = document.clone();
        let sess = session.clone();
        let plan = default_plan.to_string();
        let ref_ev = Rc::clone(&refresh_events);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let couple = input_val(&doc, "evt-couple");
            let pin = input_val(&doc, "evt-pin");
            let max_picks = input_val(&doc, "evt-limit").parse::<usize>().unwrap_or(250);
            let seed_demo = doc
                .get_element_by_id("evt-seed-demo")
                .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
                .map(|i| i.checked())
                .unwrap_or(true);

            if couple.trim().is_empty() {
                set_text(&doc, "create-evt-status", "Please enter a couple or event name.");
                return;
            }
            set_text(&doc, "create-evt-status", "Creating gallery...");

            let req = CreateEventRequest {
                owner_email: sess.email.clone(),
                studio_name: sess.studio_name.clone(),
                couple_name: couple.trim().to_string(),
                pin: if pin.trim().is_empty() { "1234".to_string() } else { pin.trim().to_string() },
                max_picks,
                plan: plan.clone(),
                seed_demo,
            };
            let doc2 = doc.clone();
            let ref2 = Rc::clone(&ref_ev);
            spawn_local(async move {
                match api::create_event(req).await {
                    Ok(evt) => {
                        set_text(&doc2, "create-evt-status", &format!("Created {} ({})", evt.couple_name, evt.id));
                        ref2();
                    }
                    Err(e) => set_text(&doc2, "create-evt-status", &format!("Error: {e}")),
                }
            });
        });
        create_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}

fn render_events_list(
    window: &Window,
    document: &Document,
    events: &[EventGallery],
    on_navigate: Rc<dyn Fn(&str)>,
) -> Result<(), JsValue> {
    if let Some(count_el) = document.get_element_by_id("events-count") {
        count_el.set_text_content(Some(&format!("{} event(s)", events.len())));
    }
    let Some(container) = document.get_element_by_id("events-list") else {
        return Ok(());
    };

    if events.is_empty() {
        container.set_inner_html(
            r##"<div class="rounded-2xl border border-room-line bg-room-card p-8 text-center text-sm text-zinc-400">No galleries yet. Create your first event above!</div>"##,
        );
        return Ok(());
    }

    let html: String = events
        .iter()
        .map(|evt| {
            let selected_count = evt.photos.iter().filter(|p| p.selected).count();
            let status_badge = if evt.submitted {
                r#"<span class="rounded-full bg-emerald-600/20 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-400">Client Submitted</span>"#
            } else {
                r#"<span class="rounded-full bg-gold/15 px-2.5 py-0.5 text-[11px] font-semibold text-gold">In Progress</span>"#
            };
            let export_lines: String = evt
                .photos
                .iter()
                .filter(|p| p.selected)
                .map(|p| {
                    if p.note.trim().is_empty() {
                        p.filename.clone()
                    } else {
                        format!("{} - {}", p.filename, p.note.trim())
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");

            format!(
                r##"<div class="rounded-2xl border border-room-line bg-room-card p-6 space-y-5">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <div>
      <div class="flex items-center gap-3">
        <h3 class="font-serif text-2xl font-semibold text-ivory">{couple}</h3>
        {status_badge}
      </div>
      <p class="mt-1 text-xs text-zinc-400">ID: <span class="font-mono text-zinc-300">{id}</span> · PIN: <span class="font-mono text-gold">{pin}</span> · <span id="evt-photo-count-{id}">{total}</span> photos · <span class="text-gold">{selected} / {limit} selected</span></p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <button id="copy-link-{id}" type="button" class="rounded-full border border-room-line px-4 py-2 text-xs font-medium text-zinc-300 transition hover:border-gold hover:text-gold">Copy Client Link &amp; PIN</button>
      <button id="open-gal-{id}" type="button" class="rounded-full bg-gold px-4 py-2 text-xs font-semibold text-black transition hover:brightness-110">Open Client Gallery →</button>
      <button id="del-gal-{id}" type="button" class="rounded-full border border-red-900/60 px-3.5 py-2 text-xs font-medium text-red-400 transition hover:bg-red-900/30">Delete</button>
    </div>
  </div>

  <div class="grid gap-4 md:grid-cols-2 border-t border-room-line pt-4">
    <div>
      <label class="block text-xs font-medium text-zinc-300 mb-1.5">Upload JPG Proofs to {couple}</label>
      <div class="flex items-center gap-2">
        <input id="upload-input-{id}" type="file" multiple accept="image/*" class="block w-full text-xs text-zinc-400 file:mr-3 file:rounded-full file:border-0 file:bg-room file:px-3 file:py-1.5 file:text-xs file:font-semibold file:text-gold hover:file:bg-zinc-800">
      </div>
      <p id="upload-status-{id}" class="mt-1.5 text-[11px] text-zinc-400"></p>
      <div id="upload-prog-wrap-{id}" class="hidden mt-2.5 space-y-2 rounded-xl border border-room-line bg-room p-3">
        <div class="flex items-center justify-between text-[11px]">
          <span id="upload-overall-text-{id}" class="font-semibold text-gold">0 of 0 photos (0%)</span>
          <span id="upload-fail-text-{id}" class="text-red-400"></span>
        </div>
        <div class="h-2 w-full overflow-hidden rounded-full bg-zinc-800">
          <div id="upload-overall-bar-{id}" class="h-full bg-gold transition-all duration-150" style="width: 0%"></div>
        </div>
        <div class="flex items-center justify-between text-[11px] text-zinc-400">
          <span id="upload-file-name-{id}" class="truncate max-w-[75%]">Preparing...</span>
          <span id="upload-file-pct-{id}" class="font-mono text-ivory">0%</span>
        </div>
        <div class="h-1.5 w-full overflow-hidden rounded-full bg-zinc-800">
          <div id="upload-file-bar-{id}" class="h-full bg-emerald-500 transition-all duration-75" style="width: 0%"></div>
        </div>
        <div class="flex flex-wrap items-center gap-2 pt-1">
          <button id="upload-pause-{id}" type="button" class="rounded-full border border-gold/60 px-3 py-1 text-[11px] font-semibold text-gold transition hover:bg-gold hover:text-black">Pause</button>
          <button id="upload-cancel-{id}" type="button" class="rounded-full border border-red-900/60 px-3 py-1 text-[11px] font-semibold text-red-400 transition hover:bg-red-900/30">Cancel Upload</button>
        </div>
        <p id="upload-fail-list-{id}" class="hidden text-[11px] text-red-400 break-words"></p>
      </div>
    </div>

    <div>
      <label class="block text-xs font-medium text-zinc-300 mb-1.5">Auto-Copy Picked RAWs or JPGs</label>
      <div class="flex flex-wrap gap-2 mb-2">
        <button id="browser-copy-{id}" type="button" class="rounded-full bg-gold px-4 py-1.5 text-xs font-semibold text-black transition hover:brightness-110">Select Local Folder &amp; Copy</button>
        <button id="copy-names-{id}" type="button" class="rounded-full border border-room-line px-3.5 py-1.5 text-xs text-zinc-300 transition hover:border-gold hover:text-gold">Copy Filenames</button>
      </div>
      <div class="flex gap-2">
        <input id="raw-dir-{id}" type="text" placeholder="Or local PC path (when running locally)" class="flex-1 rounded-lg border border-room-line bg-room px-3 py-1.5 text-xs text-ivory placeholder-zinc-500 focus:border-gold focus:outline-none">
        <button id="copy-raws-{id}" type="button" class="rounded-full border border-gold/60 px-4 py-1.5 text-xs font-semibold text-gold transition hover:bg-gold hover:text-black">Server Copy</button>
      </div>
      <p id="raw-status-{id}" class="mt-1.5 text-[11px] text-zinc-400"></p>
    </div>
  </div>

  {export_block}
</div>"##,
                couple = html_escape(&evt.couple_name),
                id = evt.id,
                pin = html_escape(&evt.pin),
                total = evt.photos.len(),
                selected = selected_count,
                limit = evt.max_picks,
                export_block = if export_lines.is_empty() {
                    String::new()
                } else {
                    format!(
                        r##"<div class="rounded-xl border border-room-line bg-room p-4">
    <p class="text-[11px] font-medium text-zinc-400 mb-2">Picked Filenames &amp; Client Notes</p>
    <code class="block whitespace-pre-wrap font-mono text-xs text-gold">{lines}</code>
  </div>"##,
                        lines = html_escape(&export_lines)
                    )
                }
            )
        })
        .collect();

    container.set_inner_html(&html);

    for evt in events {
        let id = evt.id.clone();
        let pin = evt.pin.clone();

        if let Some(copy_link_btn) = document.get_element_by_id(&format!("copy-link-{id}")) {
            let win = window.clone();
            let doc = document.clone();
            let eid = id.clone();
            let epin = pin.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                let origin = win.location().origin().unwrap_or_default();
                let share = format!("{origin}/gallery/{eid}\nPIN: {epin}");
                let _ = win.navigator().clipboard().write_text(&share);
                set_text(&doc, &format!("copy-link-{eid}"), "Copied Link!");
            });
            copy_link_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(open_btn) = document.get_element_by_id(&format!("open-gal-{id}")) {
            let nav = Rc::clone(&on_navigate);
            let target = format!("/gallery/{id}");
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                nav(&target);
            });
            open_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(del_btn) = document.get_element_by_id(&format!("del-gal-{id}")) {
            let doc = document.clone();
            let eid = id.clone();
            let nav = Rc::clone(&on_navigate);
            let armed = Rc::new(RefCell::new(false));
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                let is_armed = *armed.borrow();
                if !is_armed {
                    *armed.borrow_mut() = true;
                    set_text(&doc, &format!("del-gal-{eid}"), "Confirm Delete?");
                    return;
                }
                set_text(&doc, &format!("del-gal-{eid}"), "Deleting...");
                let eid2 = eid.clone();
                let nav2 = Rc::clone(&nav);
                spawn_local(async move {
                    if api::delete_event(&eid2).await.is_ok() {
                        nav2("/dashboard");
                    }
                });
            });
            del_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        let paused_flag = Rc::new(RefCell::new(false));
        let cancelled_flag = Rc::new(RefCell::new(false));
        let active_xhr: Rc<RefCell<Option<web_sys::XmlHttpRequest>>> = Rc::new(RefCell::new(None));

        if let Some(pause_btn) = document.get_element_by_id(&format!("upload-pause-{id}")) {
            let doc = document.clone();
            let eid = id.clone();
            let pf = Rc::clone(&paused_flag);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                let now_paused = {
                    let mut p = pf.borrow_mut();
                    *p = !*p;
                    *p
                };
                if now_paused {
                    set_text(&doc, &format!("upload-pause-{eid}"), "Resume");
                    set_text(&doc, &format!("upload-status-{eid}"), "Upload paused. Click Resume to continue.");
                } else {
                    set_text(&doc, &format!("upload-pause-{eid}"), "Pause");
                    set_text(&doc, &format!("upload-status-{eid}"), "Upload resumed — keep this tab open.");
                }
            });
            pause_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(cancel_btn) = document.get_element_by_id(&format!("upload-cancel-{id}")) {
            let doc = document.clone();
            let eid = id.clone();
            let cf = Rc::clone(&cancelled_flag);
            let pf = Rc::clone(&paused_flag);
            let xhr_slot = Rc::clone(&active_xhr);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                *cf.borrow_mut() = true;
                *pf.borrow_mut() = false;
                if let Some(xhr) = xhr_slot.borrow().as_ref() {
                    let _ = xhr.abort();
                }
                set_text(&doc, &format!("upload-status-{eid}"), "Upload cancelled.");
                set_text(&doc, &format!("upload-pause-{eid}"), "Pause");
            });
            cancel_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(upload_input) = document.get_element_by_id(&format!("upload-input-{id}")) {
            let doc = document.clone();
            let eid = id.clone();
            let pf = Rc::clone(&paused_flag);
            let cf = Rc::clone(&cancelled_flag);
            let xhr_slot = Rc::clone(&active_xhr);
            let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
                let Some(t) = ev.target() else { return };
                let Ok(input) = t.dyn_into::<HtmlInputElement>() else { return };
                let Some(files) = input.files() else { return };
                let count = files.length();
                if count == 0 {
                    return;
                }
                *pf.borrow_mut() = false;
                *cf.borrow_mut() = false;
                set_hidden(&doc, &format!("upload-prog-wrap-{eid}"), false);
                set_hidden(&doc, &format!("upload-fail-list-{eid}"), true);
                set_text(&doc, &format!("upload-pause-{eid}"), "Pause");
                set_text(&doc, &format!("upload-status-{eid}"), "Upload in progress — keep this tab open.");
                set_text(&doc, &format!("upload-overall-text-{eid}"), &format!("0 of {count} photos (0%)"));
                set_text(&doc, &format!("upload-fail-text-{eid}"), "");
                set_bar_width(&doc, &format!("upload-overall-bar-{eid}"), 0);

                let doc2 = doc.clone();
                let eid2 = eid.clone();
                let pf2 = Rc::clone(&pf);
                let cf2 = Rc::clone(&cf);
                let xhr2 = Rc::clone(&xhr_slot);
                spawn_local(async move {
                    let mut ok_count: u32 = 0;
                    let mut fail_count: u32 = 0;
                    let mut failed_names: Vec<String> = Vec::new();
                    for i in 0..count {
                        while *pf2.borrow() && !*cf2.borrow() {
                            sleep_ms(200).await;
                        }
                        if *cf2.borrow() {
                            break;
                        }
                        if let Some(f) = files.get(i) {
                            let fname = f.name();
                            set_text(&doc2, &format!("upload-file-name-{eid2}"), &fname);
                            set_text(&doc2, &format!("upload-file-pct-{eid2}"), "0%");
                            set_bar_width(&doc2, &format!("upload-file-bar-{eid2}"), 0);

                            let doc_p = doc2.clone();
                            let eid_p = eid2.clone();
                            // Generate and upload lightweight ~30 KB thumbnail first for fast client loading
                            if let Some(win) = web_sys::window() {
                                if let Ok(fn_val) = js_sys::Reflect::get(&win, &JsValue::from_str("icfyMakeThumb")) {
                                    if let Ok(func) = fn_val.dyn_into::<js_sys::Function>() {
                                        if let Ok(p_val) = func.call1(&win, &f) {
                                            if let Ok(prom) = p_val.dyn_into::<js_sys::Promise>() {
                                                if let Ok(blob_val) = wasm_bindgen_futures::JsFuture::from(prom).await {
                                                    if let Ok(blob) = blob_val.dyn_into::<web_sys::Blob>() {
                                                        let _ = api::upload_thumb_blob(&eid2, &fname, &blob).await;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            let res = api::upload_photo_with_progress(&eid2, &f, Rc::clone(&xhr2), move |pct| {
                                set_text(&doc_p, &format!("upload-file-pct-{eid_p}"), &format!("{pct}%"));
                                set_bar_width(&doc_p, &format!("upload-file-bar-{eid_p}"), pct);
                            })
                            .await;

                            if *cf2.borrow() {
                                break;
                            }

                            match res {
                                Ok(resp) => {
                                    ok_count += 1;
                                    set_text(
                                        &doc2,
                                        &format!("evt-photo-count-{eid2}"),
                                        &resp.photo_count.to_string(),
                                    );
                                }
                                Err(err_msg) => {
                                    fail_count += 1;
                                    failed_names.push(format!("{fname} ({err_msg})"));
                                    set_text(
                                        &doc2,
                                        &format!("upload-fail-text-{eid2}"),
                                        &format!("{fail_count} failed"),
                                    );
                                    set_hidden(&doc2, &format!("upload-fail-list-{eid2}"), false);
                                    set_text(
                                        &doc2,
                                        &format!("upload-fail-list-{eid2}"),
                                        &format!("Failed files: {}", failed_names.join(", ")),
                                    );
                                }
                            }

                            let done = ok_count + fail_count;
                            let overall_pct = ((done as f64 / count as f64) * 100.0).round() as u32;
                            set_text(
                                &doc2,
                                &format!("upload-overall-text-{eid2}"),
                                &format!("{done} of {count} photos ({overall_pct}%)"),
                            );
                            set_bar_width(&doc2, &format!("upload-overall-bar-{eid2}"), overall_pct);
                        }
                    }

                    if *cf2.borrow() {
                        set_text(
                            &doc2,
                            &format!("upload-status-{eid2}"),
                            &format!("Cancelled after {ok_count} of {count} photos uploaded."),
                        );
                        set_text(&doc2, &format!("upload-file-name-{eid2}"), "Cancelled");
                    } else {
                        let summary = if fail_count == 0 {
                            format!("Completed: {ok_count} of {count} photos uploaded (100%).")
                        } else {
                            format!("Finished: {ok_count} uploaded, {fail_count} failed out of {count}. Re-upload the failed files listed below.")
                        };
                        set_text(&doc2, &format!("upload-status-{eid2}"), &summary);
                        set_text(&doc2, &format!("upload-file-name-{eid2}"), "All files processed");
                    }
                });
            });
            upload_input.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        let picked_items: Vec<serde_json::Value> = evt
            .photos
            .iter()
            .filter(|p| p.selected)
            .map(|p| serde_json::json!({ "filename": p.filename, "note": p.note }))
            .collect();
        let picked_json = serde_json::to_string(&picked_items).unwrap_or_else(|_| "[]".to_string());
        let picked_names: String = evt
            .photos
            .iter()
            .filter(|p| p.selected)
            .map(|p| {
                if p.note.trim().is_empty() {
                    p.filename.clone()
                } else {
                    format!("{} - {}", p.filename, p.note.trim())
                }
            })
            .collect::<Vec<_>>()
            .join("\n");

        if let Some(bcopy_btn) = document.get_element_by_id(&format!("browser-copy-{id}")) {
            let win = window.clone();
            let doc = document.clone();
            let eid = id.clone();
            let items_json = picked_json.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                if items_json == "[]" {
                    set_text(&doc, &format!("raw-status-{eid}"), "No selected photos yet.");
                    return;
                }
                let Ok(fn_val) = js_sys::Reflect::get(&win, &JsValue::from_str("icfyCopyPickedFiles")) else {
                    set_text(&doc, &format!("raw-status-{eid}"), "Refresh page to load folder picker.");
                    return;
                };
                let Ok(func) = fn_val.dyn_into::<js_sys::Function>() else {
                    set_text(&doc, &format!("raw-status-{eid}"), "Folder picker unavailable.");
                    return;
                };
                set_text(&doc, &format!("raw-status-{eid}"), "Select your local folder in the popup...");
                let doc2 = doc.clone();
                let eid2 = eid.clone();
                match func.call1(&win, &JsValue::from_str(&items_json)) {
                    Ok(promise_val) => {
                        if let Ok(promise) = promise_val.dyn_into::<js_sys::Promise>() {
                            spawn_local(async move {
                                match wasm_bindgen_futures::JsFuture::from(promise).await {
                                    Ok(res_val) => {
                                        let raw_str = res_val.as_string().unwrap_or_default();
                                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw_str) {
                                            let copied = v.get("copied").and_then(|x| x.as_u64()).unwrap_or(0);
                                            let missing = v.get("missing").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
                                            let dest = v.get("destName").and_then(|x| x.as_str()).unwrap_or("Selected_Photos");
                                            let notes = v.get("notesWritten").and_then(|x| x.as_bool()).unwrap_or(false);
                                            let n_msg = if notes { " + Client_Notes.txt" } else { "" };
                                            set_text(
                                                &doc2,
                                                &format!("raw-status-{eid2}"),
                                                &format!("Copied {copied} file(s){n_msg} into {dest} ({missing} missing)."),
                                            );
                                        }
                                    }
                                    Err(err) => {
                                        let msg = err.as_string().unwrap_or_else(|| format!("{err:?}"));
                                        set_text(&doc2, &format!("raw-status-{eid2}"), &msg);
                                    }
                                }
                            });
                        }
                    }
                    Err(err) => {
                        set_text(&doc, &format!("raw-status-{eid}"), &format!("Error: {err:?}"));
                    }
                }
            });
            bcopy_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(cnames_btn) = document.get_element_by_id(&format!("copy-names-{id}")) {
            let win = window.clone();
            let doc = document.clone();
            let eid = id.clone();
            let names = picked_names.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                if names.is_empty() {
                    set_text(&doc, &format!("raw-status-{eid}"), "No selected photos to copy.");
                    return;
                }
                let _ = win.navigator().clipboard().write_text(&names);
                set_text(&doc, &format!("copy-names-{eid}"), "Copied Filenames!");
            });
            cnames_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(raw_btn) = document.get_element_by_id(&format!("copy-raws-{id}")) {
            let doc = document.clone();
            let eid = id.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                let raw_dir = input_val(&doc, &format!("raw-dir-{eid}"));
                if raw_dir.trim().is_empty() {
                    set_text(&doc, &format!("raw-status-{eid}"), "Enter a local folder path containing your RAW or JPG files.");
                    return;
                }
                set_text(&doc, &format!("raw-status-{eid}"), "Scanning & copying files...");
                let doc2 = doc.clone();
                let eid2 = eid.clone();
                spawn_local(async move {
                    match api::copy_raws(&eid2, raw_dir).await {
                        Ok(res) => {
                            let notes_msg = if res.notes_written { " + Client_Notes.txt" } else { "" };
                            set_text(
                                &doc2,
                                &format!("raw-status-{eid2}"),
                                &format!(
                                    "Copied {} file(s){} to {} ({} missing).",
                                    res.copied.len(),
                                    notes_msg,
                                    res.dest_dir,
                                    res.missing.len()
                                ),
                            );
                        }
                        Err(err) => {
                            set_text(&doc2, &format!("raw-status-{eid2}"), &format!("Error: {err}"));
                        }
                    }
                });
            });
            raw_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    Ok(())
}

pub fn render_gallery_view(
    document: &Document,
    event_id: &str,
    on_navigate: Rc<dyn Fn(&str)>,
) -> Result<(), JsValue> {
    let root = document
        .get_element_by_id("app")
        .ok_or_else(|| JsValue::from_str("missing #app"))?;

    root.set_inner_html(&format!(
        r##"<div class="min-h-screen bg-room text-ivory flex flex-col">
  <nav class="sticky top-0 z-40 border-b border-room-line bg-room/85 backdrop-blur-md">
    <div class="mx-auto flex max-w-6xl items-center justify-between px-4 py-3">
      <a class="flex items-center gap-2 font-serif text-2xl" href="/">{aperture} IclickforYou</a>
      <button id="back-dash-btn" class="text-xs text-zinc-400 hover:text-ivory">← Studio Dashboard</button>
    </div>
  </nav>
  <main id="gallery-main" class="mx-auto w-full max-w-5xl flex-1 px-4 py-10">
    <p class="text-center text-sm text-zinc-400">Loading gallery...</p>
  </main>
</div>"##,
        aperture = crate::svg_aperture()
    ));

    if let Some(back_btn) = document.get_element_by_id("back-dash-btn") {
        let nav = Rc::clone(&on_navigate);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            nav("/dashboard");
        });
        back_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    let doc = document.clone();
    let eid = event_id.to_string();
    spawn_local(async move {
        // If studio owner is logged in, try unlocking automatically with owner Bearer token
        if api::load_session().is_some() {
            if let Ok(evt) = api::verify_gallery_pin(&eid, "").await {
                let _ = mount_gallery_interactive(&doc, evt);
                return;
            }
        }

        // Otherwise load public info and enforce the 4-digit PIN gate
        match api::get_gallery_info(&eid).await {
            Ok(info) => {
                if !info.requires_pin {
                    if let Ok(evt) = api::verify_gallery_pin(&eid, "").await {
                        let _ = mount_gallery_interactive(&doc, evt);
                        return;
                    }
                }
                let _ = render_pin_gate(&doc, &info);
            }
            Err(e) => {
                if let Some(main) = doc.get_element_by_id("gallery-main") {
                    main.set_inner_html(&format!(
                        r##"<div class="rounded-2xl border border-room-line bg-room-card p-8 text-center text-sm text-red-400">Gallery not found: {}</div>"##,
                        html_escape(&e)
                    ));
                }
            }
        }
    });

    Ok(())
}

fn render_pin_gate(document: &Document, info: &GalleryPublicInfo) -> Result<(), JsValue> {
    let Some(main) = document.get_element_by_id("gallery-main") else {
        return Ok(());
    };
    let brand_header = render_client_branding_header(
        info.show_branding,
        &info.studio_name,
        &info.studio_phone,
        &info.studio_logo_url,
    );
    main.set_inner_html(&format!(
        r##"<div class="mx-auto mt-10 max-w-md rounded-2xl border border-gold/40 bg-room-card p-8 text-center shadow-[0_0_80px_-30px_rgba(232,168,73,0.35)]">
  {brand_header}
  <h1 class="mt-4 font-serif text-3xl font-semibold text-ivory">{couple}</h1>
  <p class="mt-2 text-xs text-zinc-400">{count} photos · Up to {limit} album picks</p>
  <div class="mt-6 space-y-4 text-left">
    <label for="pin-gate-input" class="block text-xs font-medium text-zinc-300">Enter 4-Digit Gallery PIN</label>
    <input id="pin-gate-input" type="password" inputmode="numeric" maxlength="6" placeholder="••••" class="w-full rounded-lg border border-room-line bg-room px-4 py-3 text-center text-lg tracking-[0.4em] text-ivory placeholder-zinc-600 focus:border-gold focus:outline-none">
    <button id="pin-gate-btn" type="button" class="w-full rounded-full bg-gold py-3 text-sm font-semibold text-black transition hover:brightness-110">Unlock Gallery →</button>
  </div>
  <p id="pin-gate-error" class="hidden mt-4 text-xs text-red-400"></p>
</div>"##,
        couple = html_escape(&info.couple_name),
        count = info.photo_count,
        limit = info.max_picks,
    ));

    if let Some(btn) = document.get_element_by_id("pin-gate-btn") {
        let doc = document.clone();
        let eid = info.id.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let pin = input_val(&doc, "pin-gate-input");
            if pin.trim().is_empty() {
                set_status(&doc, "pin-gate-error", "Please enter the PIN provided by your photographer.");
                return;
            }
            set_status(&doc, "pin-gate-error", "Unlocking...");
            let doc2 = doc.clone();
            let eid2 = eid.clone();
            spawn_local(async move {
                match api::verify_gallery_pin(&eid2, &pin).await {
                    Ok(evt) => {
                        let _ = mount_gallery_interactive(&doc2, evt);
                    }
                    Err(_) => {
                        set_status(&doc2, "pin-gate-error", "Incorrect PIN. Please check with your photographer.");
                    }
                }
            });
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}

const FOLDER_SIZE: usize = 300;

fn mount_gallery_interactive(document: &Document, evt: EventGallery) -> Result<(), JsValue> {
    let Some(main) = document.get_element_by_id("gallery-main") else {
        return Ok(());
    };
    let state = Rc::new(RefCell::new(evt));
    let active_idx: Rc<RefCell<Option<usize>>> = Rc::new(RefCell::new(None));
    let active_folder: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
    render_gallery_cards(document, &main, &state, &active_idx, &active_folder)
}

fn render_gallery_cards(
    document: &Document,
    main: &web_sys::Element,
    state: &Rc<RefCell<EventGallery>>,
    active_idx: &Rc<RefCell<Option<usize>>>,
    active_folder: &Rc<RefCell<usize>>,
) -> Result<(), JsValue> {
    let evt = state.borrow();
    let total_photos = evt.photos.len();
    let folder_count = ((total_photos + FOLDER_SIZE - 1) / FOLDER_SIZE).max(1);
    let current_folder = (*active_folder.borrow()).min(folder_count - 1);
    let start = current_folder * FOLDER_SIZE;
    let end = (start + FOLDER_SIZE).min(total_photos);
    let selected_count = evt.photos.iter().filter(|p| p.selected).count();

    let folder_tabs_html: String = if folder_count > 1 {
        let tabs: String = (0..folder_count)
            .map(|f| {
                let f_start = f * FOLDER_SIZE;
                let f_end = (f_start + FOLDER_SIZE).min(total_photos);
                let f_sel = evt.photos[f_start..f_end].iter().filter(|p| p.selected).count();
                let cls = if f == current_folder {
                    "rounded-full bg-gold px-4 py-1.5 text-xs font-semibold text-black transition"
                } else {
                    "rounded-full border border-room-line bg-room-card px-4 py-1.5 text-xs text-zinc-300 transition hover:border-gold hover:text-gold"
                };
                format!(
                    r##"<button id="gal-folder-{f}" type="button" class="{cls}">Folder {} ({}-{}) · {f_sel} ❤️</button>"##,
                    f + 1,
                    f_start + 1,
                    f_end
                )
            })
            .collect();
        format!(r##"<div class="mb-6 flex flex-wrap justify-center gap-2">{tabs}</div>"##)
    } else {
        String::new()
    };

    let download_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" x2="12" y1="15" y2="3"></line></svg>"#;

    let cards: String = (start..end)
        .map(|i| {
            let p = &evt.photos[i];
            let heart_cls = if p.selected {
                "lucide lucide-heart h-5 w-5 heart-pop fill-heart text-heart"
            } else {
                "lucide lucide-heart h-5 w-5 text-white"
            };
            let note_cls = if !p.note.trim().is_empty() {
                "bg-gold text-black"
            } else {
                "bg-black/40 text-white"
            };
            let badge_cls = if p.note.trim().is_empty() { "hidden " } else { "" };
            let badge_text = if p.note.trim().is_empty() {
                String::new()
            } else {
                format!("✎ {}", html_escape(p.note.trim()))
            };

            let thumb = if p.thumb_url.trim().is_empty() {
                p.url.as_str()
            } else {
                p.thumb_url.as_str()
            };

            format!(
                r##"<div class="rounded-lg">
  <div class="group relative aspect-[4/5] overflow-hidden rounded-lg bg-zinc-900">
    <img id="gal-img-{i}" src="{thumb}" alt="{fname}" loading="lazy" class="h-full w-full cursor-pointer object-cover transition-transform duration-300 group-hover:scale-105">
    <a href="{url}" download="{fname}" aria-label="Download {fname}" title="Download full resolution" class="absolute right-2 top-2 grid h-8 w-8 place-items-center rounded-full bg-black/50 text-white backdrop-blur transition hover:bg-gold hover:text-black">
      {download_svg}
    </a>
    <button id="gal-heart-{i}" type="button" aria-label="Toggle selection" class="absolute bottom-2 right-2 grid h-10 w-10 place-items-center rounded-full bg-black/40 backdrop-blur transition active:scale-90">
      <svg id="gal-heart-svg-{i}" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="{heart_cls}"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"></path></svg>
    </button>
    <button id="gal-note-btn-{i}" type="button" aria-label="Focus retouching note" class="absolute bottom-2 left-2 grid h-10 w-10 place-items-center rounded-full backdrop-blur transition active:scale-90 {note_cls}">
      <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-message-square h-4 w-4"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"></path></svg>
    </button>
    <span id="gal-badge-{i}" class="{badge_cls}absolute left-2 top-2 max-w-[75%] truncate rounded-full bg-black/65 px-2.5 py-1 text-[11px] text-white backdrop-blur">{badge_text}</span>
  </div>
  <div class="mt-2">
    <input id="gal-note-in-{i}" value="{note_val}" maxlength="300" placeholder="Add retouching note..." class="w-full rounded-lg border border-room-line bg-room-card px-3 py-1.5 text-xs text-ivory focus:border-gold focus:outline-none">
  </div>
</div>"##,
                thumb = html_escape(thumb),
                url = html_escape(&p.url),
                fname = html_escape(&p.filename),
                note_val = html_escape(&p.note),
            )
        })
        .collect();

    let brand_header = render_client_branding_header(
        evt.show_branding,
        &evt.studio_name,
        &evt.studio_phone,
        &evt.studio_logo_url,
    );
    main.set_inner_html(&format!(
        r##"<div class="text-center mb-8">
  {brand_header}
  <h1 class="mt-3 font-serif text-4xl font-semibold text-ivory">{couple}</h1>
  <p class="mt-2 text-sm text-zinc-400">Selected: <span id="gal-selected-count" class="font-semibold text-gold">{selected_count}</span> <span class="font-semibold text-gold">/ {limit}</span> photos · Tap any photo to preview or download</p>
</div>
{folder_tabs_html}
<div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:gap-4">{cards}</div>
<div class="mt-10 text-center space-y-3">
  <button id="gal-submit-btn" type="button" class="rounded-full bg-emerald-600 px-8 py-3.5 text-sm font-semibold text-white transition hover:brightness-110">Submit Final Selection</button>
  <p id="gal-save-status" class="text-xs text-gold">{submitted_msg}</p>
</div>

<div id="gal-lightbox" class="hidden fixed inset-0 z-50 flex-col bg-black/95 p-3 sm:p-5 backdrop-blur-md">
  <div class="mx-auto flex w-full max-w-4xl shrink-0 items-center justify-between gap-2 pb-3 text-xs text-zinc-300 z-20">
    <span id="lb-caption" class="truncate font-mono text-gold"></span>
    <div class="flex shrink-0 items-center gap-2">
      <a id="lb-download" href="#" download="" class="inline-flex items-center gap-1.5 rounded-full border border-room-line bg-room-card px-3 py-1.5 text-xs font-semibold text-ivory transition hover:border-gold hover:text-gold">{download_svg} Download</a>
      <button id="lb-heart" type="button" class="rounded-full border border-room-line bg-room-card px-3 py-1.5 text-xs font-semibold text-ivory transition hover:border-gold">❤️ Select</button>
      <button id="lb-close" type="button" class="rounded-full border border-room-line bg-room-card px-3 py-1.5 text-xs font-semibold text-zinc-300 transition hover:border-gold">✕ Close</button>
    </div>
  </div>
  <div class="relative mx-auto flex min-h-0 w-full max-w-4xl flex-1 items-center justify-center overflow-hidden">
    <button id="lb-prev" type="button" aria-label="Previous photo" class="absolute left-2 z-10 grid h-10 w-10 place-items-center rounded-full bg-black/60 text-xl text-white backdrop-blur transition hover:bg-gold hover:text-black">‹</button>
    <img id="lb-img" src="" alt="" class="max-h-full max-w-full rounded-xl object-contain shadow-2xl">
    <button id="lb-next" type="button" aria-label="Next photo" class="absolute right-2 z-10 grid h-10 w-10 place-items-center rounded-full bg-black/60 text-xl text-white backdrop-blur transition hover:bg-gold hover:text-black">›</button>
  </div>
</div>"##,
        couple = html_escape(&evt.couple_name),
        limit = evt.max_picks,
        submitted_msg = if evt.submitted {
            "Selection saved and submitted to photographer!"
        } else {
            ""
        }
    ));

    drop(evt);

    for f in 0..folder_count {
        if let Some(fbtn) = document.get_element_by_id(&format!("gal-folder-{f}")) {
            let doc = document.clone();
            let m = main.clone();
            let st = Rc::clone(state);
            let act = Rc::clone(active_idx);
            let af = Rc::clone(active_folder);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                *af.borrow_mut() = f;
                let _ = render_gallery_cards(&doc, &m, &st, &act, &af);
            });
            fbtn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    for i in start..end {
        // Tap photo to open lightbox preview
        if let Some(img_el) = document.get_element_by_id(&format!("gal-img-{i}")) {
            let doc = document.clone();
            let st = Rc::clone(state);
            let act = Rc::clone(active_idx);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                *act.borrow_mut() = Some(i);
                sync_lightbox(&doc, &st.borrow(), Some(i));
            });
            img_el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        // Focus note input when tapping note icon
        if let Some(nbtn) = document.get_element_by_id(&format!("gal-note-btn-{i}")) {
            let doc = document.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                if let Some(el) = doc.get_element_by_id(&format!("gal-note-in-{i}")) {
                    if let Ok(input) = el.dyn_into::<HtmlInputElement>() {
                        let _ = input.focus();
                    }
                }
            });
            nbtn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        // Toggle heart in-place (preserves scroll position & all note inputs)
        if let Some(hbtn) = document.get_element_by_id(&format!("gal-heart-{i}")) {
            let doc = document.clone();
            let st = Rc::clone(state);
            let act = Rc::clone(active_idx);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                toggle_photo_selection(&doc, &st, &act, i);
            });
            hbtn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        // Live note badge + counter update on input
        if let Some(nin) = document.get_element_by_id(&format!("gal-note-in-{i}")) {
            let doc = document.clone();
            let st = Rc::clone(state);
            let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
                if let Some(t) = ev.target() {
                    if let Ok(input) = t.dyn_into::<HtmlInputElement>() {
                        let val = input.value();
                        {
                            let mut e = st.borrow_mut();
                            if !val.trim().is_empty() && !e.photos[i].selected {
                                let count = e.photos.iter().filter(|p| p.selected).count();
                                if e.max_picks == 0 || count < e.max_picks {
                                    e.photos[i].selected = true;
                                }
                            }
                            e.photos[i].note = val;
                        }
                        sync_gallery_item(&doc, &st.borrow(), i);
                    }
                }
            });
            nin.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
            cb.forget();

            // Auto-persist note on change (blur / enter)
            let doc2 = document.clone();
            let st2 = Rc::clone(state);
            let cb_change = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                persist_selection(&doc2, &st2, false);
            });
            nin.add_event_listener_with_callback("change", cb_change.as_ref().unchecked_ref())?;
            cb_change.forget();
        }
    }

    // Lightbox controls
    if let Some(close_btn) = document.get_element_by_id("lb-close") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let act = Rc::clone(active_idx);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            *act.borrow_mut() = None;
            sync_lightbox(&doc, &st.borrow(), None);
        });
        close_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(lb) = document.get_element_by_id("gal-lightbox") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let act = Rc::clone(active_idx);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            if let Some(t) = ev.target() {
                if let Ok(el) = t.dyn_into::<web_sys::Element>() {
                    if el.id() == "gal-lightbox" {
                        *act.borrow_mut() = None;
                        sync_lightbox(&doc, &st.borrow(), None);
                    }
                }
            }
        });
        lb.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(prev_btn) = document.get_element_by_id("lb-prev") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let act = Rc::clone(active_idx);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let total = st.borrow().photos.len();
            if total == 0 { return; }
            let next_i = {
                let mut cur = act.borrow_mut();
                let idx = cur.unwrap_or(0);
                let prev = if idx == 0 { total - 1 } else { idx - 1 };
                *cur = Some(prev);
                prev
            };
            sync_lightbox(&doc, &st.borrow(), Some(next_i));
        });
        prev_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(next_btn) = document.get_element_by_id("lb-next") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let act = Rc::clone(active_idx);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let total = st.borrow().photos.len();
            if total == 0 { return; }
            let next_i = {
                let mut cur = act.borrow_mut();
                let idx = cur.unwrap_or(0);
                let nxt = (idx + 1) % total;
                *cur = Some(nxt);
                nxt
            };
            sync_lightbox(&doc, &st.borrow(), Some(next_i));
        });
        next_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(lb_heart) = document.get_element_by_id("lb-heart") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let act = Rc::clone(active_idx);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Some(idx) = *act.borrow() {
                toggle_photo_selection(&doc, &st, &act, idx);
            }
        });
        lb_heart.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(sbtn) = document.get_element_by_id("gal-submit-btn") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            persist_selection(&doc, &st, true);
        });
        sbtn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}

fn toggle_photo_selection(
    document: &Document,
    state: &Rc<RefCell<EventGallery>>,
    active_idx: &Rc<RefCell<Option<usize>>>,
    idx: usize,
) {
    let limit_hit = {
        let mut e = state.borrow_mut();
        let currently_selected = e.photos[idx].selected;
        if !currently_selected && e.max_picks > 0 {
            let count = e.photos.iter().filter(|p| p.selected).count();
            if count >= e.max_picks {
                true
            } else {
                e.photos[idx].selected = true;
                false
            }
        } else {
            e.photos[idx].selected = !currently_selected;
            false
        }
    };

    if limit_hit {
        let limit = state.borrow().max_picks;
        set_text(
            document,
            "gal-save-status",
            &format!("Selection limit of {limit} photos reached."),
        );
        return;
    }

    let evt = state.borrow();
    sync_gallery_item(document, &evt, idx);
    let cur = *active_idx.borrow();
    sync_lightbox(document, &evt, cur);
    drop(evt);
    persist_selection(document, state, false);
}

fn sync_gallery_item(document: &Document, evt: &EventGallery, idx: usize) {
    let selected_count = evt.photos.iter().filter(|p| p.selected).count();
    set_text(document, "gal-selected-count", &selected_count.to_string());

    let p = &evt.photos[idx];
    if let Some(svg) = document.get_element_by_id(&format!("gal-heart-svg-{idx}")) {
        let _ = svg.set_attribute(
            "class",
            if p.selected {
                "lucide lucide-heart h-5 w-5 heart-pop fill-heart text-heart"
            } else {
                "lucide lucide-heart h-5 w-5 text-white"
            },
        );
    }

    let has_note = !p.note.trim().is_empty();
    if let Some(nbtn) = document.get_element_by_id(&format!("gal-note-btn-{idx}")) {
        let _ = nbtn.set_attribute(
            "class",
            if has_note {
                "absolute bottom-2 left-2 grid h-10 w-10 place-items-center rounded-full backdrop-blur transition active:scale-90 bg-gold text-black"
            } else {
                "absolute bottom-2 left-2 grid h-10 w-10 place-items-center rounded-full backdrop-blur transition active:scale-90 bg-black/40 text-white"
            },
        );
    }
    if let Some(badge) = document.get_element_by_id(&format!("gal-badge-{idx}")) {
        set_hidden(document, &format!("gal-badge-{idx}"), !has_note);
        if has_note {
            badge.set_text_content(Some(&format!("✎ {}", p.note.trim())));
        }
    }
}

fn sync_lightbox(document: &Document, evt: &EventGallery, idx_opt: Option<usize>) {
    let Some(idx) = idx_opt else {
        if let Some(lb) = document.get_element_by_id("gal-lightbox") {
            let _ = lb.class_list().add_1("hidden");
            let _ = lb.class_list().remove_1("flex");
        }
        return;
    };
    let Some(p) = evt.photos.get(idx) else {
        if let Some(lb) = document.get_element_by_id("gal-lightbox") {
            let _ = lb.class_list().add_1("hidden");
            let _ = lb.class_list().remove_1("flex");
        }
        return;
    };

    if let Some(lb) = document.get_element_by_id("gal-lightbox") {
        let _ = lb.class_list().remove_1("hidden");
        let _ = lb.class_list().add_1("flex");
    }
    if let Some(img) = document.get_element_by_id("lb-img") {
        let _ = img.set_attribute("src", &p.url);
        let _ = img.set_attribute("alt", &p.filename);
    }
    if let Some(dl) = document.get_element_by_id("lb-download") {
        let _ = dl.set_attribute("href", &p.url);
        let _ = dl.set_attribute("download", &p.filename);
    }
    set_text(
        document,
        "lb-caption",
        &format!("{} ({} / {})", p.filename, idx + 1, evt.photos.len()),
    );
    set_text(
        document,
        "lb-heart",
        if p.selected { "❤️ Selected" } else { "🤍 Select" },
    );
}

fn persist_selection(document: &Document, state: &Rc<RefCell<EventGallery>>, submitted: bool) {
    let (eid, pin, patches) = {
        let mut e = state.borrow_mut();
        if submitted {
            e.submitted = true;
        }
        let patches = e
            .photos
            .iter()
            .map(|p| PhotoSelectionPatch {
                filename: p.filename.clone(),
                selected: p.selected,
                note: p.note.clone(),
            })
            .collect::<Vec<_>>();
        (e.id.clone(), e.pin.clone(), patches)
    };
    let doc = document.clone();
    spawn_local(async move {
        match api::save_selection(&eid, &pin, patches, submitted).await {
            Ok(_) => {
                if submitted {
                    set_text(&doc, "gal-save-status", "Final selection saved to Rust backend!");
                }
            }
            Err(err) => set_text(&doc, "gal-save-status", &format!("Save error: {err}")),
        }
    });
}

fn input_val(doc: &Document, id: &str) -> String {
    doc.get_element_by_id(id)
        .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
        .map(|i| i.value())
        .unwrap_or_default()
}

fn set_status(doc: &Document, id: &str, msg: &str) {
    if let Some(el) = doc.get_element_by_id(id) {
        let _ = el.class_list().remove_1("hidden");
        el.set_text_content(Some(msg));
    }
}

fn set_hidden(doc: &Document, id: &str, hidden: bool) {
    if let Some(el) = doc.get_element_by_id(id) {
        if hidden {
            let _ = el.class_list().add_1("hidden");
        } else {
            let _ = el.class_list().remove_1("hidden");
        }
    }
}

fn set_class(doc: &Document, id: &str, cls: &str) {
    if let Some(el) = doc.get_element_by_id(id) {
        let _ = el.set_attribute("class", cls);
    }
}

fn set_text(doc: &Document, id: &str, msg: &str) {
    if let Some(el) = doc.get_element_by_id(id) {
        el.set_text_content(Some(msg));
    }
}

fn set_bar_width(doc: &Document, id: &str, pct: u32) {
    if let Some(el) = doc.get_element_by_id(id) {
        let clamped = pct.min(100);
        let _ = el.set_attribute("style", &format!("width: {clamped}%"));
    }
}

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        if let Some(win) = web_sys::window() {
            let cb = Closure::once_into_js(move || {
                let _ = resolve.call0(&JsValue::NULL);
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                ms,
            );
        } else {
            let _ = resolve.call0(&JsValue::NULL);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_client_branding_header(
    show_branding: bool,
    studio_name: &str,
    studio_phone: &str,
    studio_logo_url: &str,
) -> String {
    if !show_branding {
        return r#"<span class="inline-block rounded-full border border-room-line bg-room-card px-3 py-1 text-xs text-gold">IclickforYou</span>"#.to_string();
    }

    let logo_html = if studio_logo_url.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"<img src="{}" alt="{}" class="h-12 w-12 rounded-full object-cover border border-gold/60 mx-auto mb-2 shadow-md">"#,
            html_escape(studio_logo_url.trim()),
            html_escape(studio_name)
        )
    };
    let phone_html = if studio_phone.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#" · <a href="tel:{}" class="text-ivory hover:underline">📞 {}</a>"#,
            html_escape(studio_phone.trim()),
            html_escape(studio_phone.trim())
        )
    };
    format!(
        r#"<div class="inline-flex flex-col items-center">
  {logo_html}
  <span class="inline-block rounded-full border border-gold/40 bg-room-card px-3.5 py-1 text-xs font-medium text-gold">{}{phone_html}</span>
</div>"#,
        html_escape(studio_name)
    )
}

pub fn render_admin_view(
    document: &Document,
    session: &StudioSession,
    on_navigate: Rc<dyn Fn(&str)>,
) -> Result<(), JsValue> {
    let root = document
        .get_element_by_id("app")
        .ok_or_else(|| JsValue::from_str("missing #app"))?;

    root.set_inner_html(&format!(
        r##"<div class="min-h-screen bg-room text-ivory flex flex-col">
  <nav class="sticky top-0 z-40 border-b border-room-line bg-room/85 backdrop-blur-md">
    <div class="mx-auto flex max-w-6xl items-center justify-between px-4 py-3">
      <a class="flex items-center gap-2 font-serif text-2xl" href="/">{aperture} IclickforYou <span class="text-xs font-sans text-gold ml-1">Admin</span></a>
      <div class="flex items-center gap-3 text-sm">
        <span class="hidden sm:inline text-zinc-400">{email}</span>
        <a href="/dashboard" class="rounded-full border border-room-line px-4 py-1.5 text-xs text-zinc-300 transition hover:border-gold">Studio Dashboard</a>
      </div>
    </div>
  </nav>
  <main id="admin-main" class="mx-auto w-full max-w-6xl flex-1 px-4 py-10">
    <p class="text-sm text-zinc-400">Loading admin analytics...</p>
  </main>
</div>"##,
        aperture = crate::svg_aperture(),
        email = html_escape(&session.email),
    ));

    let doc = document.clone();
    let nav = Rc::clone(&on_navigate);
    spawn_local(async move {
        match api::get_admin_overview().await {
            Ok(data) => {
                let _ = render_admin_body(&doc, &data, nav);
            }
            Err(err) => {
                if let Some(main) = doc.get_element_by_id("admin-main") {
                    main.set_inner_html(&format!(
                        r##"<div class="rounded-2xl border border-red-900/50 bg-room-card p-8 text-center text-sm text-red-400">Admin access denied or error: {}</div>"##,
                        html_escape(&err)
                    ));
                }
            }
        }
    });

    Ok(())
}

fn render_admin_body(
    document: &Document,
    data: &AdminOverview,
    on_navigate: Rc<dyn Fn(&str)>,
) -> Result<(), JsValue> {
    let Some(main) = document.get_element_by_id("admin-main") else {
        return Ok(());
    };

    let payment_rows: String = if data.payments.is_empty() {
        r##"<tr><td colspan="6" class="py-4 text-center text-zinc-500">No payments yet.</td></tr>"##.to_string()
    } else {
        data.payments
            .iter()
            .map(|p| {
                let action_html = if p.status == "pending" {
                    format!(
                        r##"<div class="flex gap-2">
  <button id="pay-ok-{id}" class="rounded-full bg-emerald-600 px-3 py-1 text-[11px] font-semibold text-white">Approve</button>
  <button id="pay-no-{id}" class="rounded-full bg-red-600/80 px-3 py-1 text-[11px] font-semibold text-white">Reject</button>
</div>"##,
                        id = p.id
                    )
                } else {
                    format!(r##"<span class="text-xs text-zinc-400">{}</span>"##, html_escape(&p.status))
                };
                format!(
                    r##"<tr class="border-t border-room-line">
  <td class="py-3 pr-3 font-mono text-xs text-zinc-300">{id}</td>
  <td class="py-3 pr-3 text-xs">{email}</td>
  <td class="py-3 pr-3 text-xs text-gold">{plan}</td>
  <td class="py-3 pr-3 text-xs font-semibold">₹{amt}</td>
  <td class="py-3 pr-3 font-mono text-xs text-zinc-400">{ref_id}</td>
  <td class="py-3">{action_html}</td>
</tr>"##,
                    id = html_escape(&p.id),
                    email = html_escape(&p.email),
                    plan = html_escape(&p.plan),
                    amt = p.amount_inr,
                    ref_id = html_escape(&p.reference_id),
                )
            })
            .collect()
    };

    let user_rows: String = if data.users.is_empty() {
        r##"<tr><td colspan="5" class="py-4 text-center text-zinc-500">No registered photographers yet.</td></tr>"##.to_string()
    } else {
        data.users
            .iter()
            .map(|u| {
                format!(
                    r##"<tr class="border-t border-room-line">
  <td class="py-3 pr-3 text-xs font-medium text-ivory">{studio}</td>
  <td class="py-3 pr-3 text-xs text-zinc-300">{email}</td>
  <td class="py-3 pr-3 text-xs text-gold">{plan}</td>
  <td class="py-3 pr-3 text-xs">{events}</td>
  <td class="py-3 text-xs">{photos}</td>
</tr>"##,
                    studio = html_escape(&u.studio_name),
                    email = html_escape(&u.email),
                    plan = html_escape(&u.active_plan),
                    events = u.event_count,
                    photos = u.total_photos,
                )
            })
            .collect()
    };

    let log_rows: String = if data.login_logs.is_empty() {
        r##"<tr><td colspan="4" class="py-4 text-center text-zinc-500">No login activity recorded yet.</td></tr>"##.to_string()
    } else {
        data.login_logs
            .iter()
            .take(25)
            .map(|l| {
                format!(
                    r##"<tr class="border-t border-room-line">
  <td class="py-3 pr-3 text-xs text-ivory">{email}</td>
  <td class="py-3 pr-3 text-xs text-zinc-400">{studio}</td>
  <td class="py-3 pr-3 text-xs text-gold">{method}</td>
  <td class="py-3 font-mono text-xs text-zinc-500">{ts}</td>
</tr>"##,
                    email = html_escape(&l.email),
                    studio = html_escape(&l.studio_name),
                    method = html_escape(&l.method),
                    ts = l.timestamp,
                )
            })
            .collect()
    };

    main.set_inner_html(&format!(
        r##"<div class="space-y-8">
  <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
    <div class="rounded-2xl border border-gold/40 bg-room-card p-5">
      <p class="text-xs text-zinc-400">Total Revenue</p>
      <p class="mt-2 font-serif text-4xl font-semibold text-gold">₹{rev}</p>
    </div>
    <div class="rounded-2xl border border-room-line bg-room-card p-5">
      <p class="text-xs text-zinc-400">Photographers (Paid: {paid})</p>
      <p class="mt-2 font-serif text-4xl font-semibold text-ivory">{users}</p>
    </div>
    <div class="rounded-2xl border border-room-line bg-room-card p-5">
      <p class="text-xs text-zinc-400">Total Galleries</p>
      <p class="mt-2 font-serif text-4xl font-semibold text-ivory">{events}</p>
    </div>
    <div class="rounded-2xl border border-room-line bg-room-card p-5">
      <p class="text-xs text-zinc-400">Uploaded Photos</p>
      <p class="mt-2 font-serif text-4xl font-semibold text-ivory">{photos}</p>
    </div>
  </div>

  <section class="rounded-2xl border border-room-line bg-room-card p-6 overflow-x-auto">
    <h2 class="font-serif text-2xl font-semibold text-ivory mb-4">Payments &amp; Subscriptions</h2>
    <table class="w-full text-left">
      <thead><tr class="text-[11px] uppercase text-zinc-500"><th class="pb-2">ID</th><th class="pb-2">Email</th><th class="pb-2">Plan</th><th class="pb-2">Amount</th><th class="pb-2">UTR / Ref</th><th class="pb-2">Status / Action</th></tr></thead>
      <tbody>{payment_rows}</tbody>
    </table>
  </section>

  <section class="rounded-2xl border border-room-line bg-room-card p-6 overflow-x-auto">
    <h2 class="font-serif text-2xl font-semibold text-ivory mb-4">Registered Photographers</h2>
    <table class="w-full text-left">
      <thead><tr class="text-[11px] uppercase text-zinc-500"><th class="pb-2">Studio</th><th class="pb-2">Email</th><th class="pb-2">Plan</th><th class="pb-2">Galleries</th><th class="pb-2">Photos</th></tr></thead>
      <tbody>{user_rows}</tbody>
    </table>
  </section>

  <section class="rounded-2xl border border-room-line bg-room-card p-6 overflow-x-auto">
    <h2 class="font-serif text-2xl font-semibold text-ivory mb-4">Recent Login Logs</h2>
    <table class="w-full text-left">
      <thead><tr class="text-[11px] uppercase text-zinc-500"><th class="pb-2">Email</th><th class="pb-2">Studio</th><th class="pb-2">Method</th><th class="pb-2">Unix Timestamp</th></tr></thead>
      <tbody>{log_rows}</tbody>
    </table>
  </section>
</div>"##,
        rev = data.total_revenue_inr,
        paid = data.active_paid_users,
        users = data.total_users,
        events = data.total_events,
        photos = data.total_photos,
    ));

    for p in &data.payments {
        if p.status == "pending" {
            let pid = p.id.clone();
            if let Some(ok_btn) = document.get_element_by_id(&format!("pay-ok-{pid}")) {
                let pid2 = pid.clone();
                let nav = Rc::clone(&on_navigate);
                let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                    let pid3 = pid2.clone();
                    let nav2 = Rc::clone(&nav);
                    spawn_local(async move {
                        if api::review_payment(pid3, true).await.is_ok() {
                            nav2("/admin");
                        }
                    });
                });
                ok_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
                cb.forget();
            }
            if let Some(no_btn) = document.get_element_by_id(&format!("pay-no-{pid}")) {
                let pid2 = pid.clone();
                let nav = Rc::clone(&on_navigate);
                let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                    let pid3 = pid2.clone();
                    let nav2 = Rc::clone(&nav);
                    spawn_local(async move {
                        if api::review_payment(pid3, false).await.is_ok() {
                            nav2("/admin");
                        }
                    });
                });
                no_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
                cb.forget();
            }
        }
    }

    Ok(())
}
