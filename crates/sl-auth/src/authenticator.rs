//! `AuthenticatorResponse` and the server-list payloads: isolated parsers and models.
//!
//! Nothing here contacts the Central Server. The registration/heartbeat loop
//! (`ServerConsole.RefreshServerData` → `AuthenticatorQuery.SendData`) is deliberately not
//! run by this server (public listing needs Northwood's agreement, see PLAN.md §2); these
//! models exist so the response handling can be built and tested against recorded or mock
//! payloads first. See docs/central-server-gaps.md.

use serde::{Deserialize, Serialize};

/// `AuthenticatorResponse` (JSON field names as in the game; the C# uses camelCase here).
#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct AuthenticatorResponse {
    pub success: bool,
    pub verified: bool,
    pub error: Option<String>,
    /// A new verification token (`verkey.txt`); never logged.
    pub token: Option<String>,
    pub messages: Option<Vec<String>>,
    /// `Restart`, `RoundRestart`, `UpdateData`, `RefreshKey`, `GetContactAddress`.
    pub actions: Option<Vec<String>>,
    #[serde(rename = "authAccepted")]
    pub auth_accepted: Option<Vec<String>>,
    #[serde(rename = "authRejected")]
    pub auth_rejected: Option<Vec<AuthReject>>,
    #[serde(rename = "verificationChallenge")]
    pub verification_challenge: Option<String>,
    #[serde(rename = "verificationResponse")]
    pub verification_response: Option<String>,
}

impl std::fmt::Debug for AuthenticatorResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthenticatorResponse")
            .field("success", &self.success)
            .field("verified", &self.verified)
            .field("error", &self.error)
            .field("token", &self.token.as_ref().map(|_| "[redacted]"))
            .field("messages", &self.messages)
            .field("actions", &self.actions)
            .field("auth_accepted", &self.auth_accepted)
            .field("auth_rejected", &self.auth_rejected)
            .field(
                "verification_challenge",
                &self.verification_challenge.as_ref().map(|_| "[redacted]"),
            )
            .field(
                "verification_response",
                &self.verification_response.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}

/// `AuthenticatiorAuthReject` (the game's typo kept): a player whose token the Central
/// Server revoked.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct AuthReject {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Reason")]
    pub reason: Option<String>,
}

/// `AuthenticatorPlayerObject`: one newly authenticated player reported with the heartbeat.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct PlayerObject {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Ip")]
    pub ip: String,
    #[serde(rename = "RequestIp")]
    pub request_ip: String,
    #[serde(rename = "Asn")]
    pub asn: String,
    #[serde(rename = "AuthSerial")]
    pub auth_serial: String,
    #[serde(rename = "VacSession")]
    pub vac_session: Option<String>,
}

/// `AuthenticatorPlayerObjects`: the `newPlayers` payload.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct PlayerObjects {
    pub objects: Vec<PlayerObject>,
}

/// `PlayerListSerialized`: the `playersList` payload (user ids of everyone online).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct PlayersList {
    pub objects: Vec<String>,
}

/// `GlobalBanningResponse`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GlobalBanningResponse {
    pub success: bool,
    pub message: Option<String>,
}

/// What the game does with a response (`ProcessResponse`), as data so the loop can apply it
/// without owning any HTTP code. Secrets (the token) are carried but must never be logged.
#[derive(Clone, Default, PartialEq)]
pub struct ResponseEffects {
    pub verified: bool,
    /// A verification challenge/response pair to arm the preauth check with.
    pub verification: Option<(String, String)>,
    /// A new verification token arrived (store it; do not log it).
    pub new_token: bool,
    pub error: Option<String>,
    pub messages: Vec<String>,
    pub actions: Vec<String>,
    pub auth_accepted: Vec<String>,
    pub auth_rejected: Vec<AuthReject>,
}

impl std::fmt::Debug for ResponseEffects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResponseEffects")
            .field("verified", &self.verified)
            .field(
                "verification",
                &self.verification.as_ref().map(|_| "[redacted]"),
            )
            .field("new_token", &self.new_token)
            .field("error", &self.error)
            .field("messages", &self.messages)
            .field("actions", &self.actions)
            .field("auth_accepted", &self.auth_accepted)
            .field("auth_rejected", &self.auth_rejected)
            .finish()
    }
}

impl AuthenticatorResponse {
    /// `AuthenticatorQuery.ProcessResponse`: parses a JSON body into its effects. A body
    /// that is not JSON is the legacy protocol ([`parse_legacy_response`]).
    pub fn parse(body: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(body)
    }

    pub fn effects(&self) -> ResponseEffects {
        let verification = match (
            self.verification_challenge.as_deref(),
            self.verification_response.as_deref(),
        ) {
            (Some(c), Some(r)) if !c.is_empty() && !r.is_empty() => {
                Some((c.to_owned(), r.to_owned()))
            }
            _ => None,
        };
        // ProcessResponse records the challenge before returning on failure. All other
        // effects, including the verified result, are gated by success.
        if !self.success {
            return ResponseEffects {
                verification,
                error: Some(self.error.clone().unwrap_or_default()),
                ..ResponseEffects::default()
            };
        }
        ResponseEffects {
            verified: self.verified,
            verification,
            new_token: self.token.as_deref().is_some_and(|t| !t.is_empty()),
            error: None,
            messages: self.messages.clone().unwrap_or_default(),
            actions: self.actions.clone().unwrap_or_default(),
            auth_accepted: self.auth_accepted.clone().unwrap_or_default(),
            auth_rejected: self.auth_rejected.clone().unwrap_or_default(),
        }
    }
}

/// `ProcessLegacyResponse`: the pre-JSON protocol. `New code generated:` carries a new
/// verification token (a secret); `:Action:` lines request actions; `YES` means verified.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegacyResponse {
    pub verified: bool,
    pub new_token: bool,
    pub actions: Vec<String>,
    pub message: Option<String>,
    pub error: Option<String>,
}

pub fn parse_legacy_response(body: &str) -> LegacyResponse {
    let mut out = LegacyResponse::default();
    if body == "YES" {
        out.verified = true;
        return out;
    }
    if let Some(code) = body.strip_prefix("New code generated:") {
        out.new_token = true;
        out.verified = true;
        // The C# strips the colons out of the code; the value itself is a secret.
        let _ = code.replace(':', "");
        out.actions.push("UpdateData".to_owned());
        return out;
    }
    out.verified = true;
    for (marker, action) in [
        (":Restart:", "Restart"),
        (":RoundRestart:", "RoundRestart"),
        (":UpdateData:", "UpdateData"),
        (":RefreshKey:", "RefreshKey"),
    ] {
        if body.contains(marker) {
            out.actions.push(action.to_owned());
            return out;
        }
    }
    if let Some(rest) = body.split(":Message - ").nth(1) {
        let Some((message, _)) = rest.split_once(":::") else {
            out.verified = false;
            out.error = Some("malformed legacy message".to_owned());
            return out;
        };
        out.message = Some(message.to_owned());
        return out;
    }
    if body.contains(":GetContactAddress:") {
        out.actions.push("GetContactAddress".to_owned());
        return out;
    }
    if body.contains("Server is not verified.") {
        out.verified = false;
    } else if out.actions.is_empty() && out.message.is_none() {
        out.error = Some(body.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_response_effects() {
        let body = r#"{
            "success": true, "verified": true,
            "token": "secret-token",
            "messages": ["hello"],
            "actions": ["UpdateData", "RefreshKey"],
            "authAccepted": ["1@steam"],
            "authRejected": [{"Id": "2@steam", "Reason": "revoked"}],
            "verificationChallenge": "chal", "verificationResponse": "resp"
        }"#;
        let r = AuthenticatorResponse::parse(body).unwrap();
        let debug = format!("{r:?}");
        assert!(!debug.contains("secret-token"));
        assert!(!debug.contains("\"chal\""));
        assert!(!debug.contains("\"resp\""));
        let e = r.effects();
        assert!(!format!("{e:?}").contains("chal"));
        assert!(!format!("{e:?}").contains("resp"));
        assert!(e.verified);
        assert!(e.new_token);
        assert_eq!(e.verification, Some(("chal".into(), "resp".into())));
        assert_eq!(e.actions, ["UpdateData", "RefreshKey"]);
        assert_eq!(e.auth_accepted, ["1@steam"]);
        assert_eq!(e.auth_rejected[0].id, "2@steam");
        assert_eq!(e.auth_rejected[0].reason.as_deref(), Some("revoked"));
        assert!(e.error.is_none());
    }

    #[test]
    fn failure_and_partial_fields() {
        let r = AuthenticatorResponse::parse(
            r#"{"success": false, "verified": false, "error": "not verified"}"#,
        )
        .unwrap();
        let e = r.effects();
        assert!(!e.verified);
        assert!(!e.new_token);
        assert_eq!(e.error.as_deref(), Some("not verified"));
        // An empty challenge does not arm the verification check.
        let r = AuthenticatorResponse::parse(
            r#"{"success": true, "verificationChallenge": "", "verificationResponse": "x"}"#,
        )
        .unwrap();
        assert!(r.effects().verification.is_none());
        // An empty body object is all defaults, not an error.
        let r = AuthenticatorResponse::parse("{}").unwrap();
        assert_eq!(r, AuthenticatorResponse::default());
    }

    #[test]
    fn player_payloads_round_trip() {
        let players = PlayerObjects {
            objects: vec![PlayerObject {
                id: "76561198000000000@steam".into(),
                ip: "1.2.3.4".into(),
                request_ip: "1.2.3.4".into(),
                asn: "12345".into(),
                auth_serial: "serial".into(),
                vac_session: None,
            }],
        };
        let json = serde_json::to_string(&players).unwrap();
        assert!(json.contains("\"AuthSerial\":\"serial\""));
        assert_eq!(
            serde_json::from_str::<PlayerObjects>(&json).unwrap(),
            players
        );
        let list = PlayersList {
            objects: vec!["1@steam".into(), "2@discord".into()],
        };
        let json = serde_json::to_string(&list).unwrap();
        assert_eq!(serde_json::from_str::<PlayersList>(&json).unwrap(), list);
    }

    #[test]
    fn legacy_protocol() {
        assert!(parse_legacy_response("YES").verified);
        let code = parse_legacy_response("New code generated:abc:def:");
        assert!(code.new_token && code.verified);
        assert_eq!(code.actions, ["UpdateData"]);
        let actions = parse_legacy_response(":Restart::RoundRestart:");
        assert_eq!(actions.actions, ["Restart"]);
        let message = parse_legacy_response("x:Message - hello there:::y");
        assert_eq!(message.message.as_deref(), Some("hello there"));
        assert!(!parse_legacy_response("Server is not verified.").verified);
        assert!(parse_legacy_response("weird body").error.is_some());
    }

    #[test]
    fn global_banning_response() {
        let r: GlobalBanningResponse =
            serde_json::from_str(r#"{"Success": true, "Message": null}"#).unwrap();
        assert!(r.success);
        let r: GlobalBanningResponse =
            serde_json::from_str(r#"{"Success": false, "Message": "no access"}"#).unwrap();
        assert_eq!(r.message.as_deref(), Some("no access"));
    }
}
