//! The browser. Paths keep their meaning for the rest of the app, only where they lead differs:
//! `/cloud/<id>/<name>.voltcad` is a project of the signed-in workspace (saved by the server, see web/functions),
//! `/public/<slug>/<id>/<name>.voltcad` is a shared public project,
//! `/download/<name>` hands the file to the browser, `/picked/<name>` is a file the person picked or dropped, and
//! anything else (settings, library packs, feedback) is kept in localStorage.
//!
//! The browser has no blocking dialogs or requests, so results come back later: `events` hands them to the app.

use super::Platform;
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Blob, HtmlAnchorElement, HtmlInputElement, Url};

const PAGE_LIMIT: usize = 20;

/// Something that finished after the call that started it.
pub enum Event {
    /// A file is ready to be read at this path. The text says what it was picked for (`pick_open`'s `desc`).
    Opened(PathBuf, String),
    Saved(PathBuf),
    /// The last save did not reach the server: the drawing still has unsaved changes.
    SaveFailed(String),
    Failed(String),
}

/// A project of the workspace, as the server lists it.
#[derive(Clone, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    /// Milliseconds since 1970.
    updated: f64,
    pub by: String,
}

impl Item {
    /// The last change in the person's own time and date format.
    pub fn when(&self) -> String {
        js_sys::Date::new(&self.updated.into()).to_locale_string("default", &JsValue::UNDEFINED).into()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectPage {
    items: Vec<Item>,
    total: usize,
    has_more: bool,
    next_offset: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Doc {
    name: String,
    #[allow(dead_code)]
    rev: u64,
    data: String,
    #[serde(default)]
    can_edit: Option<bool>,
}

thread_local! {
    static FILES: RefCell<HashMap<PathBuf, String>> = RefCell::default();
    static EVENTS: RefCell<Vec<Event>> = RefCell::default();
    /// The server's revision of each project opened or saved here; it refuses a save based on an older one.
    static REVS: RefCell<HashMap<String, u64>> = RefCell::default();
    static PROJECTS: RefCell<Vec<Item>> = RefCell::default();
    static PROJECTS_LOADED: Cell<bool> = const { Cell::new(false) };
    static PROJECTS_LOADING: Cell<bool> = const { Cell::new(false) };
    static PROJECTS_HAS_MORE: Cell<bool> = const { Cell::new(false) };
    static PROJECTS_TOTAL: Cell<usize> = const { Cell::new(0) };
    static PROJECTS_OFFSET: Cell<usize> = const { Cell::new(0) };
    static SAVING: Cell<bool> = const { Cell::new(false) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static CTX: RefCell<Option<egui::Context>> = RefCell::default();
}

/// Draw a frame: something changed while the app was idle.
fn wake() {
    CTX.with_borrow(|c| {
        if let Some(c) = c {
            c.request_repaint();
        }
    });
}

fn push(e: Event) {
    EVENTS.with_borrow_mut(|v| v.push(e));
    wake();
}

/// What finished since the last frame.
pub fn events() -> Vec<Event> {
    EVENTS.take()
}

pub fn host_allowed() -> bool {
    let Some(win) = web_sys::window() else { return false };
    let Ok(Some(top)) = win.top() else { return false };
    if !js_sys::Object::is(top.as_ref(), win.as_ref()) {
        return false;
    }
    let Ok(host) = win.location().hostname() else { return false };
    let host = host.to_ascii_lowercase();
    matches!(host.as_str(), "voltcad.airaalfariors.workers.dev" | "localhost" | "127.0.0.1")
}

/// Call once at start: finished work wakes `ctx`, and leaving the page with unsaved changes asks first.
/// Projects are NOT eagerly loaded at startup; `ensure_projects_loaded()` fetches them lazily when opened.
pub fn install(ctx: &egui::Context) {
    CTX.set(Some(ctx.clone()));
    let ask = Closure::<dyn Fn(web_sys::Event)>::new(|e: web_sys::Event| {
        if DIRTY.get() || SAVING.get() {
            e.prevent_default();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.add_event_listener_with_callback("beforeunload", ask.as_ref().unchecked_ref());
        let load_pub = Closure::<dyn Fn(String, String)>::new(|slug: String, pid: String| {
            open_public_project(slug, pid);
        });
        let _ = js_sys::Reflect::set(&w, &JsValue::from_str("__voltcadLoadPublicProject"), load_pub.as_ref().unchecked_ref());
        load_pub.forget();
    }
    ask.forget();
}

pub fn set_dirty(dirty: bool) {
    DIRTY.set(dirty);
}

pub fn saving() -> bool {
    SAVING.get()
}

fn doc_attr(attr: &str) -> String {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
        .and_then(|e| e.get_attribute(attr))
        .unwrap_or_default()
}

pub fn display_name() -> String {
    doc_attr("data-display-name")
}

pub fn workspace_name() -> String {
    doc_attr("data-workspace-name")
}

pub fn workspace_role() -> String {
    let r = doc_attr("data-workspace-role");
    if r.is_empty() { "owner".into() } else { r }
}

pub fn workspace_visibility() -> String {
    let v = doc_attr("data-workspace-visibility");
    if v.is_empty() { "private".into() } else { v }
}

pub fn public_slug() -> String {
    doc_attr("data-public-slug")
}

pub fn can_edit() -> bool {
    let role = workspace_role();
    if !public_slug().is_empty() {
        return workspace_visibility() == "public_edit";
    }
    role != "viewer"
}

pub fn open_web_modal(kind: &str) {
    if let Some(w) = web_sys::window()
        && let Ok(f) = js_sys::Reflect::get(&w, &JsValue::from_str("__voltcadOpenModal"))
        && let Ok(func) = f.dyn_into::<js_sys::Function>()
    {
        let _ = func.call1(&w, &JsValue::from_str(kind));
    }
}

// ---------------------------------------------------------------- HTTP

fn js(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>().map_or_else(|| format!("{e:?}"), |e| String::from(e.message()))
}

/// One HTTPS request: the status and the body. Redirects are refused: a key in the headers must not travel on.
pub async fn fetch(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> Result<(u16, String), String> {
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_redirect(web_sys::RequestRedirect::Error);
    init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(120_000)));
    if let Some(b) = body {
        init.set_body(&b.into());
    }
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(js)?;
    for (k, v) in headers {
        req.headers().set(k, v).map_err(js)?;
    }
    let win = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = JsFuture::from(win.fetch_with_request(&req)).await.map_err(js)?.unchecked_into();
    let text = JsFuture::from(resp.text().map_err(js)?).await.map_err(js)?;
    Ok((resp.status(), text.as_string().unwrap_or_default()))
}

/// "<person>:<workspace>", set on the page after sign-in.
fn scope() -> String {
    doc_attr("data-scope")
}

/// A call to VoltCAD's own server; an answer other than 2xx becomes its `error` text.
async fn api(method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> Result<String, String> {
    let scope = scope();
    let headers = [headers, &[("x-voltcad-scope", scope.as_str())]].concat();
    let (status, text) = fetch(method, &format!("/api{path}"), &headers, body).await?;
    if (200..300).contains(&status) {
        return Ok(text);
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    Err(v["error"].as_str().map_or_else(|| format!("the server answered {status}"), String::from))
}

// ---------------------------------------------------------------- workspace projects (paginated, lazy)

pub fn projects() -> Vec<Item> {
    PROJECTS.with_borrow(Clone::clone)
}

pub fn projects_loading() -> bool {
    PROJECTS_LOADING.get()
}

pub fn projects_has_more() -> bool {
    PROJECTS_HAS_MORE.get()
}

pub fn projects_total() -> usize {
    PROJECTS_TOTAL.get()
}

pub fn ensure_projects_loaded() {
    if !public_slug().is_empty() {
        return;
    }
    if !PROJECTS_LOADED.get() && !PROJECTS_LOADING.get() {
        load_projects_page(true);
    }
}

pub fn load_more_projects() {
    if PROJECTS_HAS_MORE.get() && !PROJECTS_LOADING.get() {
        load_projects_page(false);
    }
}

pub fn refresh_projects() {
    if !public_slug().is_empty() {
        return;
    }
    load_projects_page(true);
}

fn load_projects_page(reset: bool) {
    if PROJECTS_LOADING.replace(true) {
        return;
    }
    let offset = if reset { 0 } else { PROJECTS_OFFSET.get() };
    spawn_local(async move {
        let res = api("GET", &format!("/projects?limit={PAGE_LIMIT}&offset={offset}"), &[], None).await;
        PROJECTS_LOADING.set(false);
        match res {
            Ok(t) => {
                if let Ok(page) = serde_json::from_str::<ProjectPage>(&t) {
                    PROJECTS.with_borrow_mut(|list| {
                        if reset {
                            *list = page.items;
                        } else {
                            for item in page.items {
                                if !list.iter().any(|x| x.id == item.id) {
                                    list.push(item);
                                }
                            }
                        }
                    });
                    PROJECTS_TOTAL.set(page.total);
                    PROJECTS_HAS_MORE.set(page.has_more);
                    PROJECTS_OFFSET.set(page.next_offset);
                    PROJECTS_LOADED.set(true);
                } else if let Ok(legacy) = serde_json::from_str::<Vec<Item>>(&t) {
                    PROJECTS_TOTAL.set(legacy.len());
                    PROJECTS_HAS_MORE.set(false);
                    PROJECTS_OFFSET.set(legacy.len());
                    PROJECTS.set(legacy);
                    PROJECTS_LOADED.set(true);
                } else {
                    push(Event::Failed("The project list had an unexpected format.".into()));
                }
            }
            Err(e) => push(Event::Failed(format!("The project list couldn't be loaded: {e}"))),
        }
        wake();
    });
}

fn file_name(name: &str, ext: &str) -> String {
    format!("{}.{ext}", crate::settings::file_stem(name))
}

pub fn open_project(id: String) {
    spawn_local(async move {
        match api("GET", &format!("/projects/{id}"), &[], None).await.and_then(|t| serde_json::from_str::<Doc>(&t).map_err(|e| e.to_string())) {
            Ok(d) => {
                let path = Path::new("/cloud").join(&id).join(file_name(&d.name, "voltcad"));
                REVS.with_borrow_mut(|r| r.insert(id, d.rev));
                FILES.with_borrow_mut(|f| f.insert(path.clone(), d.data));
                let _ = d.can_edit;
                push(Event::Opened(path, "Project".into()));
            }
            Err(e) => push(Event::Failed(format!("Open failed: {e}"))),
        }
    });
}

pub fn open_public_project(slug: String, id: String) {
    spawn_local(async move {
        match fetch("GET", &format!("/api/public/{slug}/projects/{id}"), &[], None).await {
            Ok((200, text)) => match serde_json::from_str::<Doc>(&text) {
                Ok(d) => {
                    let path = Path::new("/public").join(&slug).join(&id).join(file_name(&d.name, "voltcad"));
                    REVS.with_borrow_mut(|r| r.insert(id, d.rev));
                    FILES.with_borrow_mut(|f| f.insert(path.clone(), d.data));
                    push(Event::Opened(path, "Project".into()));
                }
                Err(e) => push(Event::Failed(format!("Open failed: {e}"))),
            },
            Ok((status, text)) => push(Event::Failed(format!("Open failed ({status}): {text}"))),
            Err(e) => push(Event::Failed(format!("Open failed: {e}"))),
        }
    });
}

fn save_project(path: &Path, id: String, text: String) -> std::io::Result<()> {
    if !can_edit() {
        return Err(Error::new(ErrorKind::PermissionDenied, "viewers cannot save changes in this workspace"));
    }
    // One save at a time: the next one needs the revision this one gets.
    if SAVING.replace(true) {
        return Err(Error::new(ErrorKind::WouldBlock, "the previous save is still running; try again in a moment"));
    }
    let path = path.to_path_buf();
    spawn_local(async move {
        let name = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["name"].as_str().map(String::from)).unwrap_or_default();
        let name = String::from(js_sys::encode_uri_component(&name));
        let rev = REVS.with_borrow(|r| r.get(&id).copied()).unwrap_or(0).to_string();
        let r = api("PUT", &format!("/projects/{id}"), &[("content-type", "application/json"), ("x-voltcad-rev", &rev), ("x-voltcad-name", &name)], Some(&text)).await;
        SAVING.set(false);
        match r.and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok().and_then(|v| v["rev"].as_u64()).ok_or_else(|| "unexpected answer".into())) {
            Ok(rev) => {
                REVS.with_borrow_mut(|r| r.insert(id, rev));
                push(Event::Saved(path));
                refresh_projects();
            }
            Err(e) => push(Event::SaveFailed(e)),
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- files

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// People sharing a browser don't share settings.
fn key(path: &Path) -> String {
    format!("voltcad:{}:{}", scope(), path.display())
}

pub fn read(path: &Path) -> Option<String> {
    FILES.with_borrow(|f| f.get(path).cloned()).or_else(|| storage()?.get_item(&key(path)).ok()?)
}

pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Ok(name) = path.strip_prefix("/download") {
        return download(&name.to_string_lossy(), bytes).map_err(|e| Error::other(js(e)));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::new(ErrorKind::InvalidData, "not text"))?;
    if let Ok(p) = path.strip_prefix("/cloud") {
        let id = p.iter().next().unwrap_or_default().to_string_lossy().into_owned();
        return save_project(path, id, text.to_string());
    }
    storage().and_then(|s| s.set_item(&key(path), text).ok()).ok_or_else(|| Error::new(ErrorKind::StorageFull, "the browser's storage is full or switched off"))
}

pub fn remove(path: &Path) {
    if let Some(s) = storage() {
        let _ = s.remove_item(&key(path));
    }
}

/// The files and folders directly in `dir`.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let Some(s) = storage() else { return Vec::new() };
    let root = key(dir) + "/";
    let mut out: Vec<PathBuf> = (0..s.length().unwrap_or(0)).filter_map(|i| Some(dir.join(s.key(i).ok()??.strip_prefix(&root)?.split('/').next()?))).collect();
    out.sort();
    out.dedup();
    out
}

fn download(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let url = Url::create_object_url_with_blob(&Blob::new_with_u8_array_sequence(&parts)?)?;
    let win = web_sys::window().ok_or("no window")?;
    let doc = win.document().ok_or("no document")?;
    let a: HtmlAnchorElement = doc.create_element("a")?.unchecked_into();
    a.set_href(&url);
    a.set_download(name);
    a.click();
    let revoke_url = url.clone();
    let revoke = Closure::once(move || {
        let _ = Url::revoke_object_url(&revoke_url);
    });
    let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.as_ref().unchecked_ref(), 60_000);
    revoke.forget();
    Ok(())
}

/// Read a picked or dropped file, then report it as `Opened`.
async fn take(name: String, size: f64, desc: String, bytes: impl Future<Output = Result<Vec<u8>, String>>) {
    if size > crate::settings::MAX_OPEN_BYTES as f64 {
        return push(Event::Failed(format!("Open failed: the limit is {} MB", crate::settings::MAX_OPEN_BYTES / 1_048_576)));
    }
    match bytes.await.and_then(|b| String::from_utf8(b).map_err(|_| "not a text file".into())) {
        Ok(text) => {
            let path = Path::new("/picked").join(name);
            FILES.with_borrow_mut(|f| f.insert(path.clone(), text));
            push(Event::Opened(path, desc));
        }
        Err(e) => push(Event::Failed(format!("Open failed: {e}"))),
    }
}

pub fn dropped(file: egui::DroppedFileHandle) {
    spawn_local(async move {
        let name = file.path().to_string_lossy().into_owned();
        take(name, 0.0, String::new(), file.bytes_async()).await;
    });
}

fn pick(desc: &str, exts: &[&str]) -> Option<()> {
    let input: HtmlInputElement = web_sys::window()?.document()?.create_element("input").ok()?.unchecked_into();
    input.set_type("file");
    input.set_accept(&exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(","));
    let (picker, desc) = (input.clone(), desc.to_string());
    let done = Closure::once_into_js(move || {
        let Some(file) = picker.files().and_then(|f| f.get(0)) else { return };
        spawn_local(async move {
            let bytes = async { JsFuture::from(file.array_buffer()).await.map(|b| js_sys::Uint8Array::new(&b).to_vec()).map_err(js) };
            take(file.name(), file.size(), desc, bytes).await;
        });
    });
    input.set_onchange(Some(done.unchecked_ref()));
    input.click();
    Some(())
}

pub struct Web;

impl Platform for Web {
    /// Always `None`: the picked file arrives later as `Event::Opened`.
    fn pick_open(&self, desc: &str, exts: &[&str]) -> Option<PathBuf> {
        pick(desc, exts);
        None
    }
    /// A project gets a new place in the workspace; everything else is downloaded.
    fn pick_save(&self, _desc: &str, exts: &[&str], name: &str) -> Option<PathBuf> {
        if exts == ["voltcad"] {
            let id = web_sys::window()?.crypto().ok()?.random_uuid();
            return Some(Path::new("/cloud").join(id).join(name));
        }
        Some(Path::new("/download").join(name))
    }
    fn ask_unsaved(&self, name: &str) -> Option<bool> {
        let ask = format!("\"{name}\" has changes that are not saved. Continue and lose them?");
        web_sys::window()?.confirm_with_message(&ask).ok()?.then_some(false)
    }
    fn open_url(&self, url: &str) -> bool {
        web_sys::window().and_then(|w| w.open_with_url_and_target_and_features(url, "_blank", "noopener").ok()).is_some()
    }
    fn post_json(&self, _url: &str, _headers: &[(&str, &str)], _body: &serde_json::Value) -> Result<serde_json::Value, String> {
        Err("not available in the browser".into())
    }
    fn get_text(&self, _url: &str) -> Result<String, String> {
        Err("not available in the browser".into())
    }
    fn native_menu(&self) -> bool {
        false
    }
}
