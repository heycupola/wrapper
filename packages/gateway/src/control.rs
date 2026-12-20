//! Section 12: the local control API. Bound to 127.0.0.1 only, bearer token
//! from `<state>/gateway.json` (0600) on every request, and browser-shaped
//! requests (an `Origin`, or a `Host` that is not loopback) are refused so a
//! web page cannot reach it, even through DNS rebinding.

use axum::Json;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::Instant;

use crate::api::{PairingStatus, Role};
use crate::gateway::{Failure, Shared};
use crate::util::{ct_eq, log, prefixed_id};

pub(crate) const MAX_BODY: usize = 4096;
pub(crate) const MAX_WAIT: Duration = Duration::from_secs(60);
pub(crate) const MAX_WAITERS: usize = 16;

pub(crate) struct Control {
    pub shared: Arc<Shared>,
    pub token: String,
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.0).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let body = json!({ "error": { "code": self.1, "message": self.2 } });
        (status, Json(body)).into_response()
    }
}

fn fail(status: u16, code: &'static str, message: &str) -> Failure {
    Failure(status, code, message.to_owned())
}

pub(crate) async fn handle(State(control): State<Arc<Control>>, req: Request) -> Response {
    match route(&control, req).await {
        Ok(value) => Json(value).into_response(),
        Err(failure) => {
            if failure.0 >= 500 {
                log!("control request failed: {}", failure.2);
            }
            failure.into_response()
        }
    }
}

fn check(control: &Control, headers: &HeaderMap) -> Result<(), Failure> {
    if headers.contains_key(header::ORIGIN) {
        return Err(fail(403, "forbidden", "browser requests are not accepted"));
    }
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let hostname = match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    if hostname != "127.0.0.1" && hostname != "localhost" {
        return Err(fail(403, "forbidden", "bad Host header"));
    }
    let presented = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !ct_eq(presented.as_bytes(), control.token.as_bytes()) {
        return Err(fail(401, "unauthorized", "missing or wrong control token"));
    }
    Ok(())
}

fn allow(method: &Method, allowed: &[Method]) -> Result<(), Failure> {
    if allowed.contains(method) {
        Ok(())
    } else {
        Err(Failure(
            405,
            "method_not_allowed",
            format!("{method} not allowed"),
        ))
    }
}

/// A JSON object body with only `allowed` keys. An empty body counts as `{}`.
async fn body(
    headers: &HeaderMap,
    body: Body,
    allowed: &[&str],
) -> Result<Map<String, Value>, Failure> {
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    if declared.is_some_and(|n| n > MAX_BODY) {
        return Err(fail(413, "payload_too_large", "body too large"));
    }
    let bytes = axum::body::to_bytes(body, MAX_BODY)
        .await
        .map_err(|_| fail(413, "payload_too_large", "body too large"))?;
    if bytes.is_empty() {
        return Ok(Map::new());
    }
    let json_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or_default().trim())
        .is_some_and(|v| v.eq_ignore_ascii_case("application/json"));
    if !json_type {
        return Err(fail(400, "bad_request", "expected application/json"));
    }
    let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&bytes) else {
        return Err(fail(400, "bad_request", "expected a JSON object"));
    };
    if let Some(key) = map.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(Failure(
            400,
            "bad_request",
            format!("unknown field `{key}`"),
        ));
    }
    Ok(map)
}

fn window_id(id: &str) -> bool {
    id.strip_prefix("pw_").is_some_and(|rest| {
        (1..=32).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

fn to_value<T: serde::Serialize>(value: T) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|e| Failure(500, "internal", e.to_string()))
}

async fn route(control: &Control, req: Request) -> Result<Value, Failure> {
    let (parts, raw_body) = req.into_parts();
    check(control, &parts.headers)?;
    let shared = &control.shared;
    let method = &parts.method;
    let not_found = || fail(404, "not_found", "no such endpoint");
    let path = parts
        .uri
        .path()
        .strip_prefix("/v1/")
        .ok_or_else(not_found)?;
    let segments: Vec<&str> = path.split('/').collect();
    match segments.as_slice() {
        ["status"] => {
            allow(method, &[Method::GET])?;
            to_value(shared.status())
        }
        ["pairing"] => {
            allow(method, &[Method::POST])?;
            let body = body(&parts.headers, raw_body, &["role"]).await?;
            let role = match body.get("role") {
                None => Role::Owner,
                Some(role) => serde_json::from_value(role.clone())
                    .map_err(|_| fail(400, "bad_request", "role must be owner or viewer"))?,
            };
            to_value(shared.open_pairing(role)?)
        }
        ["pairing", id] if window_id(id) => {
            allow(method, &[Method::GET, Method::DELETE])?;
            if method == Method::DELETE {
                if !shared.cancel_pairing(id) {
                    return Err(fail(
                        404,
                        "not_found",
                        "no open pairing window with that id",
                    ));
                }
                return Ok(json!({ "ok": true }));
            }
            let wait = parts.uri.query().and_then(|q| {
                q.split('&')
                    .find_map(|pair| pair.strip_prefix("wait="))
                    .map(str::to_owned)
            });
            let status = pairing_status(shared, id, wait.as_deref()).await?;
            Ok(json!({ "status": to_value(status)? }))
        }
        ["devices"] => {
            allow(method, &[Method::GET])?;
            Ok(json!({ "devices": to_value(shared.devices(false))? }))
        }
        ["devices", id] if prefixed_id(id, "dev_") => {
            allow(method, &[Method::PATCH, Method::DELETE])?;
            if method == Method::DELETE {
                shared.revoke_device(id)?;
            } else {
                let body = body(&parts.headers, raw_body, &["name"]).await?;
                let name = body
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| fail(400, "bad_request", "name is required"))?;
                shared.rename_device(id, name)?;
            }
            Ok(json!({ "ok": true }))
        }
        ["tunnel"] => {
            allow(method, &[Method::GET, Method::PUT])?;
            if method == Method::GET {
                return Ok(json!({ "tunnel": to_value(shared.tunnel_info())? }));
            }
            let body = body(&parts.headers, raw_body, &["enabled"]).await?;
            let enabled = body
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| fail(400, "bad_request", "enabled must be a boolean"))?;
            let info = shared.set_tunnel(enabled).await?;
            Ok(json!({ "tunnel": to_value(info)? }))
        }
        ["stop"] => {
            allow(method, &[Method::POST])?;
            body(&parts.headers, raw_body, &[]).await?;
            // The daemon answers this request before its listeners close.
            shared.request_stop();
            Ok(json!({ "ok": true }))
        }
        _ => Err(not_found()),
    }
}

struct Waiter<'a>(&'a Shared);

impl Drop for Waiter<'_> {
    fn drop(&mut self) {
        self.0.waiters.fetch_sub(1, Ordering::Relaxed);
    }
}

/// With `wait`, holds the request until the window leaves `open`, the wait
/// ends, or the gateway stops.
async fn pairing_status(
    shared: &Shared,
    id: &str,
    wait: Option<&str>,
) -> Result<PairingStatus, Failure> {
    let unknown = || fail(404, "not_found", "unknown pairing window");
    let status = shared.pairing_status(id).ok_or_else(unknown)?;
    let Some(wait) = wait else { return Ok(status) };
    if !matches!(status, PairingStatus::Open { .. }) {
        return Ok(status);
    }
    if wait.is_empty() || wait.len() > 6 || !wait.bytes().all(|b| b.is_ascii_digit()) {
        return Err(fail(400, "bad_request", "invalid wait"));
    }
    let wait = Duration::from_millis(wait.parse().unwrap_or(0)).min(MAX_WAIT);
    if shared.waiters.fetch_add(1, Ordering::Relaxed) >= MAX_WAITERS {
        shared.waiters.fetch_sub(1, Ordering::Relaxed);
        return Err(fail(429, "too_many_requests", "too many pending waits"));
    }
    let _waiter = Waiter(shared);
    let end = Instant::now() + wait;
    let mut changes = shared.pairing_changed.subscribe();
    let mut shutdown = shared.shutdown.subscribe();
    loop {
        let status = shared.pairing_status(id).ok_or_else(unknown)?;
        if !matches!(status, PairingStatus::Open { .. })
            || Instant::now() >= end
            || *shutdown.borrow_and_update()
        {
            return Ok(status);
        }
        let expiry = shared
            .pairing_deadline(id)
            .map_or(end, |d| Instant::from_std(d) + Duration::from_millis(10));
        tokio::select! {
            _ = changes.changed() => {}
            _ = shutdown.changed() => {}
            _ = tokio::time::sleep_until(end.min(expiry)) => {}
        }
    }
}
