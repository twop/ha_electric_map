//! Saving to Home Assistant through the `electrical_map` integration
//! (`custom_components/electrical_map`).
//!
//! The integration serves this app on HA's own origin and shows it in an iframe (sidebar panel or
//! Webpage card). The app borrows the access token of the surrounding HA frontend, so there is no
//! separate login.

use crate::model::Project;

const API: &str = "/api/electrical_map/project";

/// True when running inside a Home Assistant frontend on the same origin (the parent window
/// exposes `hassConnection`). Cross-origin parents throw on access, which also yields false.
pub fn detect() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let Ok(Some(parent)) = win.parent() else {
        return false;
    };
    if parent == win {
        return false;
    }
    js_sys::Reflect::get(&parent, &"hassConnection".into())
        .map(|v| !v.is_undefined() && !v.is_null())
        .unwrap_or(false)
}

/// A fresh access token from the parent HA frontend (refreshed if it expired).
async fn token() -> Result<String, String> {
    let js = r#"
        const { auth } = await window.parent.hassConnection;
        if (auth.expired) await auth.refreshAccessToken();
        return auth.accessToken;
    "#;
    dioxus::document::eval(js)
        .join::<String>()
        .await
        .map_err(|e| format!("Could not get a Home Assistant login: {e:?}"))
}

pub enum Fetched {
    /// No project has been saved yet.
    Missing,
    /// Unchanged since the ETag passed in.
    NotModified,
    Project(Project, String),
}

/// Loads the saved project. With `etag`, returns `NotModified` if it hasn't changed.
pub async fn load(etag: Option<&str>) -> Result<Fetched, String> {
    let mut req = gloo_net::http::Request::get(API)
        .cache(web_sys::RequestCache::NoStore)
        .header("Authorization", &format!("Bearer {}", token().await?));
    if let Some(tag) = etag {
        req = req.header("If-None-Match", tag);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Could not reach Home Assistant: {e}"))?;
    match resp.status() {
        404 => return Ok(Fetched::Missing),
        304 => return Ok(Fetched::NotModified),
        s if !resp.ok() => return Err(format!("Loading from Home Assistant failed: HTTP {s}")),
        _ => {}
    }
    let tag = resp.headers().get("ETag").unwrap_or_default();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Could not read the project: {e}"))?;
    Ok(Fetched::Project(crate::io::project_from_json(&text)?, tag))
}

pub enum SaveError {
    /// Someone saved a different version since `etag` was loaded.
    Conflict,
    Other(String),
}

/// Saves `p`. With `etag`, the save is refused (`Conflict`) if the file changed since then.
/// Returns the new ETag.
pub async fn save(p: &Project, etag: Option<&str>) -> Result<String, SaveError> {
    let token = token().await.map_err(SaveError::Other)?;
    let mut req = gloo_net::http::Request::put(API)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json");
    if let Some(tag) = etag {
        req = req.header("If-Match", tag);
    }
    let resp = req
        .body(crate::io::project_to_json(p))
        .map_err(|e| SaveError::Other(e.to_string()))?
        .send()
        .await
        .map_err(|e| SaveError::Other(format!("Could not reach Home Assistant: {e}")))?;
    match resp.status() {
        409 => Err(SaveError::Conflict),
        s if !resp.ok() => {
            let msg = resp.text().await.unwrap_or_default();
            Err(SaveError::Other(format!("Saving failed: HTTP {s} {msg}")))
        }
        _ => Ok(resp.headers().get("ETag").unwrap_or_default()),
    }
}
