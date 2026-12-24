"""Synthetic scorer controls; no native process or real game fixture is used."""
import json
from pathlib import Path
import unittest

import verify_item_drop_boot as drop
import verify_item_pickup_boot as pickup


class EmptyRosterReceipts(unittest.TestCase):
    def fixture(self, route):
        event = dict(connection_id=1, net_id=2, player_id=3, incarnation=4,
                     serial=5, item_type=6, pickup_net_id=7)
        if route == "PICKUP":
            event.update(source=0, from_locker=False)
        else:
            event.update(reason=0)
        receipt = dict(case="green-empty", managed_route_at_start=False,
                       managed_calls=0, native_before_stop=event,
                       native_after_stop=dict(event, serial=8, pickup_net_id=9),
                       quantity_before_stop=1, quantity_after_stop=1)
        prefix = ["SLForge: started: 0 active, 0 refused.",
                  "SLForge: greenfield startup complete; managed routes: 1 registered, empty roster sealed"]
        if route == "DROP":
            prefix += ["SLFORGE_DROP_BOUNDARY:first-owner-tick-begin",
                       "SLFORGE_DROP_BOUNDARY:first-owner-tick-end"]
        suffix = ["SLForge: greenfield shutdown acknowledged", "test result: ok. 1 passed;"]
        return receipt, prefix, suffix

    def check(self, module, route, receipt, prefix, suffix, code=0):
        output = "\n".join(prefix + suffix + [f"SLFORGE_ITEM_{route}_BOOT={json.dumps(receipt)}"])
        return module.score_output(output, code, "green-empty", False, "a" * 64, Path("synthetic"))

    def test_exact_empty_receipt(self):
        for module, route in [(pickup, "PICKUP"), (drop, "DROP")]:
            with self.subTest(route=route):
                receipt, prefix, suffix = self.fixture(route)
                self.assertEqual(self.check(module, route, receipt, prefix, suffix)["managed_order"], [])

    def test_reject_route_cost_callback_shutdown_and_stimulus_defects(self):
        for module, route in [(pickup, "PICKUP"), (drop, "DROP")]:
            for field, value in [("managed_route_at_start", True), ("managed_route_at_start", 0),
                                 ("managed_calls", 1), ("managed_calls", False),
                                 ("quantity_after_stop", 0), ("quantity_before_stop", 0)]:
                with self.subTest(route=route, field=field, value=value):
                    receipt, prefix, suffix = self.fixture(route)
                    receipt[field] = value
                    with self.assertRaises(ValueError):
                        self.check(module, route, receipt, prefix, suffix)
            with self.subTest(route=route, defect="unexpected callback"):
                receipt, prefix, suffix = self.fixture(route)
                prefix += [f"SLFORGE_{route}_WITNESS:{'0'*32}:witness.synthetic:typed:unexpected"]
                with self.assertRaises(ValueError):
                    self.check(module, route, receipt, prefix, suffix)
            for index in (0, 1):
                with self.subTest(route=route, missing_startup=index):
                    receipt, prefix, suffix = self.fixture(route)
                    del prefix[index]
                    with self.assertRaises(ValueError):
                        self.check(module, route, receipt, prefix, suffix)
            for index in (0, 1):
                with self.subTest(route=route, missing_terminal=index):
                    receipt, prefix, suffix = self.fixture(route)
                    del suffix[index]
                    with self.assertRaises(ValueError):
                        self.check(module, route, receipt, prefix, suffix)
            with self.subTest(route=route, defect="native exit"):
                receipt, prefix, suffix = self.fixture(route)
                with self.assertRaises(ValueError):
                    self.check(module, route, receipt, prefix, suffix, code=1)
            with self.subTest(route=route, defect="post-stop event"):
                receipt, prefix, suffix = self.fixture(route)
                key = "source" if route == "PICKUP" else "reason"
                receipt["native_after_stop"][key] = 1
                with self.assertRaises(ValueError):
                    self.check(module, route, receipt, prefix, suffix)

    def test_drop_boundary_still_required(self):
        receipt, prefix, suffix = self.fixture("DROP")
        prefix[-2], prefix[-1] = prefix[-1], prefix[-2]
        with self.assertRaises(ValueError):
            self.check(drop, "DROP", receipt, prefix, suffix)


if __name__ == "__main__":
    unittest.main()