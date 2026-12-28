//! The sketch service (tools/lookup-worker): for a mouse FreeTheInput has
//! no drawing of, logs it for this user and tells its sketch (approved or a
//! draft to vote on), takes the user's answer, and finds photos to trace
//! (the UI traces them, ui/js/autodraw.js). Its address is built in
//! (FTI_LOOKUP_URL, a repo variable in CI); without one, none of this runs.
//! For a keyboard it doesn't know, the shape people with it picked.
//! Sent: the device's name, USB ID and what FreeTheInput can change on it,
//! the answer and reason, a sketch, a keyboard's shape, the random install ID, and a note when
//! none of the photos was good enough. Nothing else. Photos found and their
//! addresses are only passed to the UI, never saved (Brave's terms).

use std::time::Duration;

/// The service's address, if this build has one.
pub fn address() -> Option<&'static str> {
    option_env!("FTI_LOOKUP_URL")
        .map(|u| u.trim_end_matches('/'))
        .filter(|u| u.starts_with("https://") && u.len() > 8)
}

fn client() -> Result<reqwest::Client, String> {
    crate::images::tls_ready();
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("FreeTheInput/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

fn endpoint(path: &str, name: &str) -> Result<reqwest::Url, String> {
    let base = address().ok_or("No lookup service in this build.")?;
    let mut url = reqwest::Url::parse(&format!("{base}{path}")).map_err(|e| e.to_string())?;
    url.query_pairs_mut().append_pair("name", name);
    Ok(url)
}

/// A mouse's name, cut to a sensible length.
fn clean(name: &str) -> String {
    name.trim().chars().take(100).collect()
}

async fn get_json(url: reqwest::Url) -> Result<serde_json::Value, String> {
    let resp = client()?
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Couldn't reach the lookup service: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("The lookup service said {status}."));
    }
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

async fn post_json(path: &str, body: serde_json::Value) -> Result<serde_json::Value, String> {
    let base = address().ok_or("No lookup service in this build.")?;
    let resp = client()?
        .post(format!("{base}{path}"))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| format!("Couldn't reach the lookup service: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("The lookup service said {status}."));
    }
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Keeps a sketch from the service only if it's a plain, safe drawing.
fn safe_state(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(svg) = v.pointer("/sketch/svg").and_then(|s| s.as_str()) {
        if !crate::model::is_safe_drawing(svg) {
            v["sketch"]["svg"] = serde_json::Value::Null;
        }
    }
    v
}

/// What the UI sends about a device: logged for this user; the service
/// answers with its sketch (approved or a draft) and this user's answer.
#[derive(serde::Deserialize)]
pub struct DeviceInfo {
    pub install: String,
    pub name: String,
    pub usb: Option<String>,
    pub kind: String,
    pub dpi: bool,
    pub buttons: bool,
    pub macros: bool,
}

pub async fn device(d: DeviceInfo) -> Result<serde_json::Value, String> {
    let v = post_json(
        "/device",
        serde_json::json!({
            "install": d.install,
            "name": clean(&d.name),
            "usb": d.usb.unwrap_or_default(),
            "kind": d.kind,
            "can": { "dpi": d.dpi, "buttons": d.buttons, "macros": d.macros },
        }),
    )
    .await?;
    Ok(safe_state(v))
}

/// The user's answer to the prompt.
#[derive(serde::Deserialize)]
pub struct Answer {
    pub install: String,
    pub device: u64,
    /// "shown", "good", "wrong" or "not_now".
    pub answer: String,
    /// The sketch they were shown (none: one their own FreeTheInput made).
    pub sketch: Option<u64>,
    pub svg: Option<String>,
    pub reason: Option<String>,
}

pub async fn answer(a: Answer) -> Result<serde_json::Value, String> {
    if let Some(svg) = &a.svg {
        if !crate::model::is_safe_drawing(svg) {
            return Err("Not a drawing FreeTheInput made.".into());
        }
    }
    let v = post_json(
        "/answer",
        serde_json::json!({
            "install": a.install,
            "device": a.device,
            "answer": a.answer,
            "sketch": a.sketch,
            "svg": a.svg,
            "reason": a.reason,
        }),
    )
    .await?;
    Ok(safe_state(v))
}

/// The shape the user says their keyboard has: their vote for its layout.
pub async fn layout(install: &str, device: u64, shape: &str) -> Result<(), String> {
    post_json(
        "/layout",
        serde_json::json!({ "install": install, "device": device, "shape": shape }),
    )
    .await
    .map(|_| ())
}

/// Photos of this mouse to trace: for each, its addresses (Brave's copy
/// first, then the original), only https ones the downloader will take; and
/// the service's note when it has none ("no_good_photo", "limit_reached"...).
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Photos {
    pub photos: Vec<Vec<String>>,
    pub note: String,
}

pub async fn photos(name: &str) -> Result<Photos, String> {
    Ok(read_photos(
        &get_json(endpoint("/photos", &clean(name))?).await?,
    ))
}

fn read_photos(v: &serde_json::Value) -> Photos {
    let note = v.get("note").and_then(|n| n.as_str()).unwrap_or_default();
    let list = v
        .get("photos")
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    let photos = list
        .iter()
        .filter_map(|p| p.as_array())
        .map(|urls| {
            urls.iter()
                .filter_map(|u| u.as_str())
                .filter(|u| u.starts_with("https://") && crate::images::allowed(u))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|urls| !urls.is_empty())
        .take(12)
        .collect();
    Photos {
        photos,
        note: note.chars().take(40).collect(),
    }
}

/// Tells the service none of this mouse's photos was good enough to sketch,
/// so nobody's FreeTheInput searches for it again (our own note; nothing
/// from the search is sent back).
pub async fn note(install: &str, name: &str) -> Result<(), String> {
    post_json(
        "/note",
        serde_json::json!({ "install": install, "name": clean(name), "note": "no_good_photo" }),
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_sketches_from_the_service_are_dropped() {
        let v =
            safe_state(serde_json::json!({ "sketch": { "id": 1, "svg": "<svg><script/></svg>" } }));
        assert!(v["sketch"]["svg"].is_null());
        let good = r#"<svg viewBox="0 0 1 1"><g id="Device"><path id="body" d="M0 0Z"/></g></svg>"#;
        let v = safe_state(serde_json::json!({ "sketch": { "id": 1, "svg": good } }));
        assert_eq!(v["sketch"]["svg"], good);
        let v = safe_state(serde_json::json!({ "sketch": null }));
        assert!(v["sketch"].is_null());
    }

    #[test]
    fn photos_come_with_the_services_note() {
        let p = read_photos(&serde_json::json!({ "photos": [], "note": "no_good_photo" }));
        assert!(p.photos.is_empty());
        assert_eq!(p.note, "no_good_photo");
        let p = read_photos(&serde_json::json!({ "photos": [
            ["https://example.com/a.jpg", "http://example.com/a.jpg"],
            ["https://127.0.0.1/a.jpg"],
        ]}));
        assert_eq!(p.photos, [["https://example.com/a.jpg"]]);
        assert!(p.note.is_empty());
    }

    #[test]
    fn the_client_can_be_made() {
        // It once panicked: no encryption was set up for https.
        assert!(client().is_ok());
    }

    #[test]
    fn names_are_kept_short() {
        assert_eq!(clean("  Razer Viper  "), "Razer Viper");
        assert_eq!(clean(&"x".repeat(500)).len(), 100);
    }
}
