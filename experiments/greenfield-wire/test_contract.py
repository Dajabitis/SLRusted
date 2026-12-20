"""Source fixtures for the typed wire casebook. No compiler or system SDK required."""
import copy
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from emit import CONSUMERS, check_extension, layout, main, managed_view, outputs, read, validate


class ContractTest(unittest.TestCase):
    def setUp(self):
        self.spec = read(Path(__file__).with_name("wire.json"))

    def prefix_before_generators(self):
        old = copy.deepcopy(self.spec)
        for row in old["notifications"][6:]:
            del old["records"][row["payload"]]
        old["notifications"] = old["notifications"][:6]
        return old

    def test_generator_group_is_typed_append_only_and_not_published_interest(self):
        old = self.prefix_before_generators()
        check_extension(old, self.spec)
        generated, previous = outputs(self.spec), outputs(old)
        prefix = dict(self.spec, managed_prefix={"notifications": "ItemDropped", "services": "ListPickups"})
        for name in ("Wire.cs", "EventProvider.cs"):
            self.assertEqual(outputs(prefix)[name], previous[name])
        self.assertEqual(generated["provider.rs"], previous["provider.rs"])
        self.assertIn(b"size_of::<Events>() == 96", generated["wire.rs"])
        route_names = ("GeneratorStarted", "GeneratorEngaged", "GeneratorUnlocked",
                       "GeneratorDoorToggled", "GeneratorActivationStopped")
        self.assertEqual(tuple(row["name"] for row in self.spec["notifications"][6:]), route_names)
        for row, name, pos in zip(self.spec["notifications"][6:], route_names, range(56, 97, 8)):
            self.assertEqual(row, {"name": name, "payload": name, "required": False, "publishes_interest": False})
            self.assertIn(f"*const {name}) -> i32".encode(), generated["wire.rs"])
            self.assertIn(f"== {pos});".encode(), generated["wire.rs"])
            self.assertNotIn(f"{name} = ".encode(), generated["Wire.cs"])
        for invalid in (True, None, 0):
            changed = copy.deepcopy(self.spec)
            changed["notifications"][-1]["publishes_interest"] = invalid
            with self.assertRaisesRegex(ValueError, "non-publishing notification"):
                validate(changed)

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
        old = copy.deepcopy(self.spec)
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
        published = copy.deepcopy(self.spec)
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
        self.assertIn(b"size_of::<Services>() == 56", outputs(self.spec)["wire.rs"])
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
