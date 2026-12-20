//! Desktop-edition licence endpoints (only compiled/mounted in the desktop
//! build via the `desktop` Cargo feature).
use bichon_core::ext::desktop_license;
use poem::web::Json;
use poem::{handler, IntoResponse, Response};
use serde::Deserialize;

#[handler]
pub async fn get_desktop_license() -> Response {
    match desktop_license::get_info() {
        Some(info) => Response::builder()
            .status(http::StatusCode::OK)
            .content_type("application/json")
            .body(serde_json::to_string(&info).unwrap_or_default())
            .into_response(),
        None => Response::builder()
            .status(http::StatusCode::NOT_FOUND)
            .content_type("application/json")
            .body(r#"{"message":"desktop licence state is not available"}"#)
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct ActivateDesktopLicenseRequest {
    pub license: String,
}

#[handler]
pub async fn activate_desktop_license(payload: Json<ActivateDesktopLicenseRequest>) -> Response {
    match desktop_license::activate(&payload.0.license) {
        Ok(info) => Response::builder()
            .status(http::StatusCode::OK)
            .content_type("application/json")
            .body(serde_json::to_string(&info).unwrap_or_default())
            .into_response(),
        Err(message) => Response::builder()
            .status(http::StatusCode::BAD_REQUEST)
            .content_type("application/json")
            .body(
                serde_json::json!({ "message": message }).to_string(),
            )
            .into_response(),
    }
}
