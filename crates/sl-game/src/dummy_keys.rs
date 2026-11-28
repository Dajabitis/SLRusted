//! `DummyKeyEmulator`: the input listeners an equipped item registers on a dummy.
//!
//! The original registers a listener lazily, the first time a component asks
//! `AutosyncItem.GetAction`/`GetActionDown`. A `DummyKeyEmulator` action is then advertised as
//! `<ActionName>->Click`, `->Hold` or `->Release`. Only keys with a server-side effect are listed
//! here: a client-only hint or an item whose command the Rust server ignores would produce a
//! catalogue entry that does nothing.

/// The `ActionName` values used by the emulated items.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Key {
    Shoot,
    Zoom,
    Reload,
    InspectItem,
    WeaponAlt,
    ToggleFlashlight,
    /// `ActionName.Run`, used by SCP-106's stalk and SCP-173's breakneck speeds.
    Run,
    /// `ActionName.Sneak`, used by SCP-939's focus sync.
    Sneak,
    /// `ActionName.Scp079Blackout`, used by SCP-079's room blackout ability.
    Scp079Blackout,
    /// `ActionName.Scp079Lockdown`, used by SCP-079's room lockdown ability.
    Scp079Lockdown,
}

impl Key {
    /// `DummyAction` names use the C# enum member followed by `->Click`/`->Hold`/`->Release`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Shoot => "Shoot",
            Self::Zoom => "Zoom",
            Self::Reload => "Reload",
            Self::InspectItem => "InspectItem",
            Self::WeaponAlt => "WeaponAlt",
            Self::ToggleFlashlight => "ToggleFlashlight",
            Self::Run => "Run",
            Self::Sneak => "Sneak",
            Self::Scp079Blackout => "Scp079Blackout",
            Self::Scp079Lockdown => "Scp079Lockdown",
        }
    }
}

/// Whether the game component reads the key once (`GetActionDown`) or every frame (`GetAction`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trigger {
    Down,
    Hold,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Descriptor {
    pub key: Key,
    pub trigger: Trigger,
}

fn push(actions: &mut Vec<Descriptor>, key: Key, trigger: Trigger) {
    if !actions.iter().any(|a| a.key == key) {
        actions.push(Descriptor { key, trigger });
    }
}

/// Keys registered by the prefab scripts of an item, in the component order of `items.json`.
/// The root script comes first, followed by the item's subcomponents and the firearm's
/// subcomponents (which the extractor stores under `firearm`).
pub fn for_item_scripts(scripts: &[String]) -> Vec<Descriptor> {
    let mut actions = Vec::new();
    for script in scripts {
        match script.as_str() {
            "InventorySystem.Items.Coin.Coin" => {
                // `Coin.ActivationKeys`: InspectItem, Shoot, Zoom, all `GetActionDown`.
                for key in [Key::InspectItem, Key::Shoot, Key::Zoom] {
                    push(&mut actions, key, Trigger::Down);
                }
            }
            "InventorySystem.Items.Keycards.KeycardItem"
            | "InventorySystem.Items.Keycards.ChaosKeycardItem"
            | "InventorySystem.Items.Keycards.SingleUseKeycardItem" => {
                // `KeycardItem.EquipUpdate` starts an inspection with InspectItem and cancels it
                // with Shoot/Zoom. The last two are registered only while inspecting; the session
                // filters the catalogue with its dummy key state.
                for key in [Key::InspectItem, Key::Shoot, Key::Zoom] {
                    push(&mut actions, key, Trigger::Down);
                }
            }
            "InventorySystem.Items.Firearms.Modules.SimpleTriggerModule"
            | "InventorySystem.Items.Firearms.Modules.AutomaticActionModule"
            | "InventorySystem.Items.Firearms.Modules.PumpActionModule"
            | "InventorySystem.Items.Firearms.Modules.DisruptorActionModule"
            | "InventorySystem.Items.Firearms.Modules.Scp127.Scp127ActionModule" => {
                push(&mut actions, Key::Shoot, Trigger::Hold);
            }
            // `DoubleActionModule.ServerProcessCmd` handles cocking and firing; the revolver's
            // alt action is its roulette module, which appears later in the prefab order.
            "InventorySystem.Items.Firearms.Modules.DoubleActionModule" => {
                push(&mut actions, Key::Shoot, Trigger::Hold);
                push(&mut actions, Key::WeaponAlt, Trigger::Down);
            }
            "InventorySystem.Items.Firearms.Modules.LinearAdsModule"
            | "InventorySystem.Items.Firearms.Modules.DisruptorAdsModule"
            | "InventorySystem.Items.Firearms.Modules.Scp127.Scp127AdsModule" => {
                push(&mut actions, Key::Zoom, Trigger::Hold);
            }
            "InventorySystem.Items.Firearms.Modules.AnimationTriggerReloaderModule"
            | "InventorySystem.Items.Firearms.Modules.AnimationToggleableReloaderModule"
            | "InventorySystem.Items.Firearms.Modules.RevolverClipReloaderModule" => {
                push(&mut actions, Key::Reload, Trigger::Down);
            }
            "InventorySystem.Items.Firearms.Modules.SimpleInspectorModule"
            | "InventorySystem.Items.MicroHID.Modules.DrawAndInspectorModule" => {
                push(&mut actions, Key::InspectItem, Trigger::Down);
            }
            "InventorySystem.Items.Firearms.Modules.RevolverRouletteModule"
            | "InventorySystem.Items.Firearms.Modules.DisruptorModeSelector" => {
                push(&mut actions, Key::WeaponAlt, Trigger::Down);
            }
            // `FlashlightAttachment` is an autosync subcomponent and reads the emulated key.
            // `FlashlightItem`/`LanternItem` read `Input` directly in `EquipUpdate`, so the
            // original dummy emulator never registers a key for them.
            "InventorySystem.Items.Firearms.Attachments.FlashlightAttachment" => {
                push(&mut actions, Key::ToggleFlashlight, Trigger::Down);
            }
            "InventorySystem.Items.MicroHID.Modules.InputSyncModule" => {
                // `InputSyncModule.UpdateServer`: Shoot is primary, Zoom is secondary.
                push(&mut actions, Key::Shoot, Trigger::Hold);
                push(&mut actions, Key::Zoom, Trigger::Hold);
            }
            "InventorySystem.Items.Jailbird.JailbirdItem" => {
                push(&mut actions, Key::Shoot, Trigger::Hold);
                push(&mut actions, Key::Zoom, Trigger::Hold);
                push(&mut actions, Key::InspectItem, Trigger::Down);
            }
            "InventorySystem.Items.Scp1509.Scp1509Item" => {
                push(&mut actions, Key::Shoot, Trigger::Hold);
                push(&mut actions, Key::InspectItem, Trigger::Down);
            }
            "InventorySystem.Items.FlamingoTapePlayer.TapeItem" => {
                push(&mut actions, Key::Shoot, Trigger::Down);
            }
            _ => {}
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scripts(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn coin_keys_follow_activation_keys() {
        assert_eq!(
            for_item_scripts(&scripts(&["InventorySystem.Items.Coin.Coin"]))
                .iter()
                .map(|a| (a.key, a.trigger))
                .collect::<Vec<_>>(),
            [
                (Key::InspectItem, Trigger::Down),
                (Key::Shoot, Trigger::Down),
                (Key::Zoom, Trigger::Down),
            ]
        );
    }

    #[test]
    fn firearm_keys_follow_prefab_component_order() {
        let actions = for_item_scripts(&scripts(&[
            "InventorySystem.Items.Firearms.Firearm",
            "InventorySystem.Items.Firearms.Modules.AnimationTriggerReloaderModule",
            "InventorySystem.Items.Firearms.Modules.LinearAdsModule",
            "InventorySystem.Items.Firearms.Modules.SimpleInspectorModule",
            "InventorySystem.Items.Firearms.Modules.SimpleTriggerModule",
            "InventorySystem.Items.Firearms.Attachments.FlashlightAttachment",
        ]));
        assert_eq!(
            actions.iter().map(|a| a.key).collect::<Vec<_>>(),
            [
                Key::Reload,
                Key::Zoom,
                Key::InspectItem,
                Key::Shoot,
                Key::ToggleFlashlight,
            ]
        );
        assert_eq!(actions[0].trigger, Trigger::Down);
        assert_eq!(actions[1].trigger, Trigger::Hold);
    }

    #[test]
    fn items_without_dummy_input_expose_no_keys() {
        assert!(
            for_item_scripts(&scripts(&[
                "InventorySystem.Items.Usables.Medkit",
                "InventorySystem.Items.Radio.RadioItem",
                "InventorySystem.Items.ToggleableLights.Flashlight.FlashlightItem",
                "InventorySystem.Items.ToggleableLights.Lantern.LanternItem",
            ]))
            .is_empty()
        );
    }

    #[test]
    fn role_action_names_follow_the_action_name_enum() {
        assert_eq!(
            [
                Key::Run.name(),
                Key::Sneak.name(),
                Key::Scp079Blackout.name(),
                Key::Scp079Lockdown.name(),
            ],
            ["Run", "Sneak", "Scp079Blackout", "Scp079Lockdown"]
        );
    }

    #[test]
    fn double_action_revolver_exposes_its_alt_key() {
        let actions = for_item_scripts(&scripts(&[
            "InventorySystem.Items.Firearms.Modules.DoubleActionModule",
            "InventorySystem.Items.Firearms.Modules.RevolverRouletteModule",
        ]));
        assert_eq!(
            actions
                .iter()
                .map(|a| (a.key, a.trigger))
                .collect::<Vec<_>>(),
            [(Key::Shoot, Trigger::Hold), (Key::WeaponAlt, Trigger::Down),]
        );
    }
}
