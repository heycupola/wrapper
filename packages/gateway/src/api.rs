//! Reply bodies of the local control API (GATEWAY.md section 12). The server
//! serializes these; the CLI may deserialize them. Times are ISO 8601 strings.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Viewer,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Viewer => "viewer",
        }
    }
}

/// `GET /v1/status`. Holds no secrets: no tokens, hashes, keys or codes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayStatus {
    pub pid: u32,
    pub version: String,
    pub gateway_id: String,
    pub name: String,
    /// Static X25519 public key, base64url (the pairing URI `k`).
    pub public_key: String,
    pub port: u16,
    pub bind: String,
    pub started_at: String,
    pub addresses: Vec<String>,
    pub tunnel: TunnelInfo,
    pub pairing: PairingInfo,
    /// Devices with at least one open channel.
    pub devices: Vec<DeviceInfo>,
    /// Shared sessions only.
    pub sessions: Vec<SessionInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TunnelStatus {
    Off,
    Starting,
    Running,
    Restarting,
    Error,
}

/// `{ "tunnel": TunnelInfo }` from `GET`/`PUT /v1/tunnel`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunnelInfo {
    pub status: TunnelStatus,
    /// `wss://…`, only once the URL has been checked to reach this gateway.
    pub url: Option<String>,
    /// Last failure, including a missing helper.
    pub error: Option<String>,
    /// A tunnel helper is supervised (it may still be starting or restarting).
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
}

/// One paired device. Never carries its token hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub role: Role,
    pub created_at: String,
    pub last_seen_at: Option<String>,
    /// Open authenticated channels.
    pub channels: usize,
    /// The device asked for notifications (section 4.5).
    #[serde(default)]
    pub push: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub created_at: String,
    pub guest_input: bool,
    /// Device channels attached to it.
    pub channels: usize,
}

/// `POST /v1/pairing`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingTicket {
    pub window_id: String,
    pub role: Role,
    /// 8 characters; show `formatted_code` to people.
    pub code: String,
    pub formatted_code: String,
    pub uri: String,
    pub expires_at: String,
    pub addresses: Vec<String>,
}

/// `{ "status": PairingStatus }` from `GET /v1/pairing/<windowId>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum PairingStatus {
    Open {
        #[serde(rename = "expiresAt")]
        expires_at: String,
    },
    Paired {
        #[serde(rename = "deviceId")]
        device_id: String,
    },
    Expired,
    Cancelled,
    /// Closed after too many wrong codes.
    Invalidated,
}

/// Every non-2xx reply is `{ "error": ControlError }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlError {
    pub code: String,
    pub message: String,
}
