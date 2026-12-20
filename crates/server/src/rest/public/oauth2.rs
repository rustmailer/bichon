//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

use bichon_core::oauth2::{flow::OAuth2Flow, pending::OAuth2PendingEntity};
use poem::{
    handler,
    web::{Query, Redirect},
    IntoResponse, Result,
};
use serde::{Deserialize, Serialize};
use tracing::error;

const DESKTOP_LOGO_B64: &str = include_str!("oauth2_logo.b64");

#[derive(Serialize, Deserialize, Debug)]
pub struct OAuth2CallbackParams {
    state: Option<String>,
    code: Option<String>,
}

fn escape_html(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&#39;".to_string(),
            other => other.to_string(),
        })
        .collect()
}

/// Landing page shown in the system browser after an OAuth callback in the
/// desktop build: the browser has no WebUI session token, so redirecting it to
/// the authenticated `/oauth2-result` page would just bounce to sign-in.
fn desktop_callback_page(success: bool, error_code: Option<&str>, message: Option<&str>) -> String {
    let (title, lead, detail, button) = if success {
        (
            "Authorization complete",
            "Your email account is now authorized.",
            "You can close this tab and return to Bichon Desktop.",
            "",
        )
    } else {
        (
            "Authorization failed",
            "The email account could not be authorized.",
            message.unwrap_or("Return to Bichon Desktop and start the authorization again."),
            "<div class=\"detail\"><strong>Required action:</strong> return to Bichon Desktop and try again.</div>",
        )
    };
    let accent = if success { "#16a34a" } else { "#dc2626" };
    let icon = if success { "&#10003;" } else { "!" };
    let code_line = error_code
        .map(|code| format!("<div class=\"code\">{}</div>", escape_html(code)))
        .unwrap_or_default();
    let detail_html = escape_html(detail);
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Bichon Desktop</title>
<style>
  :root {{ color-scheme: light dark; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center;
         font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
         background: #f4f6fb; color: #111827; padding: 32px; }}
  @media (prefers-color-scheme: dark) {{
    body {{ background: #0f172a; color: #f1f5f9; }}
    .card {{ background: #111c33 !important; border-color: #24324f !important; }}
    .lead {{ color: #94a3b8 !important; }}
    .detail, .code {{ background: #0b1528 !important; border-color: #2b3b5c !important; color: #cbd5e1 !important; }}
  }}
  .card {{ width: 100%; max-width: 520px; background: #ffffff; border: 1px solid #e5e7eb;
          border-radius: 16px; padding: 32px; text-align: center; box-shadow: 0 12px 32px rgba(15, 23, 42, .08); }}
  .logo {{ width: 72px; height: 72px; border-radius: 16px; display: block; margin: 0 auto 16px; }}
  .icon {{ width: 56px; height: 56px; margin: 0 auto 16px; border-radius: 50%; display: flex;
          align-items: center; justify-content: center; font-size: 28px; font-weight: 700;
          color: white; background: {accent}; }}
  h1 {{ margin: 0 0 8px; font-size: 22px; }}
  .lead {{ margin: 0 0 14px; color: #64748b; font-size: 14px; line-height: 1.5; }}
  .detail {{ margin-top: 12px; padding: 12px 14px; border-radius: 10px; border: 1px solid #e2e8f0;
            background: #f8fafc; color: #334155; font-size: 13px; line-height: 1.5; word-break: break-word; }}
  .code {{ margin-top: 10px; font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
          font-size: 11px; color: #64748b; }}
  button {{ margin-top: 20px; font: inherit; border-radius: 10px; padding: 10px 18px; cursor: pointer;
           background: #2563eb; color: white; border: none; font-weight: 600; }}
</style>
</head>
<body>
  <main class="card">
    <img class="logo" src="data:image/png;base64,{logo}" alt="Bichon Desktop">
    <div class="icon">{icon}</div>
    <h1>{title}</h1>
    <p class="lead">{lead}</p>
    <div class="detail">{detail_html}</div>
    {button}
    {code_line}
    <button type="button" onclick="window.close()">Close this tab</button>
  </main>
</body>
</html>"#,
        logo = DESKTOP_LOGO_B64
    )
}

/// Normal server builds redirect to `/oauth2-result` (consumed by the WebUI);
/// the desktop build returns a self-contained page instead.
fn finish(success: bool, error_code: Option<&str>, message: Option<&str>) -> poem::Response {
    if cfg!(feature = "desktop") {
        return poem::Response::builder()
            .content_type("text/html; charset=utf-8")
            .body(desktop_callback_page(success, error_code, message));
    }
    let location = if success {
        "/oauth2-result?success=true".to_string()
    } else {
        format!(
            "/oauth2-result?error={}&message={}",
            error_code.unwrap_or("unknown"),
            urlencoding::encode(message.unwrap_or(""))
        )
    };
    Redirect::temporary(location).into_response()
}

#[handler]
pub async fn oauth2_callback(
    Query(params): Query<OAuth2CallbackParams>,
) -> Result<impl IntoResponse> {
    let (state, code) = match (&params.state, &params.code) {
        (Some(state), Some(code)) => (state, code),
        (None, _) => {
            let message =
                "The state parameter is missing. Please initiate the OAuth2 process again.";
            return Ok(finish(false, Some("missing_state"), Some(message)));
        }
        (_, None) => {
            let message = "The authorization code is missing. Please try the OAuth2 login again.";
            return Ok(finish(false, Some("missing_code"), Some(message)));
        }
    };

    let pending = match OAuth2PendingEntity::get(state) {
        Ok(Some(pending)) => pending,
        _ => {
            let message =
                "The provided state is invalid or expired. Please start the OAuth2 process again.";
            return Ok(finish(false, Some("invalid_state"), Some(message)));
        }
    };

    let flow = OAuth2Flow::new(pending.oauth2_id);
    if let Err(e) = flow
        .fetch_save_access_token(pending.account_id, &pending.code_verifier, code)
        .await
    {
        error!("Failed to save access token: {:#?}", e);
        let message = format!(
            "Failed to retrieve or save the access token. Error details: {:#?}",
            e
        );
        return Ok(finish(false, Some("token_fetch_failed"), Some(&message)));
    }

    if let Err(e) = OAuth2PendingEntity::delete(state) {
        error!("Failed to delete pending OAuth2 entity: {}", e);
    }

    Ok(finish(true, None, None))
}
