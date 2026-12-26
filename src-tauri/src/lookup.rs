//! The lookup service (tools/lookup-worker): for a mouse FreeTheInput has no
//! drawing of, a drawing another FreeTheInput already made, or photos of it
//! to trace (the UI traces them, ui/js/autodraw.js); and sharing a drawing
//! made, or reporting a wrong one. Its address is built in
//! (FTI_LOOKUP_URL, a repo variable in CI); without one, none of this runs.
//! Only the mouse's name, a drawing and a photo's address are sent.

use std::time::Duration;

/// The service's address, if this build has one.
pub fn address() -> Option<&'static str> {
    option_env!("FTI_LOOKUP_URL")
        .map(|u| u.trim_end_matches('/'))
        .filter(|u| u.starts_with("https://") && u.len() > 8)
}

fn client() -> Result<reqwest::Client, String> {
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
    let text = resp.text().await.map_err(|e| e.to_string())?;
    Ok(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
}

/// A drawing someone's FreeTheInput already made of this mouse, if it's a
/// plain, safe drawing.
pub async fn outline(name: &str) -> Result<Option<String>, String> {
    let v = get_json(endpoint("/outline", &clean(name))?).await?;
    Ok(v.get("svg")
        .and_then(|s| s.as_str())
        .filter(|s| crate::model::is_safe_drawing(s))
        .map(str::to_string))
}

/// Photos of this mouse to trace: for each, its addresses (Brave's copy
/// first, then the original), only https ones the downloader will take.
pub async fn photos(name: &str) -> Result<Vec<Vec<String>>, String> {
    let v = get_json(endpoint("/photos", &clean(name))?).await?;
    let list = v
        .get("photos")
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(list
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
        .collect())
}

/// Shares a drawing FreeTheInput made, so the next person with this mouse
/// gets it straight away.
pub async fn share(name: &str, svg: &str, photo: &str) -> Result<(), String> {
    if !crate::model::is_safe_drawing(svg) {
        return Err("Not a drawing FreeTheInput made.".into());
    }
    post_json(
        "/outline",
        serde_json::json!({ "name": clean(name), "svg": svg, "photo": photo }),
    )
    .await?;
    Ok(())
}

/// "This isn't my mouse": the photo it came from won't be offered again.
pub async fn report(name: &str, photo: &str) -> Result<(), String> {
    post_json(
        "/report",
        serde_json::json!({ "name": clean(name), "photo": photo }),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_kept_short() {
        assert_eq!(clean("  Razer Viper  "), "Razer Viper");
        assert_eq!(clean(&"x".repeat(500)).len(), 100);
    }
}
