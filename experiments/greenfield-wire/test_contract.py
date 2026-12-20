"""Source fixtures for the scalar-only wire casebook. No compiler or system SDK required."""
import copy
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from emit import CONSUMERS, check_extension, layout, main, outputs, read, validate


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
        for name in ("Events", "Services", "ReadStatus", "Self", "Option", "LayoutKind"):
            edit = copy.deepcopy(self.spec)
            edit["records"][name] = [["u32", "value"]]
            with self.assertRaisesRegex(ValueError, "record"):
                validate(edit)
        for name in ("HasRequired", "ContractMajor", "GameIngress", "Type"):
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
            target = root / CONSUMERS["wire.rs"]
            self.assertEqual(target.read_bytes(), (flat / "wire.rs").read_bytes())
            altered = target.read_bytes() + b"// changed by a local edit\n"
            target.write_bytes(altered)
            with self.assertRaisesRegex(ValueError, "stale wire.rs"):
                run(root, "--check")
            self.assertEqual(target.read_bytes(), altered)

    def test_pinned_outputs_match_the_contract(self):
        root = Path(__file__).resolve().parents[2]
        generated = outputs(self.spec)
        self.assertEqual(set(generated), set(CONSUMERS))
        for name, data in generated.items():
            self.assertEqual((root / CONSUMERS[name]).read_bytes(), data, name)


if __name__ == "__main__":
    unittest.main()
