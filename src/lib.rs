//! SnapBridges reverse-engineered frontend compiled to Rust + WebAssembly.
//!
//! Uses `wasm-bindgen` and `web-sys` to construct the complete DOM hierarchy,
//! bind interactive event handlers for the live photo-selection demo, and
//! synchronize selection counts, retouching notes, and RAW export previews.

pub mod models;
mod api;
mod studio;

use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, HtmlButtonElement, HtmlInputElement, Window};

/// Metadata for each interactive photo in the Live Demo section.
struct DemoPhoto {
    filename: &'static str,
    src: &'static str,
}

const DEMO_PHOTOS: [DemoPhoto; 6] = [
    DemoPhoto { filename: "ICFY_1001", src: "/demo/icfy_01.jpg" },
    DemoPhoto { filename: "ICFY_1002", src: "/demo/icfy_02.jpg" },
    DemoPhoto { filename: "ICFY_1003", src: "/demo/icfy_03.jpg" },
    DemoPhoto { filename: "ICFY_1004", src: "/demo/icfy_04.jpg" },
    DemoPhoto { filename: "ICFY_1005", src: "/demo/icfy_05.jpg" },
    DemoPhoto { filename: "ICFY_1006", src: "/demo/icfy_06.jpg" },
];

/// Client-side state for the interactive 6-photo selection demo.
struct DemoState {
    selected: [bool; 6],
    notes: [String; 6],
    note_open: [bool; 6],
    export_open: bool,
    copied: bool,
}

impl DemoState {
    fn new() -> Self {
        Self {
            selected: [false; 6],
            notes: std::array::from_fn(|_| String::new()),
            note_open: [false; 6],
            export_open: false,
            copied: false,
        }
    }

    fn selected_count(&self) -> usize {
        self.selected.iter().filter(|&&s| s).count()
    }

    fn format_export(&self) -> String {
        let mut lines = Vec::new();
        for (idx, photo) in DEMO_PHOTOS.iter().enumerate() {
            if self.selected[idx] {
                let note = self.notes[idx].trim();
                if note.is_empty() {
                    lines.push(photo.filename.to_string());
                } else {
                    lines.push(format!("{} - {}", photo.filename, note));
                }
            }
        }
        lines.join("\n")
    }
}

/// WASM entry point invoked automatically when the module loads.
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("missing window"))?;
    let document = window.document().ok_or_else(|| JsValue::from_str("missing document"))?;
    let state = Rc::new(RefCell::new(DemoState::new()));

    render_current_route(&window, &document, &state)?;

    // Handle browser back/forward navigation
    {
        let win = window.clone();
        let doc = document.clone();
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let _ = render_current_route(&win, &doc, &st);
        });
        window.add_event_listener_with_callback("popstate", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // Intercept internal SPA link clicks so /login, /dashboard/new, etc. never 404
    {
        let win = window.clone();
        let doc = document.clone();
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let Some(target) = ev.target() else { return };
            let Ok(el) = target.dyn_into::<Element>() else { return };
            let Ok(Some(anchor)) = el.closest("a[href]") else { return };
            let Some(href) = anchor.get_attribute("href") else { return };

            // Let external links, new-tab links, download links, and media/static files behave normally
            if href.starts_with("http")
                || href.starts_with("tel:")
                || href.starts_with("mailto:")
                || anchor.has_attribute("download")
                || anchor.get_attribute("target").as_deref() == Some("_blank")
                || href.starts_with("/data/")
                || href.starts_with("/demo/")
            {
                return;
            }

            if href.starts_with("/#") {
                let current_path = win.location().pathname().unwrap_or_default();
                if current_path != "/" {
                    ev.prevent_default();
                    let _ = navigate_to(&win, &doc, &st, &href);
                }
                return;
            }

            if href.starts_with('/') {
                ev.prevent_default();
                let _ = navigate_to(&win, &doc, &st, &href);
            }
        });
        document.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}

fn navigate_to(
    window: &Window,
    document: &Document,
    state: &Rc<RefCell<DemoState>>,
    url: &str,
) -> Result<(), JsValue> {
    if let Ok(history) = window.history() {
        let _ = history.push_state_with_url(&JsValue::NULL, "", Some(url));
    }
    window.scroll_to_with_x_and_y(0.0, 0.0);
    render_current_route(window, document, state)
}

fn render_current_route(
    window: &Window,
    document: &Document,
    state: &Rc<RefCell<DemoState>>,
) -> Result<(), JsValue> {
    let root = document
        .get_element_by_id("app")
        .ok_or_else(|| JsValue::from_str("missing #app container"))?;
    let path = window.location().pathname().unwrap_or_else(|_| "/".to_string());
    let clean_path = path.split('?').next().unwrap_or("/");

    let make_nav = || -> Rc<dyn Fn(&str)> {
        let win = window.clone();
        let doc = document.clone();
        let st = Rc::clone(&state);
        Rc::new(move |url: &str| {
            let _ = navigate_to(&win, &doc, &st, url);
        })
    };

    match clean_path {
        "/" | "" => {
            root.set_inner_html(&render_static_shell());
            bind_demo_handlers(window, document, state)?;
            sync_demo_ui(document, &state.borrow())?;
        }
        "/login" => {
            if let Some(sess) = api::load_session() {
                studio::render_dashboard_view(window, document, &sess, "free", make_nav())?;
            } else {
                let nav = make_nav();
                let on_ok = Rc::new(move || nav("/dashboard"));
                studio::render_login_view(window, document, on_ok, false)?;
            }
        }
        "/signup" => {
            if let Some(sess) = api::load_session() {
                studio::render_dashboard_view(window, document, &sess, "free", make_nav())?;
            } else {
                let nav = make_nav();
                let on_ok = Rc::new(move || nav("/dashboard/new"));
                studio::render_login_view(window, document, on_ok, true)?;
            }
        }
        "/dashboard" | "/dashboard/new" | "/dashboard/studio" => {
            let search = window.location().search().unwrap_or_default();
            if let Some(sess) = api::load_session() {
                let plan = search
                    .trim_start_matches('?')
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("plan="))
                    .unwrap_or(if clean_path.contains("studio") { "monthly" } else { "free" });
                studio::render_dashboard_view(window, document, &sess, plan, make_nav())?;
            } else {
                let target = format!("{clean_path}{search}");
                let nav = make_nav();
                let on_ok = Rc::new(move || nav(&target));
                let default_signup = clean_path == "/dashboard/new";
                studio::render_login_view(window, document, on_ok, default_signup)?;
            }
        }
        "/admin" => {
            if let Some(sess) = api::load_session() {
                studio::render_admin_view(document, &sess, make_nav())?;
            } else {
                let nav = make_nav();
                let on_ok = Rc::new(move || nav("/admin"));
                studio::render_login_view(window, document, on_ok, false)?;
            }
        }
        _ if clean_path.starts_with("/gallery/") => {
            let event_id = clean_path
                .trim_start_matches("/gallery/")
                .trim_end_matches('/');
            studio::render_gallery_view(document, event_id, make_nav())?;
        }
        "/contact" => {
            root.set_inner_html(&render_info_page(
                "Contact IclickforYou",
                "Deepak Kashyap Photography — Call or WhatsApp: <a href=\"tel:+917489952917\" class=\"text-gold hover:underline font-semibold\">7489952917</a> · Instagram: <a href=\"https://www.instagram.com/iclickforyou_/\" target=\"_blank\" rel=\"noreferrer\" class=\"text-gold hover:underline font-semibold\">@iclickforyou_</a> · Email: idpkkashyap500@gmail.com",
            ));
        }
        "/guide" => {
            root.set_inner_html(&render_info_page(
                "Choosing the Right Plan",
                "Starter Trial (₹0) covers your first event up to 3,000 photos. Event Pass (₹99) and Mega Wedding Pass (₹149) are one-time UPI passes for single weddings. Studio Monthly (₹299) and Studio Annual (₹1,499) give unlimited events with zero auto-renewal.",
            ));
        }
        "/terms" => {
            root.set_inner_html(&render_info_page(
                "Terms of Service",
                "IclickforYou provides private client photo-selection galleries for photographers. Original RAW files stay on your computer and are never uploaded.",
            ));
        }
        "/privacy" => {
            root.set_inner_html(&render_info_page(
                "Privacy Policy",
                "Event galleries are PIN-protected and expire automatically after 15 to 60 days based on your plan to protect your clients' privacy.",
            ));
        }
        "/refunds" => {
            root.set_inner_html(&render_info_page(
                "Cancellation & Refund Policy",
                "All IclickforYou passes and Studio plans are prepaid via UPI with no auto-renewals or recurring charges to cancel.",
            ));
        }
        _ => {
            root.set_inner_html(&render_static_shell());
            bind_demo_handlers(window, document, state)?;
            sync_demo_ui(document, &state.borrow())?;
        }
    }

    Ok(())
}

/// Binds click and input listeners for the 6 demo cards and export preview.
fn bind_demo_handlers(
    window: &Window,
    document: &Document,
    state: &Rc<RefCell<DemoState>>,
) -> Result<(), JsValue> {
    for idx in 0..DEMO_PHOTOS.len() {
        // Heart selection toggle
        if let Some(heart_btn) = document.get_element_by_id(&format!("heart-btn-{idx}")) {
            let doc = document.clone();
            let st = Rc::clone(state);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                {
                    let mut s = st.borrow_mut();
                    s.selected[idx] = !s.selected[idx];
                    s.copied = false;
                }
                let _ = sync_demo_ui(&doc, &st.borrow());
            });
            heart_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        // Retouching note drawer toggle
        if let Some(note_btn) = document.get_element_by_id(&format!("note-btn-{idx}")) {
            let doc = document.clone();
            let st = Rc::clone(state);
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                let became_open = {
                    let mut s = st.borrow_mut();
                    s.note_open[idx] = !s.note_open[idx];
                    s.note_open[idx]
                };
                let _ = sync_demo_ui(&doc, &st.borrow());
                if became_open {
                    if let Some(el) = doc.get_element_by_id(&format!("note-input-{idx}")) {
                        if let Ok(input) = el.dyn_into::<HtmlInputElement>() {
                            let _ = input.focus();
                        }
                    }
                }
            });
            note_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        // Retouching note input handler (auto-selects photo when note is non-empty)
        if let Some(input_el) = document.get_element_by_id(&format!("note-input-{idx}")) {
            let doc = document.clone();
            let st = Rc::clone(state);
            let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
                if let Some(target) = ev.target() {
                    if let Ok(input) = target.dyn_into::<HtmlInputElement>() {
                        let val = input.value();
                        {
                            let mut s = st.borrow_mut();
                            if !val.trim().is_empty() {
                                s.selected[idx] = true;
                            }
                            s.notes[idx] = val;
                            s.copied = false;
                        }
                        let _ = sync_demo_ui(&doc, &st.borrow());
                    }
                }
            });
            input_el.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    // Photographer Export Preview toggle
    if let Some(export_btn) = document.get_element_by_id("export-preview-btn") {
        let doc = document.clone();
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            {
                let mut s = st.borrow_mut();
                if s.selected_count() > 0 {
                    s.export_open = !s.export_open;
                }
            }
            let _ = sync_demo_ui(&doc, &st.borrow());
        });
        export_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // Copy export text to clipboard
    if let Some(copy_btn) = document.get_element_by_id("export-copy-btn") {
        let win = window.clone();
        let doc = document.clone();
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let export_text = st.borrow().format_export();
            let clipboard = win.navigator().clipboard();
            let _ = clipboard.write_text(&export_text);
            st.borrow_mut().copied = true;
            let _ = sync_demo_ui(&doc, &st.borrow());
        });
        copy_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}

/// Synchronizes all reactive DOM elements in the Live Demo section with `DemoState`.
fn sync_demo_ui(document: &Document, state: &DemoState) -> Result<(), JsValue> {
    let count = state.selected_count();

    if let Some(count_el) = document.get_element_by_id("demo-count") {
        count_el.set_text_content(Some(&count.to_string()));
    }

    if let Some(btn_el) = document.get_element_by_id("export-preview-btn") {
        if let Ok(btn) = btn_el.dyn_into::<HtmlButtonElement>() {
            btn.set_disabled(count == 0);
        }
    }

    if let Some(hint_el) = document.get_element_by_id("demo-tap-hint") {
        set_hidden(&hint_el, count > 0)?;
    }

    for idx in 0..DEMO_PHOTOS.len() {
        let is_selected = state.selected[idx];
        let has_note = !state.notes[idx].trim().is_empty();

        if let Some(heart_btn) = document.get_element_by_id(&format!("heart-btn-{idx}")) {
            heart_btn.set_attribute(
                "aria-label",
                if is_selected { "Remove from selection" } else { "Add to selection" },
            )?;
        }

        if let Some(heart_svg) = document.get_element_by_id(&format!("heart-svg-{idx}")) {
            heart_svg.set_attribute(
                "class",
                if is_selected {
                    "lucide lucide-heart h-5 w-5 heart-pop fill-heart text-heart"
                } else {
                    "lucide lucide-heart h-5 w-5 text-white"
                },
            )?;
        }

        if let Some(note_btn) = document.get_element_by_id(&format!("note-btn-{idx}")) {
            note_btn.set_attribute(
                "aria-label",
                if has_note { "Edit your note" } else { "Add a re-touching note" },
            )?;
            note_btn.set_attribute(
                "class",
                if has_note {
                    "absolute bottom-2 left-2 grid h-10 w-10 place-items-center rounded-full backdrop-blur transition active:scale-90 bg-gold text-black"
                } else {
                    "absolute bottom-2 left-2 grid h-10 w-10 place-items-center rounded-full backdrop-blur transition active:scale-90 bg-black/40 text-white"
                },
            )?;
        }

        if let Some(badge_el) = document.get_element_by_id(&format!("note-badge-{idx}")) {
            set_hidden(&badge_el, !has_note)?;
            if has_note {
                badge_el.set_text_content(Some(&format!("✎ {}", state.notes[idx].trim())));
            }
        }

        if let Some(wrap_el) = document.get_element_by_id(&format!("note-wrap-{idx}")) {
            set_hidden(&wrap_el, !state.note_open[idx])?;
        }
    }

    if let Some(panel) = document.get_element_by_id("export-preview-panel") {
        let show_panel = state.export_open && count > 0;
        set_hidden(&panel, !show_panel)?;
        if show_panel {
            if let Some(code_el) = document.get_element_by_id("export-preview-code") {
                code_el.set_text_content(Some(&state.format_export()));
            }
            if let Some(copy_label) = document.get_element_by_id("export-copy-label") {
                copy_label.set_text_content(Some(if state.copied { "Copied!" } else { "Copy" }));
            }
        }
    }

    Ok(())
}

fn set_hidden(el: &Element, hidden: bool) -> Result<(), JsValue> {
    let list = el.class_list();
    if hidden {
        list.add_1("hidden")
    } else {
        list.remove_1("hidden")
    }
}

/// Renders the complete SnapBridges DOM structure with Tailwind utility classes
/// and inline Lucide SVG icons matching the crawled target layout.
fn render_static_shell() -> String {
    let demo_cards: String = DEMO_PHOTOS
        .iter()
        .enumerate()
        .map(|(i, p)| render_demo_card(i, p))
        .collect();

    format!(
        r##"<div class="min-h-screen bg-room text-ivory">
  <nav class="sticky top-0 z-40 border-b border-room-line bg-room/85 backdrop-blur-md">
    <div class="mx-auto flex max-w-6xl items-center justify-between px-4 py-3">
      <a class="flex items-center gap-2 font-serif text-2xl" href="/">
        {svg_aperture} IclickforYou
      </a>
      <div class="hidden items-center gap-7 text-sm text-zinc-400 md:flex">
        <a class="transition hover:text-ivory" href="/#how">How It Works</a>
        <a class="transition hover:text-ivory" href="/#demo">Live Demo</a>
        <a class="transition hover:text-ivory" href="/#pricing">Pricing</a>
        <a class="transition hover:text-ivory" href="/contact">Contact</a>
      </div>
      <div class="flex items-center gap-3">
        <a class="text-sm text-zinc-300 transition hover:text-ivory" href="/login">Login</a>
        <a class="rounded-full bg-gold px-4 py-2 text-xs font-semibold text-black transition hover:brightness-110 sm:text-sm" href="/dashboard/new">
          <span class="hidden sm:inline">Start First Event Free</span><span class="sm:hidden">Start Free</span>
        </a>
      </div>
    </div>
  </nav>

  <section class="mx-auto grid max-w-6xl items-center gap-12 px-4 pb-20 pt-14 md:grid-cols-2 md:pt-24">
    <div>
      <span class="inline-block rounded-full border border-room-line bg-room-card px-4 py-1.5 text-xs text-gold">Built for Indian Wedding &amp; Event Photographers</span>
      <h1 class="mt-6 font-serif text-5xl font-semibold leading-[1.05] text-ivory sm:text-6xl">Get Your Couple's Album Picks Fast. Find the Matching RAWs in Seconds.</h1>
      <p class="mt-6 max-w-xl text-lg leading-relaxed text-zinc-400">Upload 100 photos a minute, let couples tap <span class="text-heart">❤️</span> on their phone with <span class="font-semibold text-gold">your studio branding</span> on every link, and copy the exact matching RAW files into one folder in seconds.</p>
      <a class="mt-8 inline-block rounded-full bg-gold px-8 py-4 text-base font-semibold text-black transition hover:brightness-110" href="/dashboard/new">Create Your Free Gallery →</a>
      <p class="mt-3 text-sm text-zinc-500">First event (up to 3,000 photos) is 100% free. Then pay just ₹99/event via UPI—no auto-renewing subscriptions.</p>
    </div>

    <div class="relative mx-auto w-[270px] rounded-[2.6rem] border-[7px] border-zinc-800 bg-ivory shadow-[0_30px_80px_-20px_rgba(212,175,55,0.25)] sm:w-[290px]">
      <div class="absolute left-1/2 top-2 z-20 h-5 w-20 -translate-x-1/2 rounded-full bg-black"></div>
      <div class="overflow-hidden rounded-[2rem]">
        <div class="flex items-center justify-between bg-ivory/90 px-4 pb-2 pt-9 backdrop-blur">
          <span class="font-serif text-lg text-ink">Rahul &amp; Priya</span>
          <span class="flex items-center gap-1 rounded-full bg-black/5 px-2.5 py-1 text-[11px] font-semibold tabular-nums text-ink">{svg_heart_sm} 248 / 250 Selected</span>
        </div>
        <div class="relative px-2">
          <div class="aspect-[4/5] overflow-hidden rounded-lg bg-gradient-to-br from-amber-100 to-rose-200">
            <img alt="" src="/demo/icfy_hero.jpg" class="h-full w-full object-cover">
          </div>
          <span class="absolute left-4 top-3 rounded-full bg-black/65 px-2.5 py-1 text-[10px] text-white backdrop-blur">✎ Make Black &amp; White</span>
          <span class="absolute bottom-3 right-4 grid h-9 w-9 place-items-center rounded-full bg-black/35 backdrop-blur">{svg_heart_filled}</span>
        </div>
        <div class="px-3 pt-3">
          <div class="rounded-full bg-emerald-600 py-3 text-center text-xs font-semibold text-white">Submit Final Selection</div>
        </div>
        <div class="pb-2 pt-3">
          <div class="mx-auto h-1 w-24 rounded-full bg-ink/25"></div>
        </div>
      </div>
    </div>
  </section>

  <section id="demo" class="mx-auto max-w-6xl scroll-mt-16 px-4 py-16 md:py-24">
    <h2 class="text-center font-serif text-4xl font-semibold text-ivory md:text-5xl">Try Tapping ❤️ Like Your Client</h2>
    <p class="mx-auto mt-3 max-w-xl text-center text-zinc-400">No sign-up. This is exactly how smooth it feels on their phone.</p>
    <div class="mt-10 md:mt-14">
      <div class="mx-auto max-w-3xl">
        <p class="mx-auto mb-4 max-w-xl text-center text-sm text-zinc-400">Tap the {svg_heart_inline} on photos you love. Tap {svg_msg_inline} to add a re-touching note for your photographer, like <span class="text-zinc-200">“Make it black &amp; white”</span>.</p>
        <div class="sticky top-16 z-10 mb-4 flex justify-center">
          <span class="rounded-full border border-room-line bg-room-card/90 px-5 py-2 text-sm font-semibold tabular-nums backdrop-blur">Demo Selection: <span id="demo-count" class="text-gold">0</span> / 6 Photos</span>
        </div>
        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3 md:gap-4">
          {demo_cards}
        </div>
        <div class="mt-8 text-center">
          <button id="export-preview-btn" disabled class="rounded-full bg-gold px-7 py-3 text-sm font-semibold text-black transition hover:brightness-110 disabled:opacity-40">See Photographer Export Preview</button>
          <p id="demo-tap-hint" class="mt-2 text-xs text-zinc-500">Tap a ❤️ first.</p>
        </div>
        <div id="export-preview-panel" class="hidden mt-6 rounded-2xl border border-gold/40 bg-room-card p-5">
          <div class="flex items-center justify-between gap-4">
            <p class="text-xs font-medium text-zinc-400">What you'd get (Copy with client notes)</p>
            <button id="export-copy-btn" class="inline-flex items-center gap-1.5 rounded-full border border-room-line bg-room px-3 py-1.5 text-xs font-medium text-ivory transition hover:border-gold">
              {svg_copy} <span id="export-copy-label">Copy</span>
            </button>
          </div>
          <code id="export-preview-code" class="mt-3 block whitespace-pre-wrap break-words rounded-lg bg-room p-4 font-mono text-sm text-gold"></code>
        </div>
      </div>
    </div>
  </section>

  {comparison_section}
  {how_section}
  {pricing_section}
  {faq_section}
  {cta_section}
  {footer_section}
</div>"##,
        svg_aperture = svg_aperture(),
        svg_heart_sm = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-heart h-3 w-3 fill-heart text-heart"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"></path></svg>"#,
        svg_heart_filled = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-heart h-5 w-5 fill-heart text-heart"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"></path></svg>"#,
        svg_heart_inline = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-heart inline h-4 w-4 fill-heart align-[-3px] text-heart"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"></path></svg>"#,
        svg_msg_inline = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-message-square inline h-4 w-4 align-[-3px] text-gold"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"></path></svg>"#,
        svg_copy = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-copy h-3.5 w-3.5"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"></rect><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"></path></svg>"#,
        demo_cards = demo_cards,
        comparison_section = render_comparison_section(),
        how_section = render_how_section(),
        pricing_section = render_pricing_section(),
        faq_section = render_faq_section(),
        cta_section = render_cta_section(),
        footer_section = render_footer_section(),
    )
}

fn render_demo_card(idx: usize, photo: &DemoPhoto) -> String {
    format!(
        r##"<div class="rounded-lg">
  <div class="group relative aspect-[4/5] overflow-hidden rounded-lg bg-gradient-to-br from-zinc-800 to-zinc-900">
    <img src="{src}" alt="" loading="lazy" class="h-full w-full object-cover transition-transform duration-500 group-hover:scale-105">
    <button id="heart-btn-{idx}" aria-label="Add to selection" class="absolute bottom-2 right-2 grid h-10 w-10 place-items-center rounded-full bg-black/40 backdrop-blur transition active:scale-90">
      <svg id="heart-svg-{idx}" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-heart h-5 w-5 text-white"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"></path></svg>
    </button>
    <button id="note-btn-{idx}" aria-label="Add a re-touching note" class="absolute bottom-2 left-2 grid h-10 w-10 place-items-center rounded-full backdrop-blur transition active:scale-90 bg-black/40 text-white">
      <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-message-square h-4 w-4"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"></path></svg>
    </button>
    <span id="note-badge-{idx}" class="hidden absolute left-2 top-2 max-w-[85%] truncate rounded-full bg-black/65 px-2.5 py-1 text-[11px] text-white backdrop-blur"></span>
  </div>
  <div id="note-wrap-{idx}" class="hidden mt-2">
    <input id="note-input-{idx}" maxlength="300" placeholder="e.g. Make Black &amp; White" class="w-full rounded-lg border border-room-line bg-room-card px-3 py-2 text-xs focus:border-gold focus:outline-none">
  </div>
</div>"##,
        src = photo.src,
        idx = idx
    )
}

fn render_comparison_section() -> String {
    let old_items = [
        "Uploading 15GB of heavy JPEGs takes hours on Wi-Fi",
        "Couples tap 4 menus per photo on Drive &amp; lose count",
        "Messy WhatsApp lists (\"Bhaiya please select IMG_0142, 0157...\")",
        "Hours wasted manually hunting .ARW / .CR3 RAW files one by one",
        "Paying ₹3,500–₹15,000/year for bloated features you never use",
    ];
    let fast_items = [
        "Upload around 100 photos a minute, not hours",
        "Couple swipes smoothly on mobile &amp; taps ❤️ up to their exact package limit",
        "Retouching notes stay attached to the exact photo",
        "1-click auto-copy of your couple's picked RAWs into one folder, notes included",
        "Pay per event (from ₹99) via UPI, or go Studio for unlimited events. Nothing auto-renews",
    ];

    let x_icon = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-x mt-0.5 h-4 w-4 shrink-0 text-red-500"><path d="M18 6 6 18"></path><path d="m6 6 12 12"></path></svg>"#;
    let check_icon = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-check mt-0.5 h-4 w-4 shrink-0 text-emerald-400"><path d="M20 6 9 17l-5-5"></path></svg>"#;

    let old_lis: String = old_items
        .iter()
        .map(|text| format!(r#"<li class="flex gap-3 text-sm text-zinc-400">{x_icon}{text}</li>"#))
        .collect();
    let fast_lis: String = fast_items
        .iter()
        .map(|text| format!(r#"<li class="flex gap-3 text-sm text-ivory">{check_icon}{text}</li>"#))
        .collect();

    format!(
        r##"<section class="mx-auto max-w-6xl scroll-mt-16 px-4 py-16 md:py-24">
  <h2 class="text-center font-serif text-4xl font-semibold text-ivory md:text-5xl">Old Way vs. Our Way</h2>
  <div class="mt-10 md:mt-14">
    <div class="mx-auto grid max-w-5xl gap-4 md:grid-cols-2">
      <div class="rounded-2xl border border-red-900/50 bg-room-card p-6">
        <h3 class="font-serif text-2xl text-red-400">The Old Way <span class="text-sm text-zinc-500">(Google Drive + WhatsApp)</span></h3>
        <ul class="mt-5 space-y-3">{old_lis}</ul>
      </div>
      <div class="rounded-2xl border border-gold/50 bg-room-card p-6 shadow-[0_0_60px_-25px_rgba(212,175,55,0.5)]">
        <h3 class="font-serif text-2xl text-gold">The Fast Way</h3>
        <ul class="mt-5 space-y-3">{fast_lis}</ul>
      </div>
    </div>
  </div>
</section>"##
    )
}

fn render_how_section() -> String {
    let icon_folder = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-folder-up h-6 w-6 text-zinc-500"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"></path><path d="M12 10v6"></path><path d="m9 13 3-3 3 3"></path></svg>"#;
    let icon_share = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-share2 h-6 w-6 text-zinc-500"><circle cx="18" cy="5" r="3"></circle><circle cx="6" cy="12" r="3"></circle><circle cx="18" cy="19" r="3"></circle><line x1="8.59" x2="15.42" y1="13.51" y2="17.49"></line><line x1="15.41" x2="8.59" y1="6.51" y2="10.49"></line></svg>"#;
    let icon_zap = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-zap h-6 w-6 text-zinc-500"><path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"></path></svg>"#;

    let pills = [
        "Sony .ARW",
        "Canon .CR3",
        "Nikon .NEF",
        "Adobe Lightroom",
        "Photoshop (Bridge)",
        "Windows &amp; Mac",
    ];
    let pill_html: String = pills
        .iter()
        .map(|p| format!(r#"<span class="rounded-full border border-room-line px-4 py-1.5 text-xs text-zinc-400">{p}</span>"#))
        .collect();

    format!(
        r##"<section id="how" class="mx-auto max-w-6xl scroll-mt-16 px-4 py-16 md:py-24">
  <h2 class="text-center font-serif text-4xl font-semibold text-ivory md:text-5xl">Three Steps. That's It.</h2>
  <div class="mt-10 md:mt-14">
    <div class="grid gap-4 md:grid-cols-3">
      <div class="rounded-2xl border border-room-line bg-room-card p-6 transition hover:border-gold/60">
        <div class="flex items-center justify-between"><span class="font-serif text-4xl text-gold">01</span>{icon_folder}</div>
        <h3 class="mt-4 text-lg font-semibold text-ivory">Drop Your JPG Proof Folder</h3>
        <p class="mt-2 text-sm leading-relaxed text-zinc-400">Select your exported proof folder. Thousands of photos get ready automatically, and your original camera filenames stay exactly as they are.</p>
      </div>
      <div class="rounded-2xl border border-room-line bg-room-card p-6 transition hover:border-gold/60">
        <div class="flex items-center justify-between"><span class="font-serif text-4xl text-gold">02</span>{icon_share}</div>
        <h3 class="mt-4 text-lg font-semibold text-ivory">Share Your Branded Gallery Link &amp; PIN</h3>
        <p class="mt-2 text-sm leading-relaxed text-zinc-400">Send the private gallery link to your couple on WhatsApp. When they share it with family and friends, your studio name button appears on every phone—turning one wedding into your next three bookings.</p>
      </div>
      <div class="rounded-2xl border border-room-line bg-room-card p-6 transition hover:border-gold/60">
        <div class="flex items-center justify-between"><span class="font-serif text-4xl text-gold">03</span>{icon_zap}</div>
        <h3 class="mt-4 text-lg font-semibold text-ivory">Auto-Copy Your Picked RAWs Into One Folder</h3>
        <p class="mt-2 text-sm leading-relaxed text-zinc-400">Choose your RAW folder and IclickforYou copies exactly the photos your couple picked into a clean folder, with their retouching notes beside them. Your originals stay untouched and nothing is uploaded. Prefer to search by hand? Copy the filenames for Lightroom, Bridge, Windows or Mac.</p>
      </div>
    </div>
    <div class="mt-8 flex flex-wrap justify-center gap-2">{pill_html}</div>
  </div>
</section>"##
    )
}

fn render_pricing_section() -> String {
    struct Tier<'a> {
        name: &'a str,
        price: &'a str,
        sub: &'a str,
        badge: Option<&'a str>,
        highlighted: bool,
        features: [&'a str; 5],
        cta: &'a str,
        href: &'a str,
    }

    let tiers = [
        Tier {
            name: "Starter Trial",
            price: "₹0",
            sub: "free forever",
            badge: None,
            highlighted: false,
            features: [
                "1 event, up to 3,000 photos",
                "Gallery open for 15 days",
                "Couples pick on their phone",
                "Auto-copy picked RAWs to a folder",
                "Copy filenames, ZIP and PDF",
            ],
            cta: "Start Free",
            href: "/dashboard/new?plan=free",
        },
        Tier {
            name: "Event Pass",
            price: "₹99",
            sub: "one time · UPI",
            badge: None,
            highlighted: false,
            features: [
                "1 event, up to 5,000 photos",
                "Gallery open for 30 days",
                "Client messages on photos",
                "Auto-copy picked RAWs to a folder",
                "All exports",
            ],
            cta: "Get Event Pass",
            href: "/dashboard/new?plan=event",
        },
        Tier {
            name: "Mega Wedding Pass",
            price: "₹149",
            sub: "one time · UPI",
            badge: Some("Most Popular"),
            highlighted: true,
            features: [
                "1 event, up to 8,000 photos",
                "Gallery open for 60 days",
                "Client messages on photos",
                "Auto-copy picked RAWs to a folder",
                "All exports",
            ],
            cta: "Get Mega Wedding Pass",
            href: "/dashboard/new?plan=wedding",
        },
        Tier {
            name: "Studio Monthly",
            price: "₹299",
            sub: "per month · cancel anytime",
            badge: None,
            highlighted: false,
            features: [
                "Unlimited events",
                "Unlimited photos",
                "Gallery open for 45 days per event",
                "Pay each month by UPI, no auto-renewal",
                "All exports",
            ],
            cta: "Get Studio Monthly",
            href: "/dashboard/studio?plan=monthly",
        },
        Tier {
            name: "Studio Annual",
            price: "₹1,499",
            sub: "per year (₹125/month)",
            badge: Some("Best Value · Save 58%"),
            highlighted: true,
            features: [
                "Unlimited events",
                "Unlimited photos",
                "Gallery open for 60 days per event",
                "One UPI payment for the year, no auto-renewal",
                "All exports",
            ],
            cta: "Get Studio Annual",
            href: "/dashboard/studio?plan=annual",
        },
    ];

    let check_gold = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-check mt-0.5 h-4 w-4 shrink-0 text-gold"><path d="M20 6 9 17l-5-5"></path></svg>"#;

    let cards_html: String = tiers
        .iter()
        .map(|t| {
            let border = if t.highlighted { "border-2 border-gold" } else { "border border-room-line" };
            let badge_html = t.badge.map(|b| format!(r#"<span class="absolute -top-3 left-1/2 -translate-x-1/2 whitespace-nowrap rounded-full bg-gold px-3 py-1 text-[11px] font-semibold text-black">{b}</span>"#)).unwrap_or_default();
            let lis: String = t.features.iter().map(|f| format!(r#"<li class="flex gap-2.5 text-sm text-zinc-300">{check_gold}{f}</li>"#)).collect();
            let cta_style = if t.highlighted {
                "bg-gold text-black hover:brightness-110"
            } else {
                "border border-room-line hover:border-gold"
            };
            format!(
                r##"<div class="relative flex flex-col rounded-2xl bg-room-card p-6 {border}">
  {badge_html}
  <h3 class="text-sm font-medium text-zinc-400">{name}</h3>
  <p class="mt-3"><span class="font-serif text-5xl text-ivory">{price}</span></p>
  <p class="text-sm text-zinc-500">{sub}</p>
  <ul class="mt-6 flex-1 space-y-3">{lis}</ul>
  <a class="mt-8 block rounded-full py-3 text-center text-sm font-semibold transition {cta_style}" href="{href}">{cta}</a>
</div>"##,
                name = t.name,
                price = t.price,
                sub = t.sub,
                href = t.href,
                cta = t.cta
            )
        })
        .collect();

    format!(
        r##"<section id="pricing" class="mx-auto max-w-6xl scroll-mt-16 px-4 py-16 md:py-24">
  <h2 class="text-center font-serif text-4xl font-semibold text-ivory md:text-5xl">Pay Per Wedding. Or Go Unlimited. All via UPI.</h2>
  <p class="mx-auto mt-3 max-w-xl text-center text-zinc-400">Start free, no credit card. Studio plans are prepaid and never auto-renew.</p>
  <div class="mt-10 md:mt-14">
    <div class="mx-auto grid max-w-7xl gap-4 md:grid-cols-2 lg:grid-cols-5">{cards_html}</div>
    <p class="mt-8 text-center text-sm text-zinc-400">Not sure which plan fits you? <a target="_blank" rel="noopener noreferrer" class="font-medium text-gold underline-offset-4 hover:underline" href="/guide">Read our plain-English guide →</a></p>
  </div>
</section>"##
    )
}

fn render_faq_section() -> String {
    let faqs = [
        (
            "Do I upload my heavy .ARW / .CR3 RAW files?",
            "No. You drop your exported JPG proof folder, not your RAWs. Keep the original camera filenames (like DSC_0412.JPG) so they match your RAW files later. Your RAWs never leave your computer.",
        ),
        (
            "How does the Selected RAWs folder work?",
            "When your couple has sent their picks, click “Choose My RAW Folder” and select the folder that holds your RAW files. IclickforYou finds the photos your couple picked by filename and copies them into a new folder inside it, for example Selected_250_RAWs, with a Client_Notes.txt if they left retouching notes. Your originals are never moved, changed or deleted, and nothing is uploaded: it all happens in your browser, on your own computer. It works in Chrome or Edge on a Windows or Mac computer, and it tells you if any picked photo has no RAW in the folder. Prefer to search by hand? You can also copy the filenames for Lightroom, Photoshop (Bridge), Windows search or Mac Finder.",
        ),
        (
            "Do brides and grooms need to download an app or create an account?",
            "No. They open the gallery link you send them (on WhatsApp or email), enter the 4-digit PIN, and start tapping ❤️. It works in any phone browser.",
        ),
        (
            "Do I have to take a subscription? Does anything auto-renew?",
            "No subscription is needed, and nothing ever auto-renews. You can pay per event (₹99 for up to 5,000 photos, ₹149 for up to 8,000) via UPI, only when you need it, and your first event is free. If you shoot a lot, Studio Monthly (₹299) or Studio Annual (₹1,499, about ₹125 a month) gives you unlimited events. Studio is prepaid: you pay by UPI for 30 days or a year, and when it ends you simply pay again if you want to continue. There is nothing to cancel.",
        ),
        (
            "What happens to photos after the event closes?",
            "Galleries close automatically after 15 to 60 days, depending on your plan, to protect your client's privacy. Your selected filename list stays saved in your dashboard.",
        ),
    ];

    let chevron = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-chevron-down h-5 w-5 shrink-0 text-gold transition-transform group-open:rotate-180"><path d="m6 9 6 6 6-6"></path></svg>"#;

    let items: String = faqs
        .iter()
        .map(|(q, a)| {
            format!(
                r##"<details class="group rounded-xl border border-room-line bg-room-card px-5 py-4">
  <summary class="flex cursor-pointer list-none items-center justify-between gap-4 font-medium text-ivory [&amp;::-webkit-details-marker]:hidden">{q}{chevron}</summary>
  <p class="mt-3 text-sm leading-relaxed text-zinc-400">{a}</p>
</details>"##
            )
        })
        .collect();

    format!(
        r##"<section class="mx-auto max-w-6xl scroll-mt-16 px-4 py-16 md:py-24">
  <h2 class="text-center font-serif text-4xl font-semibold text-ivory md:text-5xl">Questions Photographers Ask</h2>
  <div class="mt-10 md:mt-14">
    <div class="mx-auto max-w-3xl space-y-3">{items}</div>
  </div>
</section>"##
    )
}

fn render_cta_section() -> String {
    r##"<section class="px-4 pb-20">
  <div class="mx-auto max-w-4xl rounded-3xl border border-gold/40 bg-room-card px-6 py-14 text-center shadow-[0_0_80px_-30px_rgba(212,175,55,0.5)]">
    <h2 class="font-serif text-3xl font-semibold md:text-4xl">From Shoot to Selected in One Tap—With Your Studio Branding on Every Guest's Phone.</h2>
    <a class="mt-8 inline-block rounded-full bg-gold px-8 py-4 text-base font-semibold text-black transition hover:brightness-110" href="/signup">Start First Event Free →</a>
  </div>
</section>"##
        .to_string()
}

fn render_footer_section() -> String {
    let insta = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-instagram h-5 w-5"><rect width="20" height="20" x="2" y="2" rx="5" ry="5"></rect><path d="M16 11.37A4 4 0 1 1 12.63 8 4 4 0 0 1 16 11.37z"></path><line x1="17.5" x2="17.51" y1="6.5" y2="6.5"></line></svg>"#;
    let yt = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-youtube h-5 w-5"><path d="M2.5 17a24.12 24.12 0 0 1 0-10 2 2 0 0 1 1.4-1.4 49.56 49.56 0 0 1 16.2 0A2 2 0 0 1 21.5 7a24.12 24.12 0 0 1 0 10 2 2 0 0 1-1.4 1.4 49.55 49.55 0 0 1-16.2 0A2 2 0 0 1 2.5 17"></path><path d="m10 15 5-3-5-3z"></path></svg>"#;

    format!(
        r##"<footer class="border-t border-room-line py-8 text-center text-xs text-zinc-500">
  <p>© 2026 IclickforYou · Deepak Kashyap Photography · <a href="tel:+917489952917" class="text-gold hover:underline">📞 7489952917</a> · <a href="https://www.instagram.com/iclickforyou_/" target="_blank" rel="noreferrer" class="text-gold hover:underline">@iclickforyou_</a></p>
  <p class="mt-2 flex flex-wrap justify-center gap-x-4 gap-y-1">
    <a class="transition hover:text-white" href="/contact">Contact us</a>
    <a class="transition hover:text-white" href="/terms">Terms of Service</a>
    <a class="transition hover:text-white" href="/privacy">Privacy Policy</a>
    <a class="transition hover:text-white" href="/refunds">Cancellation &amp; Refund Policy</a>
  </p>
  <span class="inline-flex items-center gap-1 mt-3">
    <a href="https://www.instagram.com/iclickforyou_/" target="_blank" rel="noreferrer" aria-label="IclickforYou on Instagram (@iclickforyou_)" class="inline-flex items-center justify-center rounded-full p-2 transition hover:text-gold">{insta}</a>
    <a href="https://www.youtube.com/@Deepakkashyapphotography/posts" target="_blank" rel="noreferrer" aria-label="IclickforYou on YouTube" class="inline-flex items-center justify-center rounded-full p-2 transition hover:text-gold">{yt}</a>
  </span>
</footer>"##
    )
}

pub fn svg_aperture() -> &'static str {
    r#"<img src="/demo/iclickforyou_logo.jpg" alt="IclickforYou" class="h-8 w-8 rounded-full object-cover border border-gold/60">"#
}

fn render_subpage_nav() -> String {
    format!(
        r##"<nav class="sticky top-0 z-40 border-b border-room-line bg-room/85 backdrop-blur-md">
  <div class="mx-auto flex max-w-6xl items-center justify-between px-4 py-3">
    <a class="flex items-center gap-2 font-serif text-2xl" href="/">
      {svg_aperture} IclickforYou
    </a>
    <div class="flex items-center gap-4">
      <a class="text-sm text-zinc-400 transition hover:text-ivory" href="/">← Back to Home</a>
      <a class="rounded-full bg-gold px-4 py-2 text-xs font-semibold text-black transition hover:brightness-110 sm:text-sm" href="/dashboard/new">Start Free</a>
    </div>
  </div>
</nav>"##,
        svg_aperture = svg_aperture()
    )
}

fn render_info_page(title: &str, body: &str) -> String {
    format!(
        r##"<div class="min-h-screen bg-room text-ivory flex flex-col">
  {nav}
  <main class="flex-1 mx-auto w-full max-w-3xl px-4 py-16">
    <div class="rounded-2xl border border-room-line bg-room-card p-8">
      <h1 class="font-serif text-3xl font-semibold text-ivory">{title}</h1>
      <p class="mt-4 text-sm leading-relaxed text-zinc-400">{body}</p>
      <a href="/" class="mt-8 inline-block rounded-full bg-gold px-6 py-2.5 text-sm font-semibold text-black transition hover:brightness-110">← Back to IclickforYou</a>
    </div>
  </main>
  {footer}
</div>"##,
        nav = render_subpage_nav(),
        footer = render_footer_section()
    )
}
