"""Source fixtures for the typed wire casebook. No compiler or system SDK required."""
import copy
import hashlib
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from emit import CONSUMERS, event_offers, check_extension, layout, main, managed_view, outputs, read, validate


class ContractTest(unittest.TestCase):
    def setUp(self):
        self.spec = read(Path(__file__).with_name("wire.json"))

    def notification_prefix(self, count):
        old = copy.deepcopy(self.spec)
        removed = old["notifications"][count:]
        old["notifications"] = old["notifications"][:count]
        retained_names = {row["name"] for row in old["notifications"]}
        for group, members in list(old["owner_notification_groups"].items()):
            if retained_names.isdisjoint(members):
                del old["owner_notification_groups"][group]
            else:
                self.assertTrue(retained_names.issuperset(members), group)
        if not old["owner_notification_groups"]:
            del old["owner_notification_groups"]
        old["event_offers"] = {name: members for name, members in old.get("event_offers", {}).items()
                               if retained_names.issuperset(members)}
        retained_records = managed_view(dict(old, managed_prefix={
            "notifications": old["notifications"][-1]["name"],
            "services": old["services"][-1]["name"],
        }))["records"]
        for name in {row[key] for row in removed for key in ("payload", "row_payload", "input", "proposal") if key in row} - retained_records.keys():
            del old["records"][name]
        return old

    def test_existing_offers_preserve_wire_and_exact_cold_pointer_checks(self):
        old = copy.deepcopy(self.spec)
        del old["event_offers"]
        check_extension(old, self.spec)
        plain, generated = outputs(old), outputs(self.spec)
        for file in ("Wire.cs", "provider.rs", "notification_routes.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(plain[file], generated[file], file)
        offers = event_offers(self.spec)
        self.assertEqual({name: end for name, (end, _) in offers.items()},
                         {"Generator": 96, "Facility": 120, "Round": 144, "Arrival": 160, "Scp914Post": 184, "ItemLifecyclePost": 232, "PocketPost": 256, "InventoryStatePost": 288, "ItemUseCompleted": 296, "WarheadPost": 344, "IntercomPost": 360, "CustomEffectPost": 376, "PlayerOutcomePost": 392, "HandcuffPost": 408, "StockEffectState": 416, "ConnectionStatePost": 432, "PlayerLeaving": 440, "SessionObservations": 464, "PlayerTransitions": 480, "RoundObservations": 504, "VoiceObservations": 528, "FirearmFirePost": 544, "ThrownGrenadePost": 560, "LocalObservationsPost": 576, "StockItemPost": 616, "CassieRadioPost": 632, "Scp049ResurrectionPost": 640, "Scp914ItemOutcome": 648, "FacilityPropsPost": 664, "CustomEffectTick": 672})
        for name, (end, members) in offers.items():
            body = generated["EventProvider.cs"].decode().split(f"nuint Offer{name}(", 1)[1].split("    }", 1)[0]
            self.assertIn(f"if (enabled && capacity >= {end}) return {end};", body)
            self.assertEqual([line.split(".")[1].split()[0] for line in body.splitlines() if " = null;" in line],
                             members)
        self.assertIn(b"BeforeDamage = null,", generated["EventProvider.cs"])
        self.assertTrue(generated["wire.rs"].startswith(plain["wire.rs"]))
        for replacement in (["BeforeDamage"], ["Scp914KnobChanged", "Scp914Activated"]):
            malformed = copy.deepcopy(self.spec)
            malformed["event_offers"]["Scp914Post"] = replacement
            with self.assertRaises(ValueError):
                outputs(malformed)

    def test_custom_effect_post_preserves_360_and_borrows_one_utf8_span(self):
        old = self.notification_prefix(44)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(46))
        self.assertIn(b"size_of::<Events>() == 360", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 376", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, custom_effect_applied) == 360", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, custom_effect_removed) == 368", new["wire.rs"])
        self.assertIn(b"CustomEffectPostV1, *const u8) -> i32", new["wire.rs"])
        self.assertEqual(layout(self.spec["records"]["CustomEffectPostV1"]),
                         ([0, 4, 8, 12, 16, 24, 32, 36, 40, 44], 48, 8))
        for filename in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[filename], new[filename])
        for member in ("CustomEffectApplied", "CustomEffectRemoved"):
            cut = copy.deepcopy(self.spec)
            cut["event_offers"]["CustomEffectPost"].remove(member)
            with self.assertRaises(ValueError):
                validate(cut)

    def test_before_custom_effect_preserves_296_and_is_reserved_by_default(self):
        old = self.notification_prefix(36)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(37))
        self.assertIn(b"size_of::<Events>() == 296", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 304", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, before_custom_effect_applied) == 296", new["wire.rs"])
        self.assertIn(b"*const PlayerIdentityV1, *const u8, i32, *mut CustomEffectProposal", new["wire.rs"])
        self.assertIn(b"BeforeCustomEffectApplied = null,", new["EventProvider.cs"])
        self.assertEqual(layout(self.spec["records"]["CustomEffectProposal"]), ([0, 4, 8, 12], 16, 4))
        cut = {"notifications": "ItemUseCompleted", "services": "ResolveCommandSender"}
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(dict(self.spec, managed_prefix=cut))[name], prior[name])

    def test_warhead_is_independent_and_preserves_every_previous_projection(self):
        old = self.notification_prefix(37)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(42))
        self.assertIn(b"size_of::<Events>() == 304", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 344", new["wire.rs"])
        for name, offset in zip(("started", "detonated", "cancelled", "lever_toggled", "panel_unlocked"), range(304, 344, 8)):
            self.assertIn(f"offset_of!(Events, warhead_{name}) == {offset}".encode(), new["wire.rs"])
        for last in ("ItemDropped", "GeneratorActivationStopped", "LockerToggled", "RoundRestarted",
                     "PlayerJoined", "Scp914CycleCompleted", "ReloadCancelled", "PocketDimensionFailed",
                     "ConnectionOpening", "AttachmentChanged", "ItemUseCompleted", "BeforeCustomEffectApplied"):
            cut = {"notifications": last, "services": "ResolveCommandSender"}
            for product in ("Wire.cs", "EventProvider.cs"):
                self.assertEqual(outputs(dict(self.spec, managed_prefix=cut))[product],
                                 outputs(dict(old, managed_prefix=cut))[product], last)

    def test_intercom_preserves_previous_wire_and_uses_no_payload_end(self):
        old = self.notification_prefix(42)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(44))
        self.assertIn(b"size_of::<Events>() == 344", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 360", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, intercom_usage_started) == 344", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, intercom_usage_ended) == 352", new["wire.rs"])
        self.assertIn(b'intercom_usage_ended: Option<unsafe extern "C" fn(*mut c_void) -> i32>', new["wire.rs"])
        cut = {"notifications": "WarheadPanelUnlocked", "services": "ResolveCommandSender"}
        for product in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(dict(self.spec, managed_prefix=cut))[product], prior[product])

    def test_connection_state_post_is_a_complete_additive_offer_after_416(self):
        old = self.notification_prefix(51)
        check_extension(old, self.spec)
        generated = outputs(self.notification_prefix(53))
        self.assertIn(b"size_of::<Events>() == 416", outputs(old)["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 432", generated["wire.rs"])
        self.assertIn(b"offset_of!(Events, connection_opened) == 416", generated["wire.rs"])
        self.assertIn(b"offset_of!(Events, connection_closed) == 424", generated["wire.rs"])
        self.assertEqual(layout(self.spec["records"]["ConnectionStateV1"]), ([0, 4], 8, 4))
        self.assertIn(b"self.connection_opened.is_some()", generated["wire.rs"])
        self.assertIn(b"&& self.connection_closed.is_some()", generated["wire.rs"])

    def test_player_transitions_extend_464_as_one_complete_offer(self):
        old = self.notification_prefix(57)
        current = self.notification_prefix(59)
        check_extension(old, current)
        prior, new = outputs(old), outputs(current)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "98f83b6f08c6af23857222ebf8f801fffe85269c1034470429d0b70e65cc6b77",
            "Wire.cs": "251c3fa1e708c1c65bbe8608687227e8bcd01ece4a57d57dd474ac77c12e5e27",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "2881101d0d1d998c819d30b1ea2cf5852de0efca576fa1a114c8a77cc5d8a96d",
            "notification_routes.rs": "9c5e4a8813879b31184d39ba56173292ed40d864f35965950eeb599c215010f4",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(layout(records["PlayerEscapedPostV1"], records), ([0, 24, 28], 32, 8))
        self.assertEqual(layout(records["PlayerTeleportedPostV1"], records), ([0, 24, 28, 32, 36, 40, 44], 48, 8))
        self.assertIn(b"size_of::<Events>() == 480", new["wire.rs"])
        for name, position in (("player_escaped", 464), ("player_teleported", 472)):
            self.assertIn(f"offset_of!(Events, {name}) == {position}".encode(), new["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), new["wire.rs"])

    def test_round_observations_extends_480_as_one_complete_offer(self):
        old = self.notification_prefix(59)
        full = self.notification_prefix(62)
        check_extension(old, full)
        prior, current = outputs(old), outputs(full)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "007224920a56d479b1f1854720f71c58709a9b652840c3f53497aec46ce65bb3",
            "Wire.cs": "08f0bb89b6c09569b2ba152bdd827afb6a9336f46cae632e5c2729a70a7a2251",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "c9d61d62163b3dc8045090e95e5fa600b87c0e15b4f2542d586ac3ac0d86bf6b",
            "notification_routes.rs": "336e44e1d5a8f9905c385a9d4751b7f2e278b1ee87f034658741c17d76576df3",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        for name in ("WaveSpawnedPostV1", "RoundRestartRequestedPostV1"):
            self.assertEqual(layout(records[name], records), ([0, 4], 8, 4))
        self.assertEqual(layout(records["WaitingForPlayersEnteredV1"], records), ([0], 8, 8))
        self.assertIn(b"size_of::<Events>() == 504", current["wire.rs"])
        for name, offset in (("wave_spawned", 480), ("round_restart_requested", 488),
                             ("waiting_for_players_entered", 496)):
            self.assertIn(f"offset_of!(Events, {name}) == {offset}".encode(), current["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), current["wire.rs"])

    def test_voice_observations_extends_504_as_one_complete_offer(self):
        old = self.notification_prefix(62)
        full = self.notification_prefix(65)
        check_extension(old, full)
        prior, current = outputs(old), outputs(full)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "43c41d7d6d9669d5441f7091016a249634f3a9841c676db817a57c36dd0348a1",
            "Wire.cs": "72591697f19bdc6f8243105f420fd0eb0827d6f4c8f86594aaf24f53e3e41cff",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "29509a6ead5798c3e4653153255026ba3ddeb26baff2b41aacb37c775a97b48f",
            "notification_routes.rs": "16210f7658324f2e90ebea8083257a9751da2b34abb98985237b4e4af5c59f89",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(layout(records["PlayerIdentityV1"], records), ([0, 4, 8, 12, 16], 24, 8))
        for name in ("VoiceChannelChangedPostV1", "MuteFlagsChangedPostV1"):
            self.assertEqual(layout(records[name], records), ([0, 24, 28], 32, 8))
        self.assertIn(b"size_of::<Events>() == 528", current["wire.rs"])
        for name, offset in (("voice_channel_changed", 504), ("mute_flags_changed", 512),
                             ("voice_started_transmitting", 520)):
            self.assertIn(f"offset_of!(Events, {name}) == {offset}".encode(), current["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), current["wire.rs"])

    def test_firearm_fire_post_extends_528_as_one_complete_offer(self):
        old = self.notification_prefix(65)
        firearm = self.notification_prefix(67)
        check_extension(old, firearm)
        prior, current = outputs(old), outputs(firearm)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "4df799ced91705c00a3e3c99a7812e9f0c353add02f25bf27fff2775185e17e9",
            "Wire.cs": "d0ebbe0dbe471de5a6f289ed3d7566f31639c47789c6fd9770ebf198024c938e",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "035572d4fbf523ecf593bdd9b13b2ddbe1ee9ed8c174c70b5058e1736d242585",
            "notification_routes.rs": "f00e498cc97245511b3a183f780f0ed95c4b2af759df0c13a8eef8aa52d096b6",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(layout(records["ShotFiredPostV1"], records), ([0, 24, 28, 32, 36], 40, 8))
        self.assertEqual(layout(records["DryFiredPostV1"], records), ([0, 24, 28, 32], 40, 8))
        self.assertIn(b"size_of::<Events>() == 528", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 544", current["wire.rs"])
        for name, offset in (("shot_fired", 528), ("dry_fired", 536)):
            self.assertIn(f"offset_of!(Events, {name}) == {offset}".encode(), current["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), current["wire.rs"])
        self.assertIn(b"if (enabled && capacity >= 544) return 544;", current["EventProvider.cs"])
        self.assertIn(b"events.ShotFired = null;", current["EventProvider.cs"])
        self.assertIn(b"events.DryFired = null;", current["EventProvider.cs"])

    def test_thrown_grenade_post_extends_exact_544_as_one_complete_offer(self):
        old = self.notification_prefix(67)
        thrown = self.notification_prefix(69)
        check_extension(old, thrown)
        prior, current = outputs(old), outputs(thrown)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "79c99ed081f8a71c62ea27bd711e3d1e86e8271a9dd17e8b37ed3c2e9dc3b91a",
            "Wire.cs": "5951eba00634d9d59b814aebe53968328971c0823cff6b1e3d3ff14dfe60a4c7",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "a879f8dbed8d7e814eef76206528b9099ee46b879bdb4996a449f2b32eda261d",
            "notification_routes.rs": "23a23f7e75ae466ec1b58b08b7ed75327e1033e105ac4e84eb8b098f84647da0",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(layout(records["ThrowableThrownPostV1"], records), ([0, 24, 28, 32, 36, 40, 44], 48, 8))
        self.assertEqual(layout(records["GrenadeExplodedPostV1"], records), ([0, 24, 28, 32, 36], 40, 8))
        self.assertIn(b"size_of::<Events>() == 544", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 560", current["wire.rs"])
        for name, offset in (("throwable_thrown", 544), ("grenade_exploded", 552)):
            self.assertIn(f"offset_of!(Events, {name}) == {offset}".encode(), current["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), current["wire.rs"])
            self.assertIn(f"project_{name}, filtered_notification;".encode(), current["notification_routes.rs"])
        self.assertIn(b"if (enabled && capacity >= 560) return 560;", current["EventProvider.cs"])
        self.assertIn(b"events.ThrowableThrown = null;", current["EventProvider.cs"])
        self.assertIn(b"events.GrenadeExploded = null;", current["EventProvider.cs"])

    def test_local_observations_post_extends_exact_560_as_one_complete_offer(self):
        old = self.notification_prefix(69)
        check_extension(old, self.spec)
        prior, current = outputs(old), outputs(self.notification_prefix(71))
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "580719da1f13e308870a92b6b1ad726f5343f71fb59bbe03bce9732405e2c4e6",
            "Wire.cs": "1f6e206abe95ec4ef1dbaef6224c977f7e87f8aa9decf76740478485c5f8cbba",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "e1ee51c6941c3bf1a97d948263a0533b9a2852bf011484205b4596de71a69b6d",
            "notification_routes.rs": "69b51364ea5d420fa05afca5d0390e2d8e154dcda6186f16db6b082c37e0e70e",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(layout(records["LandlineUsedPostV1"], records), ([0, 24, 28], 32, 8))
        self.assertEqual(layout(records["SpectatingTargetChangedPostV1"], records),
                         ([0, 24, 28, 32, 36, 40, 48, 52, 56], 64, 8))
        self.assertEqual(len(self.notification_prefix(71)["notifications"]), 71)
        self.assertEqual(event_offers(self.spec)["LocalObservationsPost"],
                         (576, ["LandlineUsed", "SpectatingTargetChanged"]))
        self.assertIn(b"size_of::<Events>() == 560", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 576", current["wire.rs"])
        for name, offset in (("landline_used", 560), ("spectating_target_changed", 568)):
            self.assertIn(f"offset_of!(Events, {name}) == {offset}".encode(), current["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), current["wire.rs"])
            self.assertIn(f"project_{name}, filtered_notification;".encode(), current["notification_routes.rs"])
        self.assertIn(b"if (enabled && capacity >= 576) return 576;", current["EventProvider.cs"])
        self.assertIn(b"events.LandlineUsed = null;", current["EventProvider.cs"])
        self.assertIn(b"events.SpectatingTargetChanged = null;", current["EventProvider.cs"])

    def test_before_role_change_appends_exact_slot_and_preserves_576(self):
        old = self.notification_prefix(71)
        role = self.notification_prefix(72)
        check_extension(old, role)
        prior, current = outputs(old), outputs(role)
        self.assertEqual(len(role["notifications"]), 72)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "9289943e255c011c73edfbb42a436dacca6f538669295d9378e07d47e2aaa228",
            "Wire.cs": "b9016951f4e5451213adf4014c1ba2f31b5ce2fca6fea4a153502c08a4fb1057",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "545f1c23265e9327019ba919682f24a18355c05f0628bd7b818d8a70832e6739",
            "notification_routes.rs": "ad71c2ce5aaf6edab7e2c0c2349008a0adb5db47147506368cf3ca582e4a904d",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(layout(records["BeforeRoleChangeProposal"], records), ([0, 4, 8], 12, 4))
        self.assertIn(b"size_of::<Events>() == 584", current["wire.rs"])
        self.assertIn(b"offset_of!(Events, before_role_change) == 576", current["wire.rs"])
        self.assertIn(b"*const PlayerIdentityV1, i32, *const u8, i32, *mut BeforeRoleChangeProposal) -> i32", current["wire.rs"])
        self.assertIn(b"PlayerIdentityV1*, int, byte*, int, BeforeRoleChangeProposal*, int> BeforeRoleChange", current["Wire.cs"])
        self.assertIn(b"BeforeRoleChange = null,", current["EventProvider.cs"])
        for name in ("provider.rs", "notification_routes.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[name], current[name], name)
        for key, value in (("required", True), ("proposal", "PlayerIdentityV1"),
                           ("shape", "staged_decision_u32_utf8"), ("publishes_interest", True)):
            bad = copy.deepcopy(role)
            bad["notifications"][-1][key] = value
            with self.assertRaises(ValueError):
                validate(bad)

    def test_stock_item_post_appends_all_four_and_preserves_exact_584(self):
        old = self.notification_prefix(72)
        current = self.notification_prefix(76)
        check_extension(old, current)
        prior, full = outputs(old), outputs(current)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "83a78e281e0d6c5c2584e76d912f81a71faab834054a8156cc6478fece835004",
            "Wire.cs": "537d575056bd99c352cc0df011356b86944cfdfa9a57dcc289b4fe483b96e3d7",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "80b8e1aa52b2779849a5b52c49e30c056b02194032b3654b7e8a99e21b1f475b",
            "notification_routes.rs": "ad71c2ce5aaf6edab7e2c0c2349008a0adb5db47147506368cf3ca582e4a904d",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = current["records"]
        names = ["JailbirdAttacked", "JailbirdExploded", "MicroHidExploded", "MicroHidWindDown"]
        methods = ["jailbird_attacked", "jailbird_exploded", "micro_hid_exploded", "micro_hid_wind_down"]
        self.assertEqual(event_offers(current)["StockItemPost"], (616, names))
        self.assertEqual(len(current["notifications"]), 76)
        self.assertIn(b"size_of::<Events>() == 616", full["wire.rs"])
        self.assertIn(b"if (enabled && capacity >= 616) return 616;", full["EventProvider.cs"])
        for i, (name, method) in enumerate(zip(names, methods)):
            offset = 584 + i * 8
            payload = name + "PostV1"
            self.assertEqual(layout(records[payload], records), ([0, 24, 28, 32, 36], 40, 8)
                             if i == 0 else ([0, 24, 28], 32, 8))
            self.assertIn(f"offset_of!(Events, {method}) == {offset}".encode(), full["wire.rs"])
            self.assertIn(f"self.{method}.is_some()".encode(), full["wire.rs"])
            self.assertIn(f"{payload}*, int> {name};".encode(), full["Wire.cs"])
            self.assertIn(f"events.{name} = null;".encode(), full["EventProvider.cs"])
            self.assertIn(f"project_{method}, filtered_notification;".encode(), full["notification_routes.rs"])
            slot_enum = full["wire.rs"].split(b"enum EventSlot {", 1)[1].split(b"}", 1)[0]
            self.assertNotIn(f"{name} =".encode(), slot_enum)
        for name in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[name], full[name], name)
        for omitted in names:
            bad = copy.deepcopy(current)
            bad["event_offers"]["StockItemPost"].remove(omitted)
            with self.assertRaises(ValueError):
                check_extension(current, bad)

    def test_cassie_radio_appends_both_slots_and_preserves_exact_616(self):
        old = self.notification_prefix(76)
        current = self.notification_prefix(78)
        check_extension(old, current)
        prior, full = outputs(old), outputs(current)
        self.assertEqual(len(current["notifications"]), 78)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "0a6f9e63009bb6dc7a16e5873f3cf74aab7073943f0777a53cba8dfdde593b73",
            "Wire.cs": "1426c7518cdabab2b51ec2b481bd325a1a05edb8178e15832323e02a1e56ed50",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "f17c3fbb06c60d25531109407158828ccd5611f5d6c62e7b59db317b2c249cb9",
            "notification_routes.rs": "0c75620a1e70b2dc30ea218ca87e59cd42fffe6225d135e0952a277a05e1dd06",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = current["records"]
        self.assertEqual(layout(records["CassieAnnouncementQueuedPostV1"], records), ([0, 4, 8, 12], 16, 4))
        self.assertEqual(layout(records["RadioToggledPostV1"], records), ([0, 24, 26, 27, 28], 32, 8))
        names = ["CassieAnnouncementQueued", "RadioToggled"]
        self.assertEqual(event_offers(current)["CassieRadioPost"], (632, names))
        self.assertIn(b"size_of::<Events>() == 632", full["wire.rs"])
        self.assertIn(b"if (enabled && capacity >= 632) return 632;", full["EventProvider.cs"])
        self.assertIn(b"*const CassieAnnouncementQueuedPostV1, *const u8) -> i32", full["wire.rs"])
        self.assertIn(b"CassieAnnouncementQueuedPostV1*, byte*, int> CassieAnnouncementQueued", full["Wire.cs"])
        self.assertIn(b"project_cassie_announcement_queued, filtered_borrowed_utf8;", full["notification_routes.rs"])
        self.assertIn(b"project_radio_toggled, filtered_notification;", full["notification_routes.rs"])
        for name, method, offset in zip(names, ["cassie_announcement_queued", "radio_toggled"], [616, 624]):
            self.assertIn(f"offset_of!(Events, {method}) == {offset}".encode(), full["wire.rs"])
            self.assertIn(f"self.{method}.is_some()".encode(), full["wire.rs"])
            self.assertIn(f"events.{name} = null;".encode(), full["EventProvider.cs"])
            slot_enum = full["wire.rs"].split(b"enum EventSlot {", 1)[1].split(b"}", 1)[0]
            self.assertNotIn(f"{name} =".encode(), slot_enum)
            bad = copy.deepcopy(current)
            bad["event_offers"]["CassieRadioPost"].remove(name)
            with self.assertRaises(ValueError):
                check_extension(current, bad)
        for key in ("required", "publishes_interest"):
            bad = copy.deepcopy(current)
            bad["notifications"][-2][key] = True
            with self.assertRaises(ValueError):
                validate(bad)
        for name in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[name], full[name], name)

    def test_scp_outcomes_append_two_independent_offers_and_preserve_exact_632(self):
        old = self.notification_prefix(78)
        doctor_only = self.notification_prefix(79)
        current = self.notification_prefix(80)
        check_extension(old, doctor_only)
        check_extension(doctor_only, current)
        prior, middle, full = outputs(old), outputs(doctor_only), outputs(current)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "a946ea687e23e3078e228f48a7526227e31947acfdc9807597045d32cb6bb899",
            "Wire.cs": "66b01b61a1f26976be0c11c0af1cf5a6fa96cf4f0f4735268039d6b7c3b7274d",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "3037259765f9fc90fa33bce491a58b7d88a43ab0c8ce97c84f6c70295e0d3097",
            "notification_routes.rs": "faf4b30cbd17f53777a685ba6ca5008723493b9ec11bd2a51c9ac1f7b762f8c2",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = current["records"]
        self.assertEqual(layout(records["Scp049ResurrectionPostV1"], records), ([0, 24], 48, 8))
        self.assertEqual(layout(records["Scp914ItemOutcomePostV1"], records),
                         ([0, 8, 12, 16, 20, 24, 26, 27, 28, 29, 30, 31], 32, 8))
        self.assertEqual(layout(records["Scp914ItemOutcomeRowV1"], records),
                         ([0, 1, 2, 4, 8, 12, 16, 20, 24, 26], 28, 4))
        self.assertNotIn("Scp914ItemOutcomeRowV1", doctor_only["records"])
        self.assertIn(b"size_of::<Events>() == 640", middle["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 648", full["wire.rs"])
        self.assertEqual(len(current["notifications"]), 80)
        offers = event_offers(current)
        self.assertEqual(offers["Scp049ResurrectionPost"], (640, ["Scp049ResurrectionCompleted"]))
        self.assertEqual(offers["Scp914ItemOutcome"], (648, ["Scp914ItemOutcome"]))
        self.assertIn(b"offset_of!(Events, scp049_resurrection_completed) == 632", full["wire.rs"])
        self.assertIn(b"offset_of!(Events, scp914_item_outcome) == 640", full["wire.rs"])
        self.assertIn(b"*const Scp914ItemOutcomePostV1, *const Scp914ItemOutcomeRowV1) -> i32", full["wire.rs"])
        self.assertIn(b"Scp914ItemOutcomePostV1*, Scp914ItemOutcomeRowV1*, int> Scp914ItemOutcome", full["Wire.cs"])
        self.assertIn(b"project_scp049_resurrection_completed, filtered_notification;", full["notification_routes.rs"])
        self.assertIn(b"project_scp914_item_outcome, filtered_borrowed_rows;", full["notification_routes.rs"])
        for prefix, slot, cap in [("Scp049ResurrectionPost", "Scp049ResurrectionCompleted", 640),
                                  ("Scp914ItemOutcome", "Scp914ItemOutcome", 648)]:
            function = full["EventProvider.cs"].split(f"nuint Offer{prefix}(".encode(), 1)[1].split(b"}", 1)[0]
            self.assertIn(f"if (enabled && capacity >= {cap}) return {cap};".encode(), function)
            self.assertEqual([line.strip() for line in function.splitlines() if b" = null;" in line],
                             [f"events.{slot} = null;".encode()])
        for name in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[name], full[name], name)
        for key, val in (("row_payload", "Scp914ItemOutcomePostV1"), ("row_payload", "NeverDefined"),
                         ("required", True), ("publishes_interest", True)):
            bad = copy.deepcopy(current)
            bad["notifications"][-1][key] = val
            with self.assertRaises(ValueError):
                validate(bad)

    def test_facility_props_append_a_complete_pair_and_preserve_exact_648(self):
        old = self.notification_prefix(80)
        current = self.notification_prefix(82)
        check_extension(old, current)
        prior, full = outputs(old), outputs(current)
        self.assertEqual(len(current["notifications"]), 82)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "012e001b7cdc443c9711d3539362fe773df04836d1c3f37cc5ed5c9453f57e64",
            "Wire.cs": "7c7d9f34ffadbde1d6bcf7a338cd0b2c23b2e4d486d719747a66432f8a313c7a",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "e932528f0911d3112c610871b617067c9a5b3633b578b621233e2452576c4456",
            "notification_routes.rs": "c42e7eb9fcf99f550fde9fd4543229aa83de4448af3079d59f57705878983a40",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = current["records"]
        self.assertEqual(layout(records["AdminToyInteractedPostV1"], records), ([0, 24, 28, 32, 36], 40, 8))
        self.assertEqual(layout(records["AudioLogPlaybackStartedPostV1"], records), ([0], 4, 4))
        names = ["AdminToyInteracted", "AudioLogPlaybackStarted"]
        self.assertEqual(event_offers(current)["FacilityPropsPost"], (664, names))
        self.assertIn(b"size_of::<Events>() == 664", full["wire.rs"])
        self.assertIn(b"if (enabled && capacity >= 664) return 664;", full["EventProvider.cs"])
        for name, slot, offset in zip(names, ["admin_toy_interacted", "audio_log_playback_started"], [648, 656]):
            self.assertIn(f"offset_of!(Events, {slot}) == {offset}".encode(), full["wire.rs"])
            self.assertIn(f"self.{slot}.is_some()".encode(), full["wire.rs"])
            self.assertIn(f"project_{slot}, filtered_notification;".encode(), full["notification_routes.rs"])
            self.assertIn(f"events.{name} = null;".encode(), full["EventProvider.cs"])
            self.assertNotIn(f"{name} =".encode(), full["wire.rs"].split(b"enum EventSlot {", 1)[1].split(b"}", 1)[0])
            bad = copy.deepcopy(current)
            bad["event_offers"]["FacilityPropsPost"].remove(name)
            with self.assertRaises(ValueError):
                check_extension(current, bad)
        for name in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[name], full[name], name)

    def test_custom_effect_tick_appends_one_borrowed_slot_and_keeps_exact_664(self):
        old = self.notification_prefix(82)
        check_extension(old, self.spec)
        prior, full = outputs(old), outputs(self.spec)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "f801e64ceebad7928d626c55827694c54ca39a881ecfc70e9faa5501c45f79ce",
            "Wire.cs": "dbc6abc8d02c71120a22be4eb5a5238e6a0794c71e46d531aff0c15cfdbba261",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "bb58bea1354ce8f4b0aa206e1acaa22b467e4c6305e72c79877a2f8e5643a296",
            "notification_routes.rs": "25f3d8f60892a96d4e12d9eb510b549e3b98b265870cee5c734e69f98d3db0aa",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        self.assertEqual(records, old["records"])  # Reuse the already published metadata layout.
        self.assertEqual(layout(records["CustomEffectPostV1"], records),
                         ([0, 4, 8, 12, 16, 24, 32, 36, 40, 44], 48, 8))
        self.assertEqual(event_offers(self.spec)["CustomEffectTick"], (672, ["CustomEffectTicked"]))
        self.assertEqual(len(self.spec["notifications"]), 83)
        self.assertIn(b"size_of::<Events>() == 672", full["wire.rs"])
        self.assertIn(b"offset_of!(Events, custom_effect_ticked) == 664", full["wire.rs"])
        self.assertIn(b"*const CustomEffectPostV1, *const u8) -> i32>,", full["wire.rs"])
        self.assertIn(b"CustomEffectPostV1*, byte*, int> CustomEffectTicked;", full["Wire.cs"])
        self.assertIn(b"project_custom_effect_ticked, filtered_borrowed_utf8;", full["notification_routes.rs"])
        offer = full["EventProvider.cs"].split(b"nuint OfferCustomEffectTick(", 1)[1].split(b"}", 1)[0]
        self.assertIn(b"if (enabled && capacity >= 672) return 672;", offer)
        self.assertEqual([line.strip() for line in offer.splitlines() if b" = null;" in line],
                         [b"events.CustomEffectTicked = null;"])
        self.assertNotIn(b"CustomEffectTicked =", full["wire.rs"].split(b"enum EventSlot {", 1)[1].split(b"}", 1)[0])
        for name in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(prior[name], full[name], name)
        for key in ("required", "publishes_interest"):
            bad = copy.deepcopy(self.spec)
            bad["notifications"][-1][key] = True
            with self.assertRaises(ValueError):
                validate(bad)

    def test_session_observations_extends_440_as_one_complete_offer(self):
        old = self.notification_prefix(54)
        current = self.notification_prefix(57)
        check_extension(old, current)
        prior, new = outputs(old), outputs(current)
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in prior.items()}, {
            "wire.rs": "27515f22b93ec91c1fc20e875b3144170d7cab05d2fd4c9d689687e9b21fa694",
            "Wire.cs": "39a76606fa9ebcf2307f8918348be9ba48a8679328a8574596b0e7d495ab1e74",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "85a6182f8380f2b88fea5f43e058edac86d16ff6f46300d74c262f3568298f34",
            "notification_routes.rs": "d1b26ca3269ec2bd35f250e23bf2b0aa6d126b2a7fbf0df22204efa9ab2d4531",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        })
        records = self.spec["records"]
        for name in ("SessionAbilityUsedV1", "SessionTeslaShockedV1"):
            self.assertEqual(layout(records[name], records), ([0, 24, 28], 32, 8))
        self.assertEqual(layout(records["SessionDecontaminationPhaseV1"]), ([0, 4], 8, 4))
        self.assertIn(b"size_of::<Events>() == 464", new["wire.rs"])
        for name, position in (("ability_used", 440), ("tesla_shocked", 448), ("decontamination_phase_changed", 456)):
            self.assertIn(f"offset_of!(Events, {name}) == {position}".encode(), new["wire.rs"])
            self.assertIn(f"self.{name}.is_some()".encode(), new["wire.rs"])

    def test_player_leaving_extends_432_with_existing_identity(self):
        old = self.notification_prefix(53)
        current = self.notification_prefix(54)
        check_extension(old, current)
        previous, new = outputs(old), outputs(current)
        # Pins are generated from the pre-Leaving fdcc8f7 schema, not from this projection.
        pinned = {
            "wire.rs": "bcc8c22fe29e1858f56bdb4b758798fc75e8d599026d5e76c8863852bab8d617",
            "Wire.cs": "70a057514392296ead6b2dcc46399378abd4e1956b1f6bf5a529ffff663f28f0",
            "provider.rs": "0d152c8163d82131317e73442531851586785524eeba0f699b0d6d9ae0d18b5d",
            "EventProvider.cs": "db425e10dbbc5bf4ff9ee2ea235d90ae23fd4b70aa1f7914232c317f660e5618",
            "notification_routes.rs": "0928756fc121bba327e91ce0a593d15cdbd82ce9106d93cdf51279555adb01c5",
            "command_wire.rs": "c8a3833dd2d6703f5564aa2a7e35418b9f3b55be001f39cb9620841bcb7c7d78",
            "Commands.g.cs": "4093671bc7fe17c062bab00fb0cf6f97d3185d0d43651913aeb5133843e979e9",
        }
        self.assertEqual({name: hashlib.sha256(value).hexdigest() for name, value in previous.items()}, pinned)
        self.assertIn(b"size_of::<Events>() == 432", previous["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 440", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, player_leaving) == 432", new["wire.rs"])
        self.assertEqual(layout(self.spec["records"]["PlayerIdentityV1"]), ([0, 4, 8, 12, 16], 24, 8))
        self.assertIn(b"*const PlayerIdentityV1) -> i32", new["wire.rs"])
        self.assertIn(b"if (enabled && capacity >= 440) return 440;", new["EventProvider.cs"])
        self.assertIn(b"events.PlayerLeaving = null;", new["EventProvider.cs"])
        self.assertNotIn(b"PlayerLeaving", previous["EventProvider.cs"])

    def test_stock_effect_state_preserves_408_and_has_a_signed_length(self):
        old = self.notification_prefix(50)
        current = self.notification_prefix(51)
        check_extension(old, current)
        new = outputs(current)
        self.assertIn(b"size_of::<Events>() == 408", outputs(old)["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 416", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, effect_state_changed) == 408", new["wire.rs"])
        self.assertIn(b"size_of::<StockEffectStateV1>() == 40", new["wire.rs"])
        self.assertIn(b"offset_of!(StockEffectStateV1, name_bytes) == 32", new["wire.rs"])
        self.assertEqual(self.spec["records"]["StockEffectStateV1"][3], ["i32", "name_bytes"])
        self.assertIn(b"capacity >= 416", new["EventProvider.cs"])

    def test_handcuff_tail_preserves_392_and_uses_raw_cause(self):
        old = self.notification_prefix(48)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(50))
        self.assertIn(b"size_of::<Events>() == 392", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 408", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, player_handcuffed) == 392", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, player_handcuffs_removed) == 400", new["wire.rs"])
        self.assertIn(b"size_of::<HandcuffedPostV1>() == 48", new["wire.rs"])
        self.assertIn(b"size_of::<HandcuffsRemovedPostV1>() == 32", new["wire.rs"])
        self.assertEqual(self.spec["records"]["HandcuffsRemovedPostV1"][1], ["i32", "cause"])
        cut = {"notifications": "PlayerDied", "services": "ResolveCommandSender"}
        for product in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(dict(self.spec, managed_prefix=cut))[product], prior[product])

    def test_player_outcome_tail_preserves_376(self):
        old = self.notification_prefix(46)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(48))
        self.assertIn(b"size_of::<Events>() == 376", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 392", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, role_change_completed) == 376", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, player_died) == 384", new["wire.rs"])
        records = self.spec["records"]
        self.assertEqual(layout(records["RoleChangedV1"], records), ([0, 24, 28, 32, 36], 40, 8))
        self.assertEqual(layout(records["PlayerDiedV1"], records), ([0, 24, 48, 52, 56, 60, 64], 72, 8))
        cut = {"notifications": "CustomEffectRemoved", "services": "ResolveCommandSender"}
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(dict(self.spec, managed_prefix=cut))[name], prior[name])

    def prefix_before_round(self):
        return self.notification_prefix(14)

    def test_player_arrival_is_an_independent_complete_optional_tail(self):
        previous = self.notification_prefix(17)
        check_extension(previous, self.spec)
        arrival = self.notification_prefix(19)
        old, generated = outputs(previous), outputs(arrival)
        self.assertIn(b"size_of::<Events>() == 144", old["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 160", generated["wire.rs"])
        names = ["PlayerAdded", "PlayerJoined"]
        self.assertEqual(self.spec["owner_notification_groups"]["player_arrival"], names)
        self.assertEqual(self.spec["notifications"][17:19], [
            {"name": name, "payload": "PlayerIdentityV1", "required": False,
             "publishes_interest": False} for name in names
        ])
        self.assertEqual(layout(self.spec["records"]["PlayerIdentityV1"]), ([0, 4, 8, 12, 16], 24, 8))
        for name, rust, offset in zip(names, ["player_added", "player_joined"], [144, 152]):
            self.assertIn(f"offset_of!(Events, {rust}) == {offset}".encode(), generated["wire.rs"])
            self.assertIn(f"{rust}: Option<unsafe extern \"C\" fn(*mut c_void, *const PlayerIdentityV1)".encode(),
                          generated["wire.rs"])
            self.assertNotIn(f"{name} = ".encode(), generated["Wire.cs"])
        for last, count, size in [
            ("ItemDropped", 6, 56), ("GeneratorActivationStopped", 11, 96),
            ("LockerToggled", 14, 120), ("RoundRestarted", 17, 144),
        ]:
            with self.subTest(profile=last):
                historical = outputs(self.notification_prefix(count))
                self.assertIn(f"size_of::<Events>() == {size}".encode(), historical["wire.rs"])
                prefix = {"notifications": last, "services": "ResolveCommandSender"}
                # For Rust, compare projected layout and tables, not new routing code.
                self.assertEqual(outputs(managed_view(dict(self.spec, managed_prefix=prefix))),
                                 outputs(managed_view(dict(previous, managed_prefix=prefix))))
                projected = outputs(dict(self.spec, managed_prefix=prefix))
                for filename in ("Wire.cs", "EventProvider.cs"):
                    self.assertEqual(projected[filename], historical[filename])
        for filename in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(generated[filename], old[filename])
        for missing in names:
            partial = copy.deepcopy(self.spec)
            partial["notifications"] = [row for row in partial["notifications"] if row["name"] != missing]
            with self.assertRaises(ValueError):
                validate(partial)

        # Match the production gates structurally; these are not installed-host tests.
        root = Path(__file__).resolve().parents[2]
        host = root / "slforge/greenfield/SLForge.Host.Game"
        advertisement = (host / "Hosting/GetGameEvents.cs").read_text()
        self.assertIn("EventProvider.OfferArrival(ref advertised, "
                      "owner.IsRouteEnabled(GameRouteOptions.Arrival), capacity)", advertisement)
        self.assertIn("nuint bound = 56;", advertisement)
        host_config = (host / "Hosting/GameHost.cs").read_text()
        self.assertIn('ReadRoute("SLFORGE_PRIVATE_PLAYER_ARRIVAL", GameRouteOptions.Arrival)', host_config)
        self.assertIn("Routes = native is null ? GameRouteOptions.None : fullRoutes ? GameRouteOptions.All : CaptureRoutes();", host_config)
        self.assertIn('Environment.GetEnvironmentVariable(variable) == "1" '
                      '? route : GameRouteOptions.None;', host_config)
        startup = (root / "crates/slrusted/src/slforge/greenfield/startup.rs").read_text()
        self.assertIn('let arrival_requested = route_enabled("SLFORGE_PRIVATE_PLAYER_ARRIVAL")', startup)
        self.assertIn("if arrival_requested && !events.has_arrival_offer()", startup)


    def test_scp914_post_is_a_strict_independent_184_byte_tail(self):
        old = self.notification_prefix(19)
        check_extension(old, self.spec)
        rendered = outputs(self.notification_prefix(22))
        prior = outputs(old)
        wire = rendered["wire.rs"]
        names = ["Scp914Activated", "Scp914KnobChanged", "Scp914CycleCompleted"]
        self.assertEqual(self.spec["owner_notification_groups"]["scp914_post"], names)
        self.assertIn(b"size_of::<Events>() == 184", wire)
        self.assertEqual(self.spec["notifications"][19:22], [
            {"name": name, "payload": name, "required": False, "publishes_interest": False}
            for name in names])
        for name, field, slot, offsets in zip(names,
                ["scp914_activated", "scp914_knob_changed", "scp914_cycle_completed"],
                [160, 168, 176], [[0, 4, 8, 12, 16, 24], [0, 4, 8, 12, 16, 24, 28],
                                  [0, 4, 8, 12, 16, 24, 28]]):
            self.assertIn(f"offset_of!(Events, {field}) == {slot}".encode(), wire)
            self.assertEqual(layout(self.spec["records"][name]), (offsets, 32, 8))
            self.assertIn(f"{field}: Option<unsafe extern \"C\" fn(*mut c_void, *const {name})".encode(), wire)
            self.assertNotIn(f"{name} = ".encode(), rendered["Wire.cs"])
            for modification in ("omit", "interest"):
                bad = copy.deepcopy(self.spec)
                row = next(r for r in bad["notifications"] if r["name"] == name)
                if modification == "omit":
                    bad["notifications"].remove(row)
                else:
                    row["publishes_interest"] = True
                with self.assertRaises(ValueError):
                    validate(bad)
        for last in ("TrySealEmptyRoster", "BeforeDamage", "ItemDropped", "GeneratorActivationStopped",
                     "LockerToggled", "RoundRestarted", "PlayerJoined"):
            prefix = {"notifications": last, "services": "ResolveCommandSender"}
            self.assertEqual(outputs(managed_view(dict(old, managed_prefix=prefix))),
                             outputs(managed_view(dict(self.spec, managed_prefix=prefix))))
        for filename in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(rendered[filename], prior[filename])
        host = Path(__file__).resolve().parents[2] / "slforge/greenfield/SLForge.Host.Game"
        advert = (host / "Hosting/GetGameEvents.cs").read_text()
        self.assertIn("EventProvider.OfferScp914Post(ref advertised, "
                      "owner.IsRouteEnabled(GameRouteOptions.Scp914Post), capacity)", advert)
        for name in names:
            self.assertIn(f"events.{name} = null;".encode(), rendered["EventProvider.cs"])
        ingress = (host / "Events/Scp/Scp914PostIngress.cs").read_text()
        self.assertEqual(ingress.count("nullable: false"), 2)
        self.assertEqual(ingress.count("nullable: true"), 1)
        self.assertIn("connection == -1 && net == 0 && player == 0 && incarnation == 0", ingress)
        startup = (host.parents[2] / "crates/slrusted/src/slforge/greenfield/startup.rs").read_text()
        gate = startup.split("if scp914_requested &&", 1)[1].split("return Err", 1)[0]
        self.assertIn("!events.has_scp914_post_offer()", gate)
        gate = wire.decode().split("fn has_scp914_post_offer", 1)[1].split("}", 1)[0]
        self.assertIn("self.bytes >= 184", gate)
        for name in ("scp914_activated", "scp914_knob_changed", "scp914_cycle_completed"):
            self.assertIn(f"self.{name}.is_some()", gate)
        self.assertLess(startup.index("if scp914_requested &&"), startup.index("events::subscribe_scp914_post"))

    def test_item_lifecycle_232_offer_preserves_all_historical_profiles(self):
        old = self.notification_prefix(22)
        check_extension(old, self.spec)
        rendered = outputs(self.notification_prefix(28))
        rows = [("ItemUseStarted", "item_use_started"), ("ItemUseActivated", "item_use_activated"),
                ("ItemUseCancelled", "item_use_cancelled"), ("ReloadStarted", "reload_started"),
                ("ReloadCompleted", "reload_completed"), ("ReloadCancelled", "reload_cancelled")]
        names = [name for name, _ in rows]
        self.assertEqual(self.spec["event_offers"]["ItemLifecyclePost"], names)
        self.assertEqual(self.spec["notifications"][22:28], [
            {"name": name, "payload": "ItemUsePostV1" if i < 3 else "ReloadPostV1",
             "required": False, "publishes_interest": False} for i, name in enumerate(names)])
        self.assertEqual(layout(self.spec["records"]["ItemUsePostV1"]), ([0, 4, 8, 12, 16, 24, 28], 32, 8))
        self.assertEqual(layout(self.spec["records"]["ReloadPostV1"]), ([0, 4, 8, 12, 16, 24, 28, 32, 36], 40, 8))
        self.assertIn(b"size_of::<Events>() == 232", rendered["wire.rs"])
        for i, (name, field) in enumerate(rows):
            self.assertIn(f"offset_of!(Events, {field}) == {184 + i * 8}".encode(), rendered["wire.rs"])
            self.assertNotIn(f"{name} = ".encode(), rendered["Wire.cs"])
            bad = copy.deepcopy(self.spec)
            bad["event_offers"]["ItemLifecyclePost"].remove(name)
            with self.assertRaises(ValueError):
                validate(bad)
        for last in ("TrySealEmptyRoster", "BeforeDamage", "ItemDropped", "GeneratorActivationStopped",
                     "LockerToggled", "RoundRestarted", "PlayerJoined", "Scp914CycleCompleted"):
            prefix = {"notifications": last, "services": "ResolveCommandSender"}
            self.assertEqual(outputs(managed_view(dict(old, managed_prefix=prefix))),
                             outputs(managed_view(dict(self.spec, managed_prefix=prefix))))
        for filename in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(rendered[filename], outputs(old)[filename])

    def test_completed_tail_has_two_borrows_and_no_new_interest(self):
        old = self.notification_prefix(35)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(36))
        self.assertIn(b"size_of::<Events>() == 288", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 296", new["wire.rs"])
        self.assertIn(b"offset_of!(Events, item_use_completed) == 288", new["wire.rs"])
        self.assertIn(b"*const ItemUseCompletedV1, *const u8, *const u8) -> i32", new["wire.rs"])
        self.assertIn(b"nint, ItemUseCompletedV1*, byte*, byte*, int> ItemUseCompleted", new["Wire.cs"])
        self.assertEqual(layout(self.spec["records"]["ItemUseCompletedV1"]),
                         ([0, 4, 8, 12, 16, 24, 28, 32, 40, 48, 52], 56, 8))
        self.assertNotIn(b"ItemUseCompleted = 35", new["Wire.cs"])
        for f in ("command_wire.rs", "Commands.g.cs", "provider.rs"):
            self.assertEqual(prior[f], new[f])
        for key in ("required", "publishes_interest"):
            bad = copy.deepcopy(self.spec)
            bad["notifications"][-1][key] = True
            with self.assertRaises(ValueError):
                validate(bad)

    def test_inventory_state_post_preserves_264_and_uses_owned_scalar_rows(self):
        old = self.notification_prefix(32)
        check_extension(old, self.spec)
        prior, new = outputs(old), outputs(self.notification_prefix(35))
        self.assertIn(b"size_of::<Events>() == 264", prior["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 288", new["wire.rs"])
        for event, slot, payload in (
            ("ItemSelected", "item_selected", "ItemSelectedPostV1"),
            ("ItemRemoved", "item_removed", "ItemRemovedPostV1"),
            ("AttachmentChanged", "attachment_changed", "AttachmentChangedPostV1"),
        ):
            offset = {"ItemSelected": 264, "ItemRemoved": 272, "AttachmentChanged": 280}[event]
            self.assertIn(f"offset_of!(Events, {slot}) == {offset}".encode(), new["wire.rs"])
            self.assertEqual(layout(self.spec["records"][payload]), ([0, 4, 8, 12, 16, 24, 28, 32, 36], 40, 8))
            self.assertNotIn(f"{event} = ".encode(), new["Wire.cs"])
            bad = copy.deepcopy(self.spec)
            bad["event_offers"]["InventoryStatePost"].remove(event)
            with self.assertRaises(ValueError):
                validate(bad)
        previous = dict(self.spec, managed_prefix={"notifications": "ConnectionOpening", "services": "ResolveCommandSender"})
        for f in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(new[f], prior[f])
        for f in ("Wire.cs", "EventProvider.cs"):
            # Scope-specific provider guard helpers are intentionally absent from a projection.
            self.assertEqual(outputs(previous)[f], outputs(dict(old, managed_prefix=previous["managed_prefix"]))[f])

    def test_connection_opening_reserves_one_staged_tail(self):
        old = self.notification_prefix(31)
        check_extension(old, self.spec)
        generated = outputs(self.notification_prefix(32))
        self.assertIn(b"size_of::<Events>() == 264", generated["wire.rs"])
        self.assertIn(b"offset_of!(Events, connection_opening) == 256", generated["wire.rs"])
        self.assertIn(b"*const ConnectionOpeningInput, *mut ConnectionOpeningProposal", generated["wire.rs"])
        self.assertIn(b"ConnectionOpening = null,", generated["EventProvider.cs"])
        old_wire = outputs(old)
        prefix = {"notifications": "PocketDimensionFailed", "services": "ResolveCommandSender"}
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(dict(self.spec, managed_prefix=prefix))[name], old_wire[name])

    def test_pocket_post_offer_preserves_all_existing_views(self):
        old = self.notification_prefix(28)
        check_extension(old, self.spec)
        rendered = outputs(self.notification_prefix(31))
        names = ["PocketDimensionCaptured", "PocketDimensionEscaped", "PocketDimensionFailed"]
        self.assertEqual(self.spec["event_offers"]["PocketPost"], names)
        self.assertEqual(self.spec["owner_notification_groups"]["pocket_post"], names)
        self.assertEqual(self.spec["records"]["PocketCapturePostV1"],
                         [["PlayerIdentityV1", "victim"], ["PlayerIdentityV1", "attacker"]])
        self.assertIn(b"size_of::<PocketCapturePostV1>() == 48", rendered["wire.rs"])
        self.assertIn(b"align_of::<PocketCapturePostV1>() == 8", rendered["wire.rs"])
        self.assertIn(b"offset_of!(PocketCapturePostV1, attacker) == 24", rendered["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 256", rendered["wire.rs"])
        for i, (name, field, payload) in enumerate(zip(names,
                ["pocket_dimension_captured", "pocket_dimension_escaped", "pocket_dimension_failed"],
                ["PocketCapturePostV1", "PlayerIdentityV1", "PlayerIdentityV1"])):
            self.assertEqual(self.spec["notifications"][28 + i],
                {"name": name, "payload": payload, "required": False, "publishes_interest": False})
            self.assertIn(f"offset_of!(Events, {field}) == {232 + 8*i}".encode(), rendered["wire.rs"])
            self.assertNotIn(f"{name} = ".encode(), rendered["Wire.cs"])
            bad = copy.deepcopy(self.spec)
            bad["event_offers"]["PocketPost"].remove(name)
            with self.assertRaises(ValueError):
                validate(bad)
        for last in ("TrySealEmptyRoster", "BeforeDamage", "ItemDropped", "GeneratorActivationStopped",
                    "LockerToggled", "RoundRestarted", "PlayerJoined", "Scp914CycleCompleted", "ReloadCancelled"):
            prefix = {"notifications": last, "services": "ResolveCommandSender"}
            self.assertEqual(outputs(managed_view(dict(old, managed_prefix=prefix))),
                             outputs(managed_view(dict(self.spec, managed_prefix=prefix))))
        for filename in ("provider.rs", "command_wire.rs", "Commands.g.cs"):
            self.assertEqual(rendered[filename], outputs(old)[filename])

    def test_round_tail_has_two_typed_rows_and_a_nonproof_owner_signal(self):
        old = self.prefix_before_round()
        round_spec = self.notification_prefix(17)
        check_extension(old, round_spec)
        generated = outputs(round_spec)
        wire = generated["wire.rs"]
        self.assertIn(b"size_of::<Events>() == 144", wire)
        for name, pos in [("round_started", 120), ("round_ended", 128), ("round_restarted", 136)]:
            self.assertIn(f"offset_of!(Events, {name}) == {pos}".encode(), wire)
        self.assertIn(b"round_restarted: Option<unsafe extern \"C\" fn(*mut c_void) -> i32>", wire)
        self.assertNotIn(b"struct RoundRestarted", wire)
        self.assertNotIn(b"RoundRestarted = 16", wire)
        self.assertIn(b"RoundRestarted, round_restarted, publish_round_restarted;", generated["notification_routes.rs"])
        self.assertEqual(generated["provider.rs"], outputs(old)["provider.rs"])
        for filename in ("command_wire.rs", "Commands.g.cs"):
            self.assertEqual(generated[filename], outputs(old)[filename])
        projection = dict(self.spec, managed_prefix={"notifications": "LockerToggled",
                                                     "services": "ResolveCommandSender"})
        for filename in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(projection)[filename], outputs(old)[filename])
        bad = copy.deepcopy(round_spec)
        bad["notifications"][-1]["required"] = True
        with self.assertRaisesRegex(ValueError, "owner-only notification"):
            validate(bad)

    def prefix_before_facility(self):
        return self.notification_prefix(11)

    def test_facility_tail_keeps_order_layout_and_interest_unchanged(self):
        old = self.prefix_before_facility()
        check_extension(old, self.spec)
        historical = self.prefix_before_round()
        output = outputs(historical)
        self.assertIn(b"size_of::<Events>() == 120", output["wire.rs"])
        self.assertEqual(self.spec["owner_notification_groups"]["facility_cohort"],
                         ["DoorInteracted", "ElevatorUsed", "LockerToggled"])
        for name, rust, slot, offsets, size in [
            ("DoorInteracted", "door_interacted", 96, [0,4,8,16,24,28,32], 40),
            ("ElevatorUsed", "elevator_used", 104, [0,4,8,16,24,28], 32),
            ("LockerToggled", "locker_toggled", 112, [0,4,8,16,24,28,32,36], 40),
        ]:
            self.assertEqual(layout(self.spec["records"][name]), (offsets, size, 8))
            self.assertIn(f"offset_of!(Events, {rust}) == {slot}".encode(), output["wire.rs"])
            self.assertNotIn(f"{name} = ".encode(), output["Wire.cs"])
        prefix = dict(self.spec, managed_prefix={"notifications": "GeneratorActivationStopped",
                                                 "services": "ResolveCommandSender"})
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(prefix)[name], outputs(old)[name])

    def prefix_before_generators(self):
        return self.notification_prefix(6)

    def test_generator_group_is_typed_append_only_and_not_published_interest(self):
        old = self.prefix_before_generators()
        historical = self.prefix_before_facility()
        check_extension(old, self.spec)
        generated, previous = outputs(historical), outputs(old)
        prefix = dict(self.spec, managed_prefix={"notifications": "ItemDropped", "services": "ResolveCommandSender"})
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(prefix)[name], previous[name])
        self.assertEqual(generated["provider.rs"], previous["provider.rs"])
        self.assertIn(b"size_of::<Events>() == 96", generated["wire.rs"])
        route_names = ("GeneratorStarted", "GeneratorEngaged", "GeneratorUnlocked",
                       "GeneratorDoorToggled", "GeneratorActivationStopped")
        self.assertEqual(tuple(row["name"] for row in historical["notifications"][6:]), route_names)
        for row, name, pos in zip(historical["notifications"][6:], route_names, range(56, 97, 8)):
            self.assertEqual(row, {"name": name, "payload": name, "required": False, "publishes_interest": False})
            self.assertIn(f"*const {name}) -> i32".encode(), generated["wire.rs"])
            self.assertIn(f"== {pos});".encode(), generated["wire.rs"])
            self.assertNotIn(f"{name} = ".encode(), generated["Wire.cs"])
        for invalid in (True, None, 0):
            changed = copy.deepcopy(self.spec)
            changed["notifications"][10]["publishes_interest"] = invalid
            with self.assertRaisesRegex(ValueError, "non-publishing notification"):
                validate(changed)

    def test_generated_owner_glue_keeps_frozen_abi_and_managed_producer_bytes(self):
        # Exact byte digests from b6c4776 before introducing the Rust-only shell generator.
        frozen = {
            "wire.rs": "e67ef7a5d03c9baf7dd5f37d013602c6b82927722cef373c41ca2ce836f5ff76",
            "provider.rs": "2a429a83fc88aa7d4d7be6a512b5dc07322238ace26cb118d7058f58c5dd6f3f",
            "Wire.cs": "fc3f7c58ca7b0cd048649f90913759238e124592f31feaafea747b7ea3469ae6",
            "EventProvider.cs": "59ada0682c78aa070fb2c03355d7300a12d4e87b665571991308b84333eb04db",
        }
        historical = self.prefix_before_facility()
        historical = managed_view(dict(historical, managed_prefix={
            "notifications": "GeneratorActivationStopped", "services": "SetEventInterestWord"
        }))
        historical["owner_notification_groups"] = {
            "generator_cohort": self.spec["owner_notification_groups"]["generator_cohort"]
        }
        historical.pop("event_offers", None)  # Original frozen generator predates cold offer glue.
        original = copy.deepcopy(historical)
        del original["owner_notification_groups"]
        check_extension(original, self.spec)
        with_glue, without_glue = outputs(historical), outputs(original)
        self.assertEqual(set(with_glue) - set(without_glue), {"notification_routes.rs"})
        for name, digest in frozen.items():
            self.assertEqual(with_glue[name], without_glue[name])
            self.assertEqual(hashlib.sha256(with_glue[name]).hexdigest(), digest)
        lines = with_glue["notification_routes.rs"].decode().splitlines()
        self.assertIn("owner_notification_group! { subscribe_generator_cohort;", lines)
        slots = self.spec["owner_notification_groups"]["generator_cohort"]
        self.assertEqual([line.split(",")[0].strip() for line in lines[2:-1]], slots)
        self.assertEqual(with_glue, outputs(copy.deepcopy(historical)))

    def test_owner_glue_fails_closed_before_generating_unreviewed_order_or_shape(self):
        def changed(names):
            spec = copy.deepcopy(self.spec)
            spec["owner_notification_groups"]["generator_cohort"] = names
            return spec

        rows = self.spec["owner_notification_groups"]["generator_cohort"]
        for names, error in [
            (["NotAssigned"], "unknown or duplicate"),
            (["BeforeDamage"], "optional non-interest"),
            (["ItemPickedUp"], "optional non-interest"),
            (["ItemDropped"], "optional non-interest"),
            ([rows[0], rows[0]], "unknown or duplicate"),
            ([rows[0], rows[2]], "contiguous wire order"),
            (list(reversed(rows)), "contiguous wire order"),
            (["GeneratorStarted();"], "unknown or duplicate"),
            ([], "group members"),
        ]:
            with self.subTest(names=names), self.assertRaisesRegex(ValueError, error):
                outputs(changed(names))
        duplicate = copy.deepcopy(self.spec)
        duplicate["owner_notification_groups"]["other_group"] = rows[:1]
        with self.assertRaisesRegex(ValueError, "unknown or duplicate"):
            outputs(duplicate)
        invalid_group = copy.deepcopy(self.spec)
        invalid_group["owner_notification_groups"] = {"../start": rows}
        with self.assertRaisesRegex(ValueError, "group name"):
            outputs(invalid_group)

    def test_existing_payload_cannot_change_even_at_same_width(self):
        edit = copy.deepcopy(self.spec)
        edit["records"]["ItemPickedUp"][0][0] = "u32"
        with self.assertRaisesRegex(ValueError, "changed published record"):
            check_extension(self.spec, edit)

    def test_optional_tail_vs_new_required_slot(self):
        edit = copy.deepcopy(self.spec)
        row = {"name": "PickupCopy", "payload": "ItemPickedUp", "required": False}
        edit["notifications"].append(row)
        check_extension(self.spec, edit)
        row["required"] = True
        with self.assertRaisesRegex(ValueError, "new required"):
            check_extension(self.spec, edit)

    def test_mutation_of_existing_slot_is_not_optional_extension(self):
        edit = copy.deepcopy(self.spec)
        edit["notifications"][0]["required"] = False
        with self.assertRaisesRegex(ValueError, "changed published"):
            check_extension(self.spec, edit)

    def test_duplicate_slot_and_unbounded_fields_are_rejected(self):
        edit = copy.deepcopy(self.spec)
        edit["notifications"].append(edit["notifications"][0])
        with self.assertRaisesRegex(ValueError, "slot"):
            validate(edit)
        edit = copy.deepcopy(self.spec)
        edit["records"]["ItemPickedUp"][0][0] = "void*"
        with self.assertRaisesRegex(ValueError, "field"):
            validate(edit)

    def test_derived_identifier_collisions_are_rejected(self):
        for name in ("Events", "Services", "ReadStatus", "DecisionStatus", "Self", "Option", "LayoutKind", "InterestStatus", "EventSlot"):
            edit = copy.deepcopy(self.spec)
            edit["records"][name] = [["u32", "value"]]
            with self.assertRaisesRegex(ValueError, "record"):
                validate(edit)
        for name in ("HasRequired", "ContractMajor", "GameIngress", "Type", "EventSlot"):
            edit = copy.deepcopy(self.spec)
            edit["notifications"][0]["name"] = name
            with self.assertRaisesRegex(ValueError, "slot"):
                validate(edit)
        for field in ("type", "ref", "match", "item_picked_up"):
            edit = copy.deepcopy(self.spec)
            edit["records"]["ItemPickedUp"][0][1] = field
            with self.assertRaisesRegex(ValueError, "reserved field"):
                validate(edit)

    def test_published_error_status_numbers_cannot_be_reinterpreted(self):
        edit = copy.deepcopy(self.spec)
        edit["statuses"]["ReadStatus"]["Unavailable"] = 17
        with self.assertRaisesRegex(ValueError, "changed published ReadStatus"):
            check_extension(self.spec, edit)
        edit["statuses"]["ReadStatus"]["Unavailable"] = 1
        with self.assertRaisesRegex(ValueError, "duplicate status"):
            validate(edit)

    def test_ads_sequence_cannot_supply_a_new_value_from_old_tail_padding(self):
        changed = copy.deepcopy(self.spec)
        name = "FirearmAdsChanged"
        changed["records"][name].append(["u32", "transition_sequence"])
        before = layout(self.spec["records"][name])
        after = layout(changed["records"][name])
        self.assertEqual(before[1:], (32, 8))
        self.assertEqual(after[1:], before[1:])
        self.assertEqual(after[0][-1], 28)
        with self.assertRaisesRegex(ValueError, "changed published record"):
            check_extension(self.spec, changed)
        changed["major"] = 2
        with self.assertRaisesRegex(ValueError, "different major needs distinct negotiation"):
            check_extension(self.spec, changed)

    def test_cli_checks_compiled_sources_and_never_repairs_drift(self):
        contract = Path(__file__).with_name("wire.json")
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            def run(destination, *flags):
                with patch("sys.argv", ["emit.py", str(contract), str(destination), *flags]):
                    main()

            run(root, "--write")
            run(root, "--check")
            flat = root / "example"
            run(flat, "--flat", "--write")
            self.assertEqual({p.name for p in flat.iterdir()}, set(CONSUMERS))
            for name, consumer in CONSUMERS.items():
                with self.subTest(name=name):
                    target = root / consumer
                    original = (flat / name).read_bytes()
                    self.assertEqual(target.read_bytes(), original)
                    altered = original + b"// changed by a local edit\n"
                    target.write_bytes(altered)
                    with self.assertRaisesRegex(ValueError, "stale " + name):
                        run(root, "--check")
                    self.assertEqual(target.read_bytes(), altered)
                    target.write_bytes(original)

    def test_published_read_prefix_survives_the_new_owner_control(self):
        old = self.prefix_before_generators()
        read = old.pop("services")[0]
        self.assertEqual(read.pop("shape"), "read")
        old["reads"] = [read]
        old["notifications"] = old["notifications"][:2]
        del old["records"]["PlayerHealed"]
        del old["statuses"]["InterestStatus"]
        check_extension(old, self.spec)
        swapped = copy.deepcopy(self.spec)
        swapped["services"].reverse()
        with self.assertRaisesRegex(ValueError, "changed published services prefix"):
            check_extension(old, swapped)
        self.assertEqual(layout(self.spec["records"]["PlayerHealed"]), ([0, 4, 8, 16, 24, 28], 32, 8))

    def test_legacy_read_name_does_not_override_an_explicit_service_shape(self):
        old = copy.deepcopy(self.spec)
        read = old.pop("services")[0]
        read["shape"] = "interest_word"
        old["reads"] = [read]
        with self.assertRaisesRegex(ValueError, "legacy reads must not declare a shape"):
            validate(old)

    def test_managed_view_is_the_same_checked_prefix_not_a_second_schema(self):
        short = dict(self.spec, managed_prefix={"notifications": "FirearmAdsChanged", "services": "TryGetEffectiveViewPosition"})
        view = managed_view(short)
        self.assertEqual([row["name"] for row in view["notifications"]], ["ItemPickedUp", "FirearmAdsChanged"])
        self.assertEqual([row["name"] for row in view["services"]], ["TryGetEffectiveViewPosition"])
        self.assertNotIn("PlayerHealed", view["records"])
        self.assertNotIn("InterestStatus", view["statuses"])
        check_extension(view, self.spec)
        bad = copy.deepcopy(short)
        bad["notifications"][2]["required"] = True
        with self.assertRaisesRegex(ValueError, "new required"):
            outputs(bad)
        bad = copy.deepcopy(short)
        bad["managed_prefix"]["services"] = "misspelled endpoint"
        with self.assertRaisesRegex(ValueError, "unknown managed prefix"):
            outputs(bad)

    def test_cold_proof_is_optional_immutable_and_not_an_event_interest_bit(self):
        published = self.prefix_before_generators()
        published["notifications"] = published["notifications"][:4]
        before = copy.deepcopy(published)
        proof = before["notifications"].pop()
        self.assertEqual((proof["name"], proof["marker"]), ("TrySealEmptyRoster", "0x53454D50"))
        check_extension(before, published)
        self.assertEqual(outputs(before)["provider.rs"], outputs(self.spec)["provider.rs"])
        self.assertNotIn(b"TrySealEmptyRoster = 3", outputs(self.spec)["wire.rs"])
        self.assertNotIn(b"TrySealEmptyRoster = 3", outputs(self.spec)["Wire.cs"])
        changed = copy.deepcopy(published)
        changed["notifications"][-1]["marker"] = "0x50455246"
        with self.assertRaisesRegex(ValueError, "changed published notifications prefix"):
            check_extension(published, changed)
        for marker in ("0x00000000", "0x00000001", "0xFFFFFFFF"):
            changed["notifications"][-1]["marker"] = marker
            with self.assertRaisesRegex(ValueError, "owner proof marker"):
                outputs(changed)
        required = copy.deepcopy(published)
        required["notifications"][-1]["required"] = True
        with self.assertRaisesRegex(ValueError, "owner proof must be optional"):
            outputs(required)

    def test_staged_decision_preserves_old_prefix_and_has_no_default_registration(self):
        old = self.prefix_before_generators()
        del old["records"]["ItemDropped"]
        old["notifications"] = old["notifications"][:5]
        row = old["notifications"].pop()
        self.assertEqual(row, {"name": "BeforeDamage", "shape": "staged_decision",
                               "input": "BeforeDamageInput", "proposal": "BeforeDamageProposal", "required": False})
        for key in ("input", "proposal"):
            del old["records"][row[key]]
        del old["statuses"]["DecisionStatus"]
        check_extension(old, self.spec)
        prefix = dict(self.spec, managed_prefix={"notifications": "TrySealEmptyRoster", "services": "SetEventInterestWord"})
        old["managed_prefix"] = prefix["managed_prefix"]
        generated, previous = outputs(self.spec), outputs(managed_view(old))
        self.assertEqual(outputs(managed_view(prefix))["provider.rs"], previous["provider.rs"])
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(prefix)[name], previous[name])
        self.assertEqual(self.spec["statuses"]["DecisionStatus"], {"Ok": 0, "InvalidInput": 1, "HostError": 2})
        self.assertEqual(layout(self.spec["records"]["BeforeDamageInput"]),
                         ([0, 8, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60], 64, 8))
        self.assertEqual(layout(self.spec["records"]["BeforeDamageProposal"]), ([0, 8], 16, 8))
        self.assertIn(b"*const BeforeDamageInput, *mut BeforeDamageProposal) -> i32", generated["wire.rs"])
        self.assertIn(b"Events, before_damage) == 40", generated["wire.rs"])
        self.assertIn(b"nint, BeforeDamageInput*, BeforeDamageProposal*, int> BeforeDamage", generated["Wire.cs"])
        self.assertIn(b"BeforeDamage = null,", generated["EventProvider.cs"])
        self.assertNotIn(b"BeforeDamage = 4", generated["wire.rs"])
        self.assertNotIn(b"BeforeDamage = 4", generated["Wire.cs"])
        changed = copy.deepcopy(self.spec)
        changed["notifications"].insert(3, changed["notifications"].pop(4))
        with self.assertRaisesRegex(ValueError, "changed published notifications prefix"):
            check_extension(old, changed)

    def test_staged_decision_rejects_required_or_aliased_records_and_missing_status(self):
        for key, value, error in [
            ("required", True, "staged decision must be optional"),
            ("proposal", "BeforeDamageInput", "distinct input and proposal"),
            ("proposal", "Unpublished", "signature of BeforeDamage"),
        ]:
            with self.subTest(key=key, value=value):
                changed = copy.deepcopy(self.spec)
                changed["notifications"][4][key] = value
                with self.assertRaisesRegex(ValueError, error):
                    validate(changed)
        changed = copy.deepcopy(self.spec)
        del changed["statuses"]["DecisionStatus"]
        with self.assertRaisesRegex(ValueError, "needs DecisionStatus"):
            validate(changed)

    def test_drop_extends_the_staged_decision_without_reusing_its_ordinal(self):
        historical = self.prefix_before_generators()
        old = copy.deepcopy(historical)
        self.assertEqual(old["notifications"].pop()["name"], "ItemDropped")
        del old["records"]["ItemDropped"]
        check_extension(old, historical)
        output = outputs(historical)
        self.assertIn(b"Events, before_damage) == 40", output["wire.rs"])
        self.assertIn(b"Events, item_dropped) == 48", output["wire.rs"])
        self.assertIn(b"size_of::<Events>() == 56", output["wire.rs"])
        self.assertIn(b"BeforeDamage = null,", output["EventProvider.cs"])
        self.assertIn(b"ItemDropped = &GameIngress.ItemDropped,", output["EventProvider.cs"])

    def test_scoped_read_rows_and_published_prefix(self):
        old = copy.deepcopy(self.spec)
        old["services"] = old["services"][:2]
        for name in ("RosterRow", "RoomRow", "DoorRow", "PickupRow", "Vec4f"):
            del old["records"][name]
        del old["statuses"]["ReadStatus"]["HostError"]
        check_extension(old, self.spec)
        frozen = dict(self.spec, managed_prefix={"notifications": "GeneratorActivationStopped",
                                                "services": "SetEventInterestWord"})
        # The old table and its generated managed binder stay byte-identical.
        frozen_outputs = outputs(frozen)
        old_view = dict(old, managed_prefix=frozen["managed_prefix"])
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(frozen_outputs[name], outputs(old_view)[name])
        self.assertIn(b"size_of::<Services>() == 24", outputs(old)["wire.rs"])
        list_prefix = managed_view(dict(self.spec, managed_prefix={
            "notifications": "LockerToggled", "services": "ListPickups"
        }))
        self.assertIn(b"size_of::<Services>() == 56", outputs(list_prefix)["wire.rs"])
        self.assertIn(b"size_of::<Services>() == 64", outputs(self.spec)["wire.rs"])
        self.assertEqual([x["name"] for x in managed_view(frozen)["services"]],
                         ["TryGetEffectiveViewPosition", "SetEventInterestWord"])
        records = self.spec["records"]
        for name, size, align in (("RosterRow", 16, 4), ("RoomRow", 40, 8),
                                  ("DoorRow", 44, 4), ("PickupRow", 52, 4)):
            self.assertEqual(layout(records[name], records)[1:], (size, align))
        generated = outputs(self.spec)
        for name, offset in (("list_player_roster", 24), ("list_rooms", 32),
                             ("list_doors", 40), ("list_pickups", 48)):
            self.assertIn(f"Services, {name}) == {offset}".encode(), generated["wire.rs"])
        self.assertIn(b"*mut RosterRow, i32, *mut i32) -> i32", generated["wire.rs"])
        self.assertIn(b"nint, RosterRow*, int, int*, int> ListPlayerRoster", generated["Wire.cs"])
        view = dict(self.spec, managed_prefix={"notifications": "ItemDropped", "services": "ListPlayerRoster"})
        self.assertIn(b"ListPlayerRoster", outputs(view)["Wire.cs"])
        self.assertNotIn(b"ListRooms", outputs(view)["Wire.cs"])
        bad = copy.deepcopy(self.spec)
        bad["records"]["RosterRow"][0][0] = "RosterRow"
        with self.assertRaisesRegex(ValueError, "field RosterRow.handle"):
            validate(bad)

    def test_pinned_outputs_match_the_contract(self):
        root = Path(__file__).resolve().parents[2]
        generated = outputs(self.spec)
        self.assertEqual(set(generated), set(CONSUMERS))
        for name, data in generated.items():
            self.assertEqual((root / CONSUMERS[name]).read_bytes(), data, name)


if __name__ == "__main__":
    unittest.main()
