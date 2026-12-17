"""Alarm markers belong to the enabled components of the identity itself."""

import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent))
from identities import ALARM_COMPONENT, ALARM_SYNC, ALARM_TRIGGERS, _alarm_trigger_settings


class Component:
    def __init__(self, script, enabled=True):
        self.script = script
        self.type = SimpleNamespace(name="MonoBehaviour")
        self.enabled = enabled

    def get_raw_data(self):
        return bytes(12) + bytes([self.enabled])


def game_object(*components):
    return SimpleNamespace(m_Component=[
        SimpleNamespace(component=SimpleNamespace(deref=lambda item=item: item))
        for item in components
    ])


class AlarmIdentityTest(unittest.TestCase):
    def setUp(self):
        self.extractor = SimpleNamespace(script_name=lambda item: item.script)
        self.explosion, self.death = ALARM_TRIGGERS

    def settings(self, *scripts):
        return _alarm_trigger_settings(self.extractor, game_object(*scripts))

    def test_extracts_only_enabled_unique_same_object_triggers(self):
        sync, alarm = Component(ALARM_SYNC), Component(ALARM_COMPONENT)
        explosion, death = Component(self.explosion), Component(self.death)
        self.assertEqual(self.settings(sync, alarm, explosion, death), {
            "explosion_alarm_trigger": True, "death_alarm_trigger": True,
        })
        self.assertEqual(self.settings(sync, alarm, explosion, Component(self.death, False)), {
            "explosion_alarm_trigger": True,
        })
        self.assertEqual(self.settings(sync, alarm, explosion, Component(self.explosion)), {})
        self.assertEqual(self.settings(sync, explosion, death), {})
        self.assertEqual(self.settings(sync, Component(ALARM_COMPONENT, False), death), {})


if __name__ == "__main__":
    unittest.main()
