"""Source fixtures for the scalar-only wire casebook. No compiler or system SDK required."""
import copy
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from emit import CONSUMERS, check_extension, layout, main, managed_view, outputs, read, validate


class ContractTest(unittest.TestCase):
    def setUp(self):
        self.spec = read(Path(__file__).with_name("wire.json"))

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
        for name in ("Events", "Services", "ReadStatus", "Self", "Option", "LayoutKind", "InterestStatus", "EventSlot"):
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
        before = copy.deepcopy(self.spec)
        proof = before["notifications"].pop()
        self.assertEqual((proof["name"], proof["marker"]), ("TrySealEmptyRoster", "0x53454D50"))
        check_extension(before, self.spec)
        self.assertEqual(outputs(before)["provider.rs"], outputs(self.spec)["provider.rs"])
        self.assertNotIn(b"TrySealEmptyRoster = 3", outputs(self.spec)["wire.rs"])
        self.assertNotIn(b"TrySealEmptyRoster = 3", outputs(self.spec)["Wire.cs"])
        changed = copy.deepcopy(self.spec)
        changed["notifications"][-1]["marker"] = "0x50455246"
        with self.assertRaisesRegex(ValueError, "changed published notifications prefix"):
            check_extension(self.spec, changed)
        for marker in ("0x00000000", "0x00000001", "0xFFFFFFFF"):
            changed["notifications"][-1]["marker"] = marker
            with self.assertRaisesRegex(ValueError, "owner proof marker"):
                outputs(changed)
        required = copy.deepcopy(self.spec)
        required["notifications"][-1]["required"] = True
        with self.assertRaisesRegex(ValueError, "owner proof must be optional"):
            outputs(required)

    def test_pinned_outputs_match_the_contract(self):
        root = Path(__file__).resolve().parents[2]
        generated = outputs(self.spec)
        self.assertEqual(set(generated), set(CONSUMERS))
        for name, data in generated.items():
            self.assertEqual((root / CONSUMERS[name]).read_bytes(), data, name)


if __name__ == "__main__":
    unittest.main()
