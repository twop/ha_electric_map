//! Loading and saving projects: JSON, URL fetch, localStorage drafts, file download.

use crate::model::Project;

const DRAFT_KEY: &str = "electrical-map:draft";
const AUTOSAVE_KEY: &str = "electrical-map:autosave";

pub fn project_to_json(p: &Project) -> String {
    crate::json_format::to_pretty(&serde_json::to_value(p).expect("project serializes"))
}

pub fn project_from_json(s: &str) -> Result<Project, String> {
    serde_json::from_str(s).map_err(|e| format!("Invalid project file: {e}"))
}

pub fn demo_project() -> Project {
    project_from_json(include_str!("../examples/demo-house.json")).expect("demo is valid")
}

pub async fn fetch_project(url: &str) -> Result<Project, String> {
    let resp = gloo_net::http::Request::get(url)
        .cache(web_sys::RequestCache::NoCache)
        .send()
        .await
        .map_err(|e| format!("Could not load {url}: {e}"))?;
    if !resp.ok() {
        return Err(format!("Could not load {url}: HTTP {}", resp.status()));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Could not read {url}: {e}"))?;
    project_from_json(&text)
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load_draft() -> Option<Project> {
    let s = storage()?.get_item(DRAFT_KEY).ok().flatten()?;
    project_from_json(&s).ok()
}

pub fn save_draft(p: &Project) {
    if let Some(s) = storage() {
        let _ = s.set_item(DRAFT_KEY, &serde_json::to_string(p).unwrap_or_default());
    }
}

pub fn clear_draft() {
    if let Some(s) = storage() {
        let _ = s.remove_item(DRAFT_KEY);
    }
}

/// Autosave to Home Assistant (on unless turned off).
pub fn autosave_enabled() -> bool {
    storage()
        .and_then(|s| s.get_item(AUTOSAVE_KEY).ok().flatten())
        .is_none_or(|v| v != "off")
}

pub fn set_autosave(on: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(AUTOSAVE_KEY, if on { "on" } else { "off" });
    }
}

/// Offers `contents` to the user as a file download.
pub fn download(filename: &str, contents: &str) -> Result<(), String> {
    use wasm_bindgen::JsCast;
    let err = |e: wasm_bindgen::JsValue| format!("Download failed: {e:?}");
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(contents));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("application/json");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts).map_err(err)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(err)?;
    let doc = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("no document")?;
    let a: web_sys::HtmlAnchorElement = doc.create_element("a").map_err(err)?.unchecked_into();
    a.set_href(&url);
    a.set_download(filename);
    a.click();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

/// Reads a query string parameter of the page URL.
pub fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(name)
}

pub fn file_name_for(p: &Project) -> String {
    let slug: String = p
        .name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!("{}.json", if slug.is_empty() { "house" } else { &slug })
}
