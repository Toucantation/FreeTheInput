//! Photos dragged in from a browser for "Make a drawing of your mouse": the
//! browser hands over the image's address, and this downloads it. Only
//! addresses on the internet (not this computer or the local network), only
//! image files, at most MAX_BYTES.

use std::net::IpAddr;
use std::time::Duration;

/// Biggest photo downloaded.
pub const MAX_BYTES: usize = 20 * 1024 * 1024;

/// Whether an address may be downloaded: http(s), with a host that isn't
/// this computer or the local network.
pub fn allowed(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() {
        return false;
    }
    let Some(host) = u.host_str() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        return public(ip);
    }
    let d = host.trim_end_matches('.').to_ascii_lowercase();
    d.contains('.')
        && !d.ends_with(".local")
        && !d.ends_with(".localhost")
        && !d.ends_with(".internal")
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.octets()[0] == 100 && v.octets()[1] & 0xc0 == 64)
        }
        IpAddr::V6(v) => {
            !(v.is_loopback()
                || v.is_unspecified()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

/// Whether bytes start like a photo the window can show (PNG, JPEG, WebP,
/// GIF, BMP or AVIF).
pub fn is_image(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG\r\n\x1a\n")
        || b.starts_with(&[0xff, 0xd8, 0xff])
        || (b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP")
        || b.starts_with(b"GIF8")
        || b.starts_with(b"BM")
        || (b.len() > 12 && &b[4..8] == b"ftyp" && (&b[8..12] == b"avif" || &b[8..12] == b"avis"))
}

/// Sets up the encryption for https, once. Without it, making any reqwest
/// client panics, and the window would wait for its answer for ever. Call it
/// before `reqwest::Client::builder()`.
pub fn tls_ready() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // ring, as the updater uses: aws-lc would add a C library to build.
        // An error only means it's already set up (the updater does it too).
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Downloads a photo.
pub async fn fetch(url: &str) -> Result<Vec<u8>, String> {
    if !allowed(url) {
        return Err("That address can't be used: drag the picture itself from a web page.".into());
    }
    tls_ready();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("FreeTheInput/", env!("CARGO_PKG_VERSION")))
        // Redirects are checked like the first address.
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() > 5 || !allowed(a.url().as_str()) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Couldn't download the picture: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Couldn't download the picture (the site said {}).",
            resp.status()
        ));
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Couldn't download the picture: {e}"))?
    {
        if out.len() + chunk.len() > MAX_BYTES {
            return Err("That picture is too big (over 20 MB).".into());
        }
        out.extend_from_slice(&chunk);
    }
    if !is_image(&out) {
        return Err("That isn't a picture FreeTheInput can read. Try another, or save it and choose the file.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_internet_addresses() {
        assert!(allowed("https://example.com/mouse.png"));
        assert!(allowed("http://203.0.113.9/a.jpg"));
        for bad in [
            "file:///C:/Windows/win.ini",
            "http://localhost/a.png",
            "http://127.0.0.1/a.png",
            "http://192.168.1.1/a.png",
            "http://10.0.0.2/a.png",
            "http://169.254.169.254/latest",
            "http://[::1]/a.png",
            "http://router/a.png",
            "http://printer.local/a.png",
            "https://user:pw@example.com/a.png",
            "javascript:alert(1)",
            "not a url",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn downloads_fail_without_a_panic() {
        // An address that can't exist: an error, not a panic (making the
        // client once panicked, with no encryption set up).
        let r = tauri::async_runtime::block_on(fetch("https://nothing.invalid/a.png"));
        assert!(r.is_err());
    }

    #[test]
    fn knows_a_picture() {
        assert!(is_image(b"\x89PNG\r\n\x1a\n...."));
        assert!(is_image(&[0xff, 0xd8, 0xff, 0xe0]));
        assert!(is_image(b"RIFF....WEBPVP8 "));
        assert!(!is_image(b"<svg xmlns="));
        assert!(!is_image(b"<!DOCTYPE html>"));
    }
}
