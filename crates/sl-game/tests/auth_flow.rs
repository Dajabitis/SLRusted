//! Authentication through Mirror with a stand-in Central Server key: the server's request, the
//! client's response, the encrypted greeting, and the failure paths. Needs the extracted data
//! for the player prefab (skipped when absent).

use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use chrono::{Duration, Utc};
use mirror_proto::{
    Message, NetworkReader, NetworkWriter, RemoteCall, function_hash, message_id, pack, unbatch,
    unpack,
};
use sha2::{Digest, Sha512};
use sl_auth::auth::AuthResponse;
use sl_auth::channel::{Channel, EncryptedChannel, SecurityLevel, decode_outside};
use sl_auth::token::SignedToken;
use sl_crypto::{EcdhKeys, SigningKey};
use sl_game::auth::{
    AUTHENTICATION_RESPONSE, AuthSettings, Authentication, ConnectionInfo, ENCRYPTED_MESSAGE,
    Joined, PasswordOutcome,
};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const USER: &str = "76561198000000000@steam";
const REQUEST: &str = "System.Void CentralAuth.PlayerAuthenticationManager::RpcRequestAuthentication(System.String,System.String)";

struct Game {
    schema: Arc<sl_proto::Schema>,
    templates: sl_proto::Templates,
    server: MirrorServer,
    world: World,
    players: Players,
    auth: Authentication,
    central: SigningKey,
    now: f64,
}

fn game() -> Option<Game> {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let (schema, identities) = (
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
    );
    if !schema.exists() || !identities.exists() {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "auth_flow needs schema and identities under {}",
            root.display()
        );
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let central = SigningKey::generate();
    let mut g = Game {
        schema,
        templates,
        server: MirrorServer::new(ServerConfig::default()),
        world: World::new(),
        players: Players::new(factory, "salt".into()),
        auth: Authentication::new(AuthSettings::default(), Some(central.public_key())),
        central,
        now: 0.0,
    };
    g.players
        .spawn_host(&mut g.world, &mut g.server, 0.0)
        .unwrap();
    g.server.on_connected(1, 0.0);
    g.players
        .on_add_player(&mut g.world, &mut g.server, 1, 0.0)
        .unwrap()
        .unwrap();
    let info = ConnectionInfo {
        address: "203.0.113.5".into(),
        preauth_user_id: Some(USER.into()),
        fast_reload: false,
    };
    g.auth.on_player_added(1, info);
    Some(g)
}

impl Game {
    fn refresh_badge(&mut self, staff_access: bool) -> (String, String, u64) {
        self.with_admin(staff_access, &Default::default(), |ctx, templates| {
            let permissions = ctx.permissions(&sl_game::admin::Sender::Player(1));
            let handle = ctx.players.get(1).unwrap();
            let object = ctx.world.get(handle.net_id).unwrap();
            let component =
                usize::from(ctx.players.factory.component_index("ServerRoles").unwrap());
            let template = &templates.prefabs[&object.asset_id].behaviours[component];
            let read = |key| {
                let index = template.sync_var_index(key).unwrap();
                NetworkReader::new(object.components[component].state().sync_vars.get(index))
                    .read_string()
                    .unwrap()
                    .unwrap_or_default()
            };
            (
                read("GlobalBadge"),
                read("GlobalBadgeSignature"),
                permissions,
            )
        })
    }

    fn with_admin<T>(
        &mut self,
        staff_access: bool,
        info: &sl_game::admin::ServerInfo,
        run: impl FnOnce(&mut sl_game::admin::Ctx, &sl_proto::Templates) -> T,
    ) -> T {
        use sl_game::admin::{Ctx, HandlerKind, roles};
        let permissions = sl_admin::PermissionsHandler::from_text(if staff_access {
            "enable_staff_access: true\n"
        } else {
            "enable_staff_access: false\n"
        });
        let mut data = sl_admin::AdminData::in_memory();
        data.permissions = permissions;
        let mut roles = roles::ServerRoles::default();
        roles.on_player_added(1);
        let mut session = sl_game::session::Session::new(
            Default::default(),
            self.schema.clone(),
            sl_game::spawnpoints::RoleSpawnpoints::new(
                &[],
                &Default::default(),
                &mut rand::thread_rng(),
            ),
            Default::default(),
            None,
            20,
        );
        session.on_player_added(1);
        let mut ctx = Ctx {
            handlers: &Default::default(),
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info,
            session: &mut session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut sl_game::doors::Doors::new(self.schema.clone()),
            auth: &mut self.auth,
            roles: &mut roles,
            data: &mut data,
            join_order: &[1],
            schema: &self.schema,
            now: self.now,
            utc: Utc::now(),
            requests: &mut Default::default(),
            query: None,
        };
        roles::refresh_permissions(&mut ctx, 1, false);
        run(&mut ctx, &self.templates)
    }

    fn badge(&self, edit: impl FnOnce(&mut serde_json::Value)) -> SignedToken {
        let now = Utc::now();
        let hash: String = Sha512::digest(USER.as_bytes())
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        let nickname = sl_game::nickname::update_nickname(Some("Paw <mii>")).synced();
        let mut token = serde_json::json!({
            "BadgeText": "Local fixture", "BadgeColor": "default", "BadgeType": 1,
            "RemoteAdmin": true, "RaPermissions": sl_admin::permissions::perm::FACILITY_MANAGEMENT,
            "UserId": hash, "Nickname": B64.encode(nickname), "Serial": "SERIAL-1",
            "IssuanceTime": (now - Duration::minutes(1)).to_rfc3339(),
            "ExpirationTime": (now + Duration::minutes(10)).to_rfc3339(),
            "Usage": "Badge request", "TokenVersion": 2,
        });
        edit(&mut token);
        let token = B64.encode(token.to_string());
        let signature = B64.encode(self.central.sign(&token));
        SignedToken { token, signature }
    }

    fn fixed_update(&mut self) {
        self.now += 0.02;
        self.auth
            .fixed_update(&self.players, &self.world, &mut self.server, self.now);
    }

    /// Every message sent so far.
    fn sent(&mut self) -> Vec<Vec<u8>> {
        self.now += 0.02;
        self.server.broadcast(self.now, |_| vec![]);
        let mut out = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            out.extend(unbatch(&t.data).unwrap().1.into_iter().map(<[u8]>::to_vec));
        }
        out
    }

    fn respond(&mut self, response: &AuthResponse) -> Option<Joined> {
        let mut w = NetworkWriter::new();
        response.encode(&mut w);
        let (id, payload) = (message_id(AUTHENTICATION_RESPONSE), w.into_bytes());
        self.auth.on_message(
            &mut self.players,
            &mut self.world,
            &mut self.server,
            1,
            id,
            &payload,
            self.now,
            Utc::now(),
            &|_| false,
        )
    }

    /// `RpcRequestAuthentication`'s challenge and server ECDH key.
    fn request(&mut self) -> (String, String) {
        self.fixed_update();
        let call = rpc(&self.sent(), REQUEST).expect("RpcRequestAuthentication");
        assert_eq!(call.net_id, self.players.get(1).unwrap().net_id);
        let mut r = NetworkReader::new(&call.payload);
        (
            r.read_string().unwrap().unwrap(),
            r.read_string().unwrap().unwrap(),
        )
    }

    /// The client's answer: a token for the challenge and its signed ECDH key.
    fn answer(
        &self,
        challenge: &str,
        client_key: &SigningKey,
        client_ecdh: &EcdhKeys,
    ) -> AuthResponse {
        self.answer_with(challenge, client_key, client_ecdh, false)
    }

    fn answer_with(
        &self,
        challenge: &str,
        client_key: &SigningKey,
        client_ecdh: &EcdhKeys,
        bypass_bans: bool,
    ) -> AuthResponse {
        let mut response = AuthResponse {
            signed_auth_token: None,
            signed_badge_token: None,
            public_key_pem: client_key.public_key_pem(),
            ecdh_public_key: Some(client_ecdh.public_key_pem()),
            ecdh_public_key_signature: Some(client_key.sign(&client_ecdh.public_key_pem())),
            do_not_track: false,
            hide_badge: false,
        };
        let now = Utc::now();
        let token = serde_json::json!({
            "RequestIp": "203.0.113.5", "Asn": 64500, "GlobalBan": "NO", "VacSession": null,
            "DoNotTrack": false, "SkipIpCheck": false, "BypassBans": bypass_bans, "BypassGeoRestrictions": false,
            "BypassWhitelists": false, "GlobalBadge": false, "PrivateBetaOwnership": false, "SyncHashed": false,
            "PublicKey": response.public_key_hash(), "Challenge": challenge,
            "PlayerId": self.players.get(1).unwrap().player_id, "GameVersion": "15.0.0", "UserId": USER,
            "Nickname": B64.encode("Paw <mii>"), "IssuanceTime": (now - Duration::minutes(1)).to_rfc3339(),
            "ExpirationTime": (now + Duration::minutes(10)).to_rfc3339(), "Usage": "Authentication",
            "IssuedBy": "test-central", "Serial": "SERIAL-1", "TestSignature": false, "TokenVersion": 2,
        });
        let token = B64.encode(token.to_string());
        let signature = B64.encode(self.central.sign(&token));
        response.signed_auth_token = Some(SignedToken { token, signature });
        response
    }
}

#[test]
fn global_ban_kick_requires_a_signed_staff_claim_and_the_separate_ip_setting() {
    use sl_game::admin::{BanSettings, Sender, ServerInfo, process_query};
    for (staff, gban_ban_ip, ip_banning) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
        (true, true, true),
    ] {
        let Some(mut g) = game() else { return };
        g.auth.on_player_added(
            1,
            ConnectionInfo {
                address: "127.0.0.1".to_owned(),
                preauth_user_id: Some(USER.to_owned()),
                fast_reload: false,
            },
        );
        let (challenge, _) = g.request();
        let mut response = g.answer(&challenge, &SigningKey::generate(), &EcdhKeys::generate());
        response.signed_badge_token = Some(g.badge(|claims| {
            claims["GlobalBanning"] = serde_json::json!(staff);
        }));
        assert!(g.respond(&response).is_some());
        let info = ServerInfo {
            bans: BanSettings {
                gban_ban_ip,
                ip_banning,
                ..Default::default()
            },
            ..Default::default()
        };
        let reason = "local proof of global moderation";
        g.with_admin(true, &info, |ctx, _| {
            let target = ctx.player_id(1).unwrap();
            process_query(
                ctx,
                &Sender::Player(1),
                &format!("gban-kick {target} {}", B64.encode(reason)),
            );
            let (_, ban) = ctx
                .data
                .bans
                .query_ban(None, Some("127.0.0.1"), Utc::now())
                .unwrap();
            assert_eq!(ban.is_some(), staff && gban_ban_ip && ip_banning);
        });
        if staff {
            for _ in 0..150 {
                g.fixed_update();
            }
            assert_eq!(
                g.server.poll_disconnect(),
                Some((1, Some(kicked_payload(reason))))
            );
        } else {
            assert_eq!(g.server.poll_disconnect(), None);
        }
    }
}

/// Joins player 1 with a signed badge.
fn join(bypass_bans: bool, claims: impl FnOnce(&mut serde_json::Value)) -> Option<Game> {
    let mut g = game()?;
    let (challenge, _) = g.request();
    let (key, ecdh) = (SigningKey::generate(), EcdhKeys::generate());
    let mut response = g.answer_with(&challenge, &key, &ecdh, bypass_bans);
    response.signed_badge_token = Some(g.badge(claims));
    assert!(g.respond(&response).is_some());
    Some(g)
}

#[test]
fn accounts_that_bypass_bans_are_kicked_at_most() {
    use sl_game::admin::{Sender, detector, process_query};
    for (bypass, verified) in [(false, true), (true, false), (true, true)] {
        let Some(mut g) = join(bypass, |_| {}) else {
            return;
        };
        g.auth.settings.verified = verified;
        g.with_admin(false, &Default::default(), |ctx, _| {
            let target = ctx.player_id(1).unwrap();
            process_query(ctx, &Sender::Console, &format!("ban {target}. 1h fixture"));
            let banned = |ctx: &mut sl_game::admin::Ctx| {
                let bans = &mut ctx.data.bans;
                let (user, ip) = bans
                    .query_ban(Some(USER), Some("203.0.113.5"), Utc::now())
                    .unwrap();
                (user.is_some(), ip.is_some())
            };
            assert_eq!(banned(ctx), (!bypass, !bypass), "{bypass} {verified}");

            // The teamkill detector bans someone who already left.
            detector::execute(
                ctx,
                &sl_game::friendly_fire::Trigger {
                    conn: None,
                    detector: "fixture",
                    nickname: "Paw".to_owned(),
                    role: 1,
                    user_id: Some(USER.to_owned()),
                    ip: Some("203.0.113.5".to_owned()),
                    action: sl_game::friendly_fire::Action::Ban,
                    ban_time: 60,
                    ban_reason: "fixture".to_owned(),
                    kill_reason: String::new(),
                    admin_message: None,
                    broadcast: None,
                    webhook: false,
                },
            );
            assert_eq!(banned(ctx), (!bypass, !bypass), "detector");
        });
        for _ in 0..150 {
            g.fixed_update();
        }
        let message = match (bypass, verified) {
            (false, _) => Some("You have been banned. Reason: fixture"),
            (true, true) => Some("You have been kicked. Reason: fixture"),
            (true, false) => None,
        };
        let expected = message.map(|text| (1, Some(kicked_payload(text))));
        assert_eq!(g.server.poll_disconnect(), expected);
    }
}

#[test]
fn the_admin_panel_marks_staff_and_overwatch_leaves_them_alone() {
    use sl_admin::permissions::perm;
    use sl_game::admin::{Sender, process_query};
    use sl_game::roles::role;
    for (claim, icon, status) in [
        ("Staff", "RA_StudioStaff", "Studio Staff</color>"),
        ("Management", "RA_RaEverywhere", "Studio GLOBAL Staff"),
        ("None", "RA_Admin", ""),
    ] {
        let Some(mut g) = join(true, |claims| {
            claims[claim] = true.into();
            claims["RaPermissions"] = (perm::OVERWATCH | perm::FACILITY_MANAGEMENT).into();
        }) else {
            return;
        };
        g.with_admin(true, &Default::default(), |ctx, _| {
            let target = ctx.player_id(1).unwrap();
            process_query(ctx, &Sender::Console, "$0 0 0 0");
            process_query(ctx, &Sender::Console, &format!("$1 1 {target}."));
            let said: String = ctx.requests.logs.iter().map(|(l, _)| l.as_str()).collect();
            assert!(said.contains(icon), "{claim}: {said}");
            assert_eq!(said.contains("Studio Status"), !status.is_empty());
            assert!(said.contains(status), "{claim}: {said}");

            process_query(ctx, &Sender::Player(1), "overwatch");
            let is_overwatch = ctx
                .session
                .role(1)
                .is_some_and(|r| r.role == role::OVERWATCH);
            assert_eq!(is_overwatch, claim == "Staff", "{claim}");
        });
    }
}

#[test]
fn tag_commands_work_on_the_global_badge() {
    use sl_game::admin::{Sender, process_query};
    let Some(mut g) = join(false, |_| {}) else {
        return;
    };
    g.with_admin(true, &Default::default(), |ctx, templates| {
        let shown = |ctx: &sl_game::admin::Ctx| {
            let object = ctx.world.get(ctx.players.get(1).unwrap().net_id).unwrap();
            let factory = &ctx.players.factory;
            let component = usize::from(factory.component_index("ServerRoles").unwrap());
            let behaviour = &templates.prefabs[&object.asset_id].behaviours[component];
            let index = behaviour.sync_var_index("GlobalBadge").unwrap();
            let vars = &object.components[component].state().sync_vars;
            let badge = NetworkReader::new(vars.get(index)).read_string().unwrap();
            badge.is_some_and(|text| !text.is_empty())
        };
        assert!(shown(ctx));
        process_query(ctx, &Sender::Player(1), "hidetag");
        assert!(!shown(ctx));
        let hidden = ctx.roles.get(1).unwrap().hidden_badge.clone();
        assert_eq!(hidden.as_deref(), Some("Local fixture"));
        process_query(ctx, &Sender::Player(1), "globaltag");
        assert!(shown(ctx));
        assert_eq!(ctx.roles.get(1).unwrap().hidden_badge, None);
    });
}

fn rpc(messages: &[Vec<u8>], signature: &str) -> Option<RemoteCall> {
    messages
        .iter()
        .find_map(|m| match Message::decode(m).ok()? {
            Some(Message::Rpc(call)) if call.function_hash == function_hash(signature) => {
                Some(call)
            }
            _ => None,
        })
}

/// `KickedResponse` wire form (15.0): id 10 + LiteNetLib string encoding.
fn kicked_payload(message: &str) -> Vec<u8> {
    let mut out = vec![10u8];
    if message.is_empty() {
        out.extend_from_slice(&0u16.to_le_bytes());
    } else {
        out.extend_from_slice(&((message.len() + 1) as u16).to_le_bytes());
        out.extend_from_slice(message.as_bytes());
    }
    out
}

/// Game console messages, unpacked as the client would.
fn console(messages: &[Vec<u8>], channel: &mut EncryptedChannel) -> Vec<(SecurityLevel, String)> {
    messages
        .iter()
        .filter_map(|m| {
            let (id, payload) = unpack(m).ok()?;
            if id != message_id(ENCRYPTED_MESSAGE) {
                return None;
            }
            let (level, data) = decode_outside(payload)?;
            let (ch, content) = channel.unpack(level, &data).ok()?;
            assert_eq!(ch, Channel::GameConsole);
            Some((level, String::from_utf8(content).unwrap()))
        })
        .collect()
}

fn encoded_string(s: &str) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_string(Some(s));
    w.into_bytes()
}

#[test]
fn verified_badge_sync_obeys_visibility_and_configured_access() {
    let Some(mut g) = game() else { return };
    let (challenge, _) = g.request();
    let mut response = g.answer(&challenge, &SigningKey::generate(), &EcdhKeys::generate());
    let signed = g.badge(|_| {});
    response.signed_badge_token = Some(signed.clone());
    assert!(g.respond(&response).is_some());

    assert_eq!(
        g.refresh_badge(false),
        (signed.token.clone(), signed.signature.clone(), 0)
    );
    let permit = sl_admin::permissions::perm::FACILITY_MANAGEMENT;
    assert_eq!(
        g.refresh_badge(true),
        (signed.token, signed.signature, permit)
    );
    g.auth.settings.hide_staff_badges_by_default = true;
    assert_eq!(g.refresh_badge(false), (String::new(), String::new(), 0));
}

#[test]
fn rejected_badge_never_publishes_or_grants_access() {
    for reason in ["signature", "nickname", "serial"] {
        let Some(mut g) = game() else { return };
        let (challenge, _) = g.request();
        let mut response = g.answer(&challenge, &SigningKey::generate(), &EcdhKeys::generate());
        let mut signed = g.badge(|token| match reason {
            "nickname" => token["Nickname"] = B64.encode("Another fixture").into(),
            "serial" => token["Serial"] = "different session".into(),
            _ => {}
        });
        if reason == "signature" {
            signed.signature.clear();
        }
        response.signed_badge_token = Some(signed);
        assert_eq!(g.respond(&response).is_some(), reason != "serial");
        assert_eq!(g.refresh_badge(true), (String::new(), String::new(), 0));
    }
}

#[test]
fn player_authenticates_and_gets_an_encrypted_greeting() {
    let Some(mut g) = game() else { return };
    let (challenge, server_pem) = g.request();
    assert_eq!(challenge.len(), 24);
    let (client_key, client_ecdh) = (SigningKey::generate(), EcdhKeys::generate());

    let joined = g
        .respond(&g.answer(&challenge, &client_key, &client_ecdh))
        .expect("authenticated");
    assert_eq!(
        (joined.user_id.as_str(), joined.nickname.as_str()),
        (USER, "Paw ＜mii＞")
    );
    let player = g.world.get(g.players.get(1).unwrap().net_id).unwrap();
    let factory = &g.players.factory;
    assert_eq!(
        factory.get(
            player,
            "CentralAuth.PlayerAuthenticationManager",
            "SyncedUserId"
        ),
        Some(&encoded_string(USER)[..])
    );
    assert_eq!(
        factory.get(player, "NicknameSync", "_myNickSync"),
        Some(&encoded_string("Paw ＜mii＞")[..])
    );

    // The greeting is encrypted with the key both sides derived.
    let mut client_channel = EncryptedChannel::default();
    client_channel.set_key(client_ecdh.derive_key(&server_pem).unwrap());
    let greeting = console(&g.sent(), &mut client_channel);
    let expected = "green#Hi Paw ＜mii＞! You have been authenticated on this server.".to_owned();
    assert_eq!(
        greeting,
        vec![(SecurityLevel::EncryptedAndAuthenticated, expected)]
    );

    // A second response finds the challenge used up.
    assert!(
        g.respond(&g.answer(&challenge, &client_key, &client_ecdh))
            .is_none()
    );
    let again = console(&g.sent(), &mut client_channel);
    assert_eq!(
        again[0].1,
        "yellow#Authentication token has already been sent."
    );
}

#[test]
fn invalid_online_auth_has_no_identity_key_or_badge_and_counts_once() {
    let metrics = Arc::new(sl_metrics::Metrics::default());
    for failure in [
        "signature",
        "expired",
        "global ban",
        "empty name",
        "no token",
    ] {
        let Some(mut g) = game() else { return };
        g.auth.metrics = Some(metrics.clone());
        let (challenge, _) = g.request();
        let mut response = g.answer(&challenge, &SigningKey::generate(), &EcdhKeys::generate());
        let auth_token = response.signed_auth_token.as_mut().unwrap();
        match failure {
            "signature" => auth_token.signature.clear(),
            "no token" => response.signed_auth_token = None,
            other => {
                let mut value: serde_json::Value =
                    serde_json::from_slice(&B64.decode(&auth_token.token).unwrap()).unwrap();
                match other {
                    "expired" => {
                        value["ExpirationTime"] =
                            (Utc::now() - Duration::minutes(1)).to_rfc3339().into()
                    }
                    "global ban" => value["GlobalBan"] = "Fixture ban".into(),
                    "empty name" => value["Nickname"] = "".into(),
                    _ => unreachable!(),
                }
                auth_token.token = B64.encode(value.to_string());
                auth_token.signature = B64.encode(g.central.sign(&auth_token.token));
            }
        }
        assert!(g.respond(&response).is_none(), "{failure}");
        assert!(g.respond(&response).is_none(), "{failure}");
        assert!(g.auth.user_id(1).is_none(), "{failure}");
        assert!(g.auth.auth_token(1).is_none(), "{failure}");
        assert!(!g.auth.has_encryption_key(1), "{failure}");
        assert_eq!(g.refresh_badge(true), (String::new(), String::new(), 0));
    }
    assert_eq!(metrics.auth_ok.get(), 0);
    assert_eq!(metrics.auth_failed.get(), 5);
    let Some(mut g) = game() else { return };
    g.auth.metrics = Some(metrics.clone());
    let (challenge, _) = g.request();
    let answer = g.answer(&challenge, &SigningKey::generate(), &EcdhKeys::generate());
    assert!(g.respond(&answer).is_some());
    assert_eq!(metrics.auth_ok.get(), 1);
    assert_eq!(metrics.auth_failed.get(), 5);
}

#[test]
fn do_not_track_hashes_public_identity_from_either_flag() {
    for signed_flag in [false, true] {
        let Some(mut g) = game() else { return };
        let (challenge, _) = g.request();
        let mut response = g.answer(&challenge, &SigningKey::generate(), &EcdhKeys::generate());
        if signed_flag {
            let auth = response.signed_auth_token.as_mut().unwrap();
            let mut value: serde_json::Value =
                serde_json::from_slice(&B64.decode(&auth.token).unwrap()).unwrap();
            value["DoNotTrack"] = true.into();
            auth.token = B64.encode(value.to_string());
            auth.signature = B64.encode(g.central.sign(&auth.token));
        } else {
            response.do_not_track = true;
        }
        assert!(g.respond(&response).is_some());
        assert!(g.auth.do_not_track(1));
        let expected: String = Sha512::digest(USER.as_bytes())
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        let object = g.world.get(g.players.get(1).unwrap().net_id).unwrap();
        assert_eq!(
            g.players.factory.get(
                object,
                "CentralAuth.PlayerAuthenticationManager",
                "SyncedUserId"
            ),
            Some(encoded_string(&expected).as_slice())
        );
    }
}

#[test]
fn wrong_challenge_is_rejected_and_disconnected_later() {
    let Some(mut g) = game() else { return };
    let (challenge, _) = g.request();
    let (client_key, client_ecdh) = (SigningKey::generate(), EcdhKeys::generate());
    assert!(
        g.respond(&g.answer(&format!("{challenge}x"), &client_key, &client_ecdh))
            .is_none()
    );
    let sent = g.sent();
    let reason = "Authentication failure: invalid authentication challenge.";
    let mut channel = EncryptedChannel::default();
    assert_eq!(
        console(&sent, &mut channel),
        vec![(SecurityLevel::Unsecured, format!("red#{reason}"))]
    );
    assert!(rpc(
        &sent,
        "System.Void CharacterClassManager::TargetSetDisconnectError(Mirror.NetworkConnection,System.String)"
    )
    .is_none());
    for _ in 0..149 {
        g.fixed_update();
    }
    assert_eq!(g.server.poll_disconnect(), None);
    g.fixed_update();
    assert_eq!(
        g.server.poll_disconnect(),
        Some((1, Some(kicked_payload(reason))))
    );
}

#[test]
fn silence_times_out() {
    let Some(mut g) = game() else { return };
    g.request();
    // The game adds the float fixedDeltaTime each frame, so 45 s is not exactly 2250 frames.
    let mut timer = 0f32;
    let mut frames = 0;
    while timer <= 45.0 {
        timer += 0.02;
        frames += 1;
    }
    assert!((2245..=2250).contains(&frames));
    // The request frame already counted once.
    for _ in 0..frames - 2 {
        g.fixed_update();
    }
    assert!(g.server.poll_disconnect().is_none());
    g.fixed_update();
    assert!(g.server.poll_disconnect().is_none());
    for _ in 0..150 {
        g.fixed_update();
    }
    assert_eq!(
        g.server.poll_disconnect(),
        Some((
            1,
            Some(kicked_payload(
                "Authentication failure: authentication timeout exceeded."
            ))
        ))
    );
}

#[test]
fn other_messages_are_not_handled_here() {
    let Some(mut g) = game() else { return };
    let joined = g.auth.on_message(
        &mut g.players,
        &mut g.world,
        &mut g.server,
        1,
        1,
        &pack(1, &[]),
        0.0,
        Utc::now(),
        &|_| false,
    );
    assert!(joined.is_none());
}

const PASSWORD: &str = "Override123";
const CLIENT_SALT: &str = "abcdefghijklmnopqrstuvwxyzABCDEF";
const FINISH_EXCHANGE: &str = "System.Void CentralAuth.PlayerAuthenticationManager::RpcFinishExchange(System.String,System.Byte[])";
const ANIMATE_INVALID: &str =
    "System.Void CentralAuth.PlayerAuthenticationManager::RpcAnimateInvalidPassword()";

/// `CmdHandlePasswordAuthentication` as the client builds it: `HMAC-SHA512` of `signed` with
/// `DerivePassword(password, ServerRandom, clientSalt)`.
fn password_request(password: &str, signed: &str, ecdh: Option<&str>) -> Vec<u8> {
    let key = sl_crypto::password::derive_password(password, "salt", CLIENT_SALT);
    let mac = sl_crypto::password::hmac_sha512(&key, signed.as_bytes());
    let mut w = NetworkWriter::new();
    w.write_string(Some(CLIENT_SALT))
        .write_bytes_and_size(Some(&mac))
        .write_string(ecdh);
    w.into_bytes()
}

impl Game {
    fn password(&mut self, payload: &[u8]) -> Option<PasswordOutcome> {
        self.auth.on_password_authentication(
            &self.players,
            &self.world,
            &mut self.server,
            1,
            payload,
            Some(PASSWORD),
            self.now,
        )
    }
}

#[test]
fn online_password_signs_the_synced_user_id() {
    let Some(mut g) = game() else { return };
    let (challenge, _) = g.request();
    let (client_key, client_ecdh) = (SigningKey::generate(), EcdhKeys::generate());
    g.respond(&g.answer(&challenge, &client_key, &client_ecdh))
        .expect("authenticated");
    let _ = g.sent();

    assert_eq!(
        g.password(&password_request("Wrong12345", USER, None)),
        Some(PasswordOutcome::Invalid)
    );
    assert!(rpc(&g.sent(), ANIMATE_INVALID).is_some());
    // 1.8 s between attempts.
    assert_eq!(
        g.password(&password_request(PASSWORD, USER, None)),
        Some(PasswordOutcome::Refused)
    );
    for _ in 0..100 {
        g.fixed_update();
    }
    assert_eq!(
        g.password(&password_request(PASSWORD, USER, None)),
        Some(PasswordOutcome::Accepted)
    );
    // Disabled login, a bad salt and a truncated payload.
    assert_eq!(
        g.auth.on_password_authentication(
            &g.players,
            &g.world,
            &mut g.server,
            1,
            &password_request(PASSWORD, USER, None),
            None,
            g.now,
        ),
        Some(PasswordOutcome::Refused)
    );
    assert!(g.password(&[1, 2]).is_none());
}

#[test]
fn offline_password_sets_up_the_encrypted_channel() {
    let Some(mut g) = game() else { return };
    g.auth.settings.online_mode = false;
    let client_ecdh = EcdhKeys::generate();
    let client_pem = client_ecdh.public_key_pem();
    assert!(!g.auth.has_encryption_key(1));
    assert_eq!(
        g.password(&password_request(PASSWORD, &client_pem, Some(&client_pem))),
        Some(PasswordOutcome::Accepted)
    );
    assert!(g.auth.has_encryption_key(1));
    let call = rpc(&g.sent(), FINISH_EXCHANGE).expect("RpcFinishExchange");
    let mut r = NetworkReader::new(&call.payload);
    let server_pem = r.read_string().unwrap().unwrap();
    let mac = r.read_bytes_and_size().unwrap().unwrap().to_vec();
    let key = sl_crypto::password::derive_password(PASSWORD, "salt", CLIENT_SALT);
    assert_eq!(
        mac,
        sl_crypto::password::hmac_sha512(&key, server_pem.as_bytes())
    );
    // Both sides now share the channel key.
    let mut client_channel = EncryptedChannel::default();
    client_channel.set_key(client_ecdh.derive_key(&server_pem).unwrap());
    g.auth.console(&mut g.server, 1, "hello", "green", g.now);
    assert_eq!(console(&g.sent(), &mut client_channel)[0].1, "green#hello");
}

#[test]
fn three_wrong_passwords_lock_the_player_out() {
    let Some(mut g) = game() else { return };
    g.auth.settings.online_mode = false;
    let pem = EcdhKeys::generate().public_key_pem();
    for _ in 0..3 {
        assert_eq!(
            g.password(&password_request("Wrong12345", &pem, Some(&pem))),
            Some(PasswordOutcome::Invalid)
        );
        for _ in 0..100 {
            g.fixed_update();
        }
    }
    assert_eq!(
        g.password(&password_request(PASSWORD, &pem, Some(&pem))),
        Some(PasswordOutcome::Refused)
    );
    g.auth.reset_password_attempts(1);
    assert_eq!(
        g.password(&password_request(PASSWORD, &pem, Some(&pem))),
        Some(PasswordOutcome::Accepted)
    );
}

const OTHER: &str = "76561198000000009@steam";

/// Runs with an authenticated player and an empty `perm` database.
fn with_ranks(name: &str, run: impl FnOnce(&mut sl_game::admin::Ctx)) {
    let Some(mut g) = game() else { return };
    let (challenge, _) = g.request();
    let (client_key, client_ecdh) = (SigningKey::generate(), EcdhKeys::generate());
    g.respond(&g.answer(&challenge, &client_key, &client_ecdh))
        .expect("authenticated");
    let folder = std::env::temp_dir().join(format!("sl-perm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    g.with_admin(false, &Default::default(), |ctx, _| {
        let store = sl_admin::PermStore::open(&folder.join("permissions.db")).unwrap();
        ctx.data.use_perm(Some(store));
        sl_game::admin::roles::sync_ranks(ctx);
        run(ctx);
    });
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A command from the Remote Admin, and what the server does after it.
#[track_caller]
fn perm(ctx: &mut sl_game::admin::Ctx, sender: &sl_game::admin::Sender, line: &str, part: &str) {
    let reply = sl_game::admin::execute_command(ctx, sender, line).unwrap_or_default();
    assert!(reply.contains(part), "{line}: {reply}");
    sl_game::admin::roles::sync_ranks(ctx);
}

#[test]
fn ranks_of_perm_reach_a_player_on_the_server_at_once() {
    use sl_admin::permissions::perm as ra;
    use sl_game::admin::Sender;
    with_ranks("live", |ctx| {
        let (console, player) = (Sender::Console, Sender::Player(1));
        assert_eq!(ctx.permissions(&player), 0);
        assert!(
            ctx.data.permissions.group("admin").is_none(),
            "old groups do not count"
        );
        perm(ctx, &player, "perm user 1 info", "don't have permissions");
        perm(
            ctx,
            &console,
            "perm creategroup admin",
            "created rank admin",
        );
        perm(ctx, &console, "perm group admin setweight 50", "Done");
        perm(
            ctx,
            &console,
            "perm group admin setname Big Admin",
            "\"Big Admin\"",
        );
        perm(
            ctx,
            &console,
            "perm group admin permission set ra.Noclip true",
            "Done",
        );
        perm(
            ctx,
            &console,
            "perm group admin permission set ra.Nothing true",
            "ra.Noclip",
        );
        perm(
            ctx,
            &console,
            "perm group admin permission set shop.buy yes",
            "true or false",
        );
        perm(
            ctx,
            &console,
            "perm user Nick parent set admin",
            "not a user ID",
        );
        let number = ctx.player_id(1).unwrap();
        perm(
            ctx,
            &console,
            &format!("perm user {number} parent set admin"),
            USER,
        );
        assert_eq!(ctx.permissions(&player), ra::NOCLIP);
        assert_eq!(ctx.kick_power(&player), 50);
        assert_eq!(ctx.roles.get(1).unwrap().text.as_deref(), Some("Big Admin"));

        // Without the right to manage them they may still see what they have.
        perm(ctx, &player, "perm", "Noclip (2097152): YES");
        perm(ctx, &player, "perm listgroups", "don't have permissions");
        perm(
            ctx,
            &console,
            "perm user 76561198000000000@steam permission set ra.* true",
            "Done",
        );
        assert_eq!(ctx.permissions(&player), ctx.data.permissions.full_perm());
        perm(ctx, &console, "perm search ra.noclip", "rank admin");
        perm(ctx, &console, "perm deletegroup admin", "1 player(s)");
        perm(ctx, &console, "perm deletegroup admin confirm", "Done");
        assert_eq!(ctx.kick_power(&player), 0);
        assert_eq!(ctx.roles.get(1).unwrap().text, None, "the badge is gone");
        perm(ctx, &console, &format!("perm user {USER} clear"), "Done");
        assert_eq!(ctx.permissions(&player), 0);
        assert!(!ctx.roles.get(1).unwrap().remote_admin);
    });
}

#[test]
fn ranks_move_in_one_line() {
    use sl_game::admin::Sender;
    with_ranks("line", |ctx| {
        let console = Sender::Console;
        perm(ctx, &console, "perm creategroup admin", "Done");
        let give = format!("perm user {USER} parent set admin");
        perm(ctx, &console, &give, "Done");
        let reply = sl_game::admin::execute_command(ctx, &console, "perm export line").unwrap();
        assert!(reply.contains("https://dajabitis.github.io/SLRusted-PermEditor/"));
        let line = reply
            .lines()
            .find(|line| line.starts_with("perm1:"))
            .expect("the line stands alone")
            .to_owned();
        perm(ctx, &console, "perm deletegroup admin confirm", "Done");

        let import = format!("perm import {line}");
        perm(ctx, &console, &import, "(admin, default) and 1 player(s)");
        assert!(
            ctx.data
                .perm
                .as_ref()
                .unwrap()
                .book()
                .rank("admin")
                .is_none()
        );
        let cut = format!("{} confirm", &import[..import.len() - 5]);
        perm(ctx, &console, &cut, "Nothing was changed");
        perm(
            ctx,
            &console,
            &format!("{import} confirm"),
            "Loaded 2 rank(s)",
        );
        perm(ctx, &console, &format!("perm user {USER} info"), "admin");
    });
}

#[test]
fn a_player_cannot_reach_up_with_perm_or_setgroup() {
    use sl_admin::permissions::perm as ra;
    use sl_game::admin::Sender;
    with_ranks("limits", |ctx| {
        let (console, player) = (Sender::Console, Sender::Player(1));
        for line in [
            "perm creategroup owner",
            "perm group owner setweight 100",
            "perm group owner permission set ra.* true",
            "perm creategroup admin",
            "perm group admin setweight 50",
            "perm group admin permission set ra.PermissionsManagement true",
            "perm group admin permission set ra.SetGroup true",
            "perm creategroup vip",
            "perm group vip setweight 5",
        ] {
            perm(ctx, &console, line, "Done");
        }
        perm(
            ctx,
            &console,
            &format!("perm user {USER} parent set admin"),
            "Done",
        );
        let mine = ra::PERMISSIONS_MANAGEMENT | ra::SET_GROUP;
        assert_eq!(ctx.permissions(&player), mine);
        let number = ctx.player_id(1).unwrap();
        for (line, reply) in [
            (
                format!("perm user {USER} parent set owner"),
                "cannot change yourself",
            ),
            (
                format!("perm user {OTHER} parent set owner"),
                "its weight is 100",
            ),
            (
                format!("perm user {OTHER} permission set ra.Noclip true"),
                "do not have all",
            ),
            (
                "perm group vip permission set .* true".into(),
                "do not have all",
            ),
            ("perm group vip setweight 50".into(), "yours is 50"),
            ("perm group owner clear".into(), "its weight is 100"),
            ("perm import x confirm".into(), "Only the server console"),
            ("perm export line".into(), "Only the server console"),
            (
                "perm import perm1:x confirm".into(),
                "Only the server console",
            ),
            (format!("setgroup {number} owner"), "cannot change them"),
            (format!("pm setgroup {USER} owner"), "\"perm\""),
            ("pm group grant vip Noclip".into(), "\"perm\""),
        ] {
            perm(ctx, &player, &line, reply);
        }
        assert_eq!(ctx.permissions(&player), mine);
        perm(
            ctx,
            &player,
            &format!("perm user {OTHER} parent add vip"),
            "Done",
        );
        perm(ctx, &console, "perm log", "REFUSED");
        perm(
            ctx,
            &console,
            &format!("perm log user {OTHER}"),
            "gave rank vip",
        );
    });
}

#[test]
fn a_rank_set_until_the_player_leaves_counts_instead_of_their_own() {
    use sl_game::admin::Sender;
    with_ranks("temporary", |ctx| {
        let console = Sender::Console;
        for line in [
            "perm creategroup owner",
            "perm group owner setweight 100",
            "perm creategroup vip",
            "perm group vip setweight 5",
        ] {
            perm(ctx, &console, line, "Done");
        }
        perm(
            ctx,
            &console,
            &format!("perm user {USER} parent set owner"),
            "Done",
        );
        let number = ctx.player_id(1).unwrap();
        let instead =
            |ctx: &sl_game::admin::Ctx| ctx.roles.get(1).unwrap().instead().map(str::to_owned);
        assert_eq!(instead(ctx), None);
        perm(
            ctx,
            &console,
            &format!("setgroup {number} vip"),
            "affected 1 player",
        );
        assert_eq!(instead(ctx).as_deref(), Some("vip"));
        // A change of that rank reaches them, one of their own does not.
        perm(ctx, &console, "perm group vip setweight 7", "Done");
        perm(ctx, &console, "perm group owner setweight 90", "Done");
        assert_eq!(ctx.kick_power(&Sender::Player(1)), 7);
        perm(
            ctx,
            &console,
            &format!("setgroup {number} -1"),
            "affected 1 player",
        );
        assert_eq!(instead(ctx).as_deref(), Some("default"));
        assert_eq!(ctx.kick_power(&Sender::Player(1)), 0);
    });
}

#[test]
fn rspark_has_a_permission_of_its_own_and_can_be_turned_off() {
    use sl_game::admin::{Sender, ServerInfo};
    use sl_metrics::rspark::Rspark;
    with_ranks("rspark", |ctx| {
        let (console, player) = (Sender::Console, Sender::Player(1));
        perm(ctx, &console, "rspark tps", "turned off");
        let measured = Rspark::new(std::time::Instant::now(), 60);
        let info = ServerInfo {
            rspark: Some(std::rc::Rc::new(std::cell::RefCell::new(measured))),
            ..ctx.info.clone()
        };
        ctx.info = Box::leak(Box::new(info));

        perm(ctx, &console, "perm creategroup watcher", "Done");
        let join = format!("perm user {USER} parent set watcher");
        perm(ctx, &console, &join, "Done");
        for line in [
            "rspark",
            "rspark tps",
            "rspark profiler start",
            "profiler start",
        ] {
            perm(ctx, &player, line, "Required permission: ra.rspark");
        }
        let give = "perm group watcher permission set ra.rspark true";
        perm(ctx, &console, give, "Done");
        assert!(ctx.roles.get(1).unwrap().remote_admin);
        perm(ctx, &player, "rspark", "- rspark profiler start [seconds]");
        perm(ctx, &player, "rspark tps", "aims for 60");
        perm(ctx, &player, "rspark health", "Players: 0");
        perm(ctx, &player, "rspark plugins", "No plugin did anything");
        perm(
            ctx,
            &player,
            "rspark profiler stop",
            "Nothing is being recorded",
        );
        perm(ctx, &player, "rspark profiler start x", "whole number");
        perm(ctx, &player, "rspark profiler start 30", "for 30 s");
        perm(ctx, &player, "rspark profiler start", "Already recording");
        perm(ctx, &player, "rspark profiler", "for 30 s more");
        perm(ctx, &player, "rspark profiler stop", "Stopped");
        // The other name, and without saying it twice.
        perm(ctx, &player, "profiler tps", "aims for 60");
        perm(ctx, &player, "profiler start 20", "for 20 s");
        perm(ctx, &player, "PROFILER Cancel", "without a report");
        perm(ctx, &player, "profiler start 10", "for 10 s");
        perm(ctx, &player, "profiler stop", "Stopped");
        let rspark = ctx.info.rspark.clone().unwrap();
        assert!(rspark.borrow_mut().take_report().is_some());
    });
}

#[test]
fn the_map_editor_has_permissions_of_its_own() {
    use sl_admin::permissions::perm as ra;
    use sl_game::admin::Sender;
    const REFUSED: &str = "Required permission: ra.map-editor.";
    with_ranks("map-editor", |ctx| {
        let (console, player) = (Sender::Console, Sender::Player(1));
        for line in [
            "perm creategroup builder",
            "perm group builder permission set ra.FacilityManagement true",
        ] {
            perm(ctx, &console, line, "Done");
        }
        let join = format!("perm user {USER} parent set builder");
        perm(ctx, &console, &join, "Done");
        assert_eq!(ctx.permissions(&player), ra::FACILITY_MANAGEMENT);
        for command in sl_admin::perm::MAP_EDITOR_COMMANDS {
            let line = format!("mp {command}");
            perm(ctx, &player, &line, &format!("{REFUSED}{command}"));
        }

        // Only a part of the editor opens the Remote Admin, and gives nothing else in it.
        for line in [
            "perm group builder permission unset ra.FacilityManagement",
            "perm group builder permission set ra.map-editor.load true",
        ] {
            perm(ctx, &console, line, "Done");
        }
        assert!(ctx.roles.get(1).unwrap().remote_admin);
        assert_eq!(ctx.permissions(&player) & ra::FACILITY_MANAGEMENT, 0);
        perm(ctx, &player, "mp l", "provide a map name");
        perm(ctx, &player, "mp cr Primitive 0 0 0", REFUSED);

        perm(
            ctx,
            &console,
            "perm group builder permission set ra.map-editor true",
            "ra.map-editor.*",
        );
        perm(ctx, &player, "mp create", "spawnable objects");
        perm(
            ctx,
            &console,
            "perm group builder permission set ra.map-editor.nothing true",
            "has no permission",
        );
        perm(ctx, &console, "perm permissions map-editor", ".toolgun");
        perm(
            ctx,
            &console,
            "perm group builder permission unset ra.map-editor.load",
            "Done",
        );
        perm(
            ctx,
            &console,
            "perm group builder permission unset ra.map-editor",
            "Done",
        );
        assert!(!ctx.roles.get(1).unwrap().remote_admin);
        perm(ctx, &console, "mp create", "spawnable objects");
    });
}
