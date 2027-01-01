//! Muse Launcher login kernel.
//!
//! Ported behaviour from `seekstars306/muse-launcher`:
//!   * every Muse account signs in inside its own isolated WebView profile at `https://muse.ai/`;
//!   * the WebView identifies itself with a regular browser User-Agent (no `; wv`, no
//!     `Version/4.0` WebView markers) so muse.ai serves the normal web login instead of
//!     redirecting to the app store;
//!   * a Muse account counts as signed in only when its isolated cookie jar carries a
//!     non-empty `hatch_sess` session cookie — Cloudflare / analytics cookies never count.
//!
//! The helpers here are shared by desktop (WebView2 / WKWebView / WebKitGTK) and mobile
//! (Android System WebView / WKWebView) builds so all four clients keep the same behaviour.

use serde::{Deserialize, Serialize};

/// Entry page opened for a Muse sign-in (same start URL as muse-launcher's `START_URL`).
pub const MUSE_LAUNCHER_ENTRY_URL: &str = "https://muse.ai/";

/// Session cookie that marks a real Muse login (muse-launcher's `AUTH_COOKIE_MARKER`).
pub const MUSE_LAUNCHER_AUTH_COOKIE: &str = "hatch_sess";

/// Clean desktop Chrome User-Agent (Windows / Linux WebView2 / WebKitGTK).
pub const MUSE_LAUNCHER_DESKTOP_UA: &str =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

/// Clean macOS Safari User-Agent (matches the rest of the desktop shell).
pub const MUSE_LAUNCHER_MACOS_UA: &str =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

/// Clean Android Chrome User-Agent: no `; wv` and no `Version/4.0` markers.
pub const MUSE_LAUNCHER_ANDROID_UA: &str =
  "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Mobile Safari/537.36";

/// Clean iOS Safari User-Agent.
pub const MUSE_LAUNCHER_IOS_UA: &str =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";

/// Browser User-Agent used for Muse Launcher sign-in WebViews, or `None` for other providers.
///
/// Only Muse is touched; every other provider keeps its existing User-Agent.
pub fn launcher_user_agent(provider_id: &str) -> Option<&'static str> {
  if provider_id != "muse" {
    return None;
  }
  #[cfg(target_os = "macos")]
  {
    Some(MUSE_LAUNCHER_MACOS_UA)
  }
  #[cfg(target_os = "android")]
  {
    Some(MUSE_LAUNCHER_ANDROID_UA)
  }
  #[cfg(target_os = "ios")]
  {
    Some(MUSE_LAUNCHER_IOS_UA)
  }
  #[cfg(any(windows, target_os = "linux"))]
  {
    Some(MUSE_LAUNCHER_DESKTOP_UA)
  }
  #[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
  )))]
  {
    Some(MUSE_LAUNCHER_DESKTOP_UA)
  }
}

/// Clean a raw WebView User-Agent the same way muse-launcher does on Android:
/// drop the `; wv` WebView token and the `Version/x.y` token.
pub fn sanitize_webview_user_agent(raw: &str) -> String {
  let cleaned = raw
    .replace("; wv)", ")")
    .replace("; wv;", ";");
  let mut out = String::with_capacity(cleaned.len());
  for token in cleaned.split_whitespace() {
    if token.starts_with("Version/") {
      continue;
    }
    if !out.is_empty() {
      out.push(' ');
    }
    out.push_str(token);
  }
  out
}

/// True when a cookie header (in `name=value; name2=value2` form) carries a live
/// `hatch_sess` session cookie. Empty, deleted or attribute-only values do not count.
pub fn cookie_header_has_launcher_session(header: &str) -> bool {
  let trimmed = header.trim();
  if trimmed.is_empty() {
    return false;
  }
  for segment in trimmed.split(';') {
    let Some((name, value)) = segment.trim().split_once('=') else {
      continue;
    };
    if !name.trim().eq_ignore_ascii_case(MUSE_LAUNCHER_AUTH_COOKIE) {
      continue;
    }
    let value = value.trim().trim_matches('"');
    if !value.is_empty() && !value.eq_ignore_ascii_case("deleted") {
      return true;
    }
  }
  false
}

/// Static description of the login kernel, surfaced to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuseLauncherInfo {
  pub entry_url: String,
  pub auth_cookie: String,
  pub user_agent: String,
  pub ads_disabled: bool,
}

pub fn launcher_info() -> MuseLauncherInfo {
  MuseLauncherInfo {
    entry_url: MUSE_LAUNCHER_ENTRY_URL.to_string(),
    auth_cookie: MUSE_LAUNCHER_AUTH_COOKIE.to_string(),
    user_agent: launcher_user_agent("muse")
      .unwrap_or(MUSE_LAUNCHER_DESKTOP_UA)
      .to_string(),
    ads_disabled: crate::welfare::ADS_DISABLED,
  }
}

/// Result of a native `hatch_sess` probe against a Muse account's isolated cookie jar.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuseLauncherCheck {
  /// `hatch_sess` cookie is present in the account's isolated Muse cookie jar.
  pub authenticated: bool,
  /// Stored account auth state after the probe: `authenticated` | `logged_out` | `unknown`.
  pub account_state: String,
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hatch_sess_is_required_for_a_session() {
    assert!(cookie_header_has_launcher_session("hatch_sess=abc123"));
    assert!(cookie_header_has_launcher_session("pref=dark; hatch_sess=abc==; other=1"));
    assert!(!cookie_header_has_launcher_session("__cf_bm=xyz; _ga=GA1.2"));
    assert!(!cookie_header_has_launcher_session("hatch_sess="));
    assert!(!cookie_header_has_launcher_session("hatch_sess=deleted"));
    assert!(!cookie_header_has_launcher_session(""));
  }

  #[test]
  fn launcher_user_agent_only_applies_to_muse() {
    assert!(launcher_user_agent("muse").is_some());
    assert!(launcher_user_agent("hark").is_none());
    assert!(launcher_user_agent("cue").is_none());
  }

  #[test]
  fn webview_markers_are_removed() {
    let raw = "Mozilla/5.0 (Linux; Android 14; Pixel 8; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/136.0.0.0 Mobile Safari/537.36";
    let clean = sanitize_webview_user_agent(raw);
    assert!(!clean.contains("; wv"));
    assert!(!clean.contains("Version/"));
    assert!(clean.contains("Chrome/136.0.0.0"));
  }
}
