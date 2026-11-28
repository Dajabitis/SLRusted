"""Regression tests for player-build AnimatorController constants."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from chopper import _compiled_transitions


def controller():
    names = [(10, "Startup"), (20, "Landing"), (30, "Landed"), (40, "Play")]

    def state(name, target, exit_time, trigger=False):
        conditions = [{"data": {"m_EventID": 40}}] if trigger else []
        transition = {"m_DestinationState": target, "m_HasExitTime": not trigger,
                      "m_ConditionConstantArray": conditions, "m_TransitionDuration": 0.4,
                      "m_ExitTime": exit_time}
        return {"data": {"m_NameID": name, "m_TransitionConstantArray": [{"data": transition}]}}

    machine = {"m_DefaultState": 0, "m_StateConstantArray": [
        state(10, 1, 0.0, True), state(20, 2, 0.8), state(30, 0, 0.6)]}
    return {"m_TOS": names, "m_Controller": {
        "m_LayerArray": [{"data": {"m_StateMachineIndex": 0}}],
        "m_StateMachineArray": [{"data": machine}]}}


class CompiledControllerTest(unittest.TestCase):
    def test_reads_named_states_and_edges_from_runtime_constants(self):
        self.assertEqual(_compiled_transitions(controller()), {
            "startup_to_landing": {"blend": 0.4, "exit": None},
            "landing_to_landed": {"blend": 0.4, "exit": 0.8},
            "landed_to_startup": {"blend": 0.4, "exit": 0.6},
        })

    def test_rejects_an_unrelated_trigger(self):
        tree = controller()
        tree["m_TOS"][-1] = (40, "Other")
        with self.assertRaisesRegex(RuntimeError, "Startup -> Landing"):
            _compiled_transitions(tree)


if __name__ == "__main__":
    unittest.main()
