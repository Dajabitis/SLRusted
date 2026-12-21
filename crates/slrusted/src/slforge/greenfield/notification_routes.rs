// Derived from wire.json; projection and admission remain hand-written.
owner_notification_group! { subscribe_cassie_radio_post;
    CassieAnnouncementQueued, cassie_announcement_queued, publish_cassie_announcement_queued, project_cassie_announcement_queued, filtered_borrowed_utf8;
    RadioToggled, radio_toggled, publish_radio_toggled, project_radio_toggled, filtered_notification;
}

owner_notification_group! { subscribe_connection_state_post;
    ConnectionOpened, connection_opened, publish_connection_opened, project_connection_opened;
    ConnectionClosed, connection_closed, publish_connection_closed, project_connection_closed;
}

owner_notification_group! { subscribe_custom_effect_post;
    CustomEffectApplied, custom_effect_applied, publish_custom_effect_applied, project_custom_effect_applied, borrowed_utf8;
    CustomEffectRemoved, custom_effect_removed, publish_custom_effect_removed, project_custom_effect_removed, borrowed_utf8;
}

owner_notification_group! { subscribe_custom_effect_tick;
    CustomEffectTicked, custom_effect_ticked, publish_custom_effect_ticked, project_custom_effect_ticked, filtered_borrowed_utf8;
}

owner_notification_group! { subscribe_facility_cohort;
    DoorInteracted, door_interacted, publish_door_interacted, project_door_interacted;
    ElevatorUsed, elevator_used, publish_elevator_used, project_elevator_used;
    LockerToggled, locker_toggled, publish_locker_toggled, project_locker_toggled;
}

owner_notification_group! { subscribe_facility_props_post;
    AdminToyInteracted, admin_toy_interacted, publish_admin_toy_interacted, project_admin_toy_interacted, filtered_notification;
    AudioLogPlaybackStarted, audio_log_playback_started, publish_audio_log_playback_started, project_audio_log_playback_started, filtered_notification;
}

owner_notification_group! { subscribe_firearm_fire_post;
    ShotFired, shot_fired, publish_shot_fired, project_shot_fired;
    DryFired, dry_fired, publish_dry_fired, project_dry_fired;
}

owner_notification_group! { subscribe_generator_cohort;
    GeneratorStarted, generator_started, publish_generator_started, project_generator_started;
    GeneratorEngaged, generator_engaged, publish_generator_engaged, project_generator_engaged;
    GeneratorUnlocked, generator_unlocked, publish_generator_unlocked, project_generator_unlocked;
    GeneratorDoorToggled, generator_door_toggled, publish_generator_door_toggled, project_generator_door_toggled;
    GeneratorActivationStopped, generator_activation_stopped, publish_generator_activation_stopped, project_generator_activation_stopped;
}

owner_notification_group! { subscribe_handcuff_post;
    PlayerHandcuffed, player_handcuffed, publish_player_handcuffed, project_player_handcuffed;
    PlayerHandcuffsRemoved, player_handcuffs_removed, publish_player_handcuffs_removed, project_player_handcuffs_removed;
}

owner_notification_group! { subscribe_intercom_post;
    IntercomUsageStarted, intercom_usage_started, publish_intercom_usage_started, project_intercom_usage_started;
    IntercomUsageEnded, intercom_usage_ended, publish_intercom_usage_ended;
}

owner_notification_group! { subscribe_inventory_state_post;
    ItemSelected, item_selected, publish_item_selected, project_item_selected;
    ItemRemoved, item_removed, publish_item_removed, project_item_removed;
    AttachmentChanged, attachment_changed, publish_attachment_changed, project_attachment_changed;
}

owner_notification_group! { subscribe_item_lifecycle_post;
    ItemUseStarted, item_use_started, publish_item_use_started, project_item_use_started;
    ItemUseActivated, item_use_activated, publish_item_use_activated, project_item_use_activated;
    ItemUseCancelled, item_use_cancelled, publish_item_use_cancelled, project_item_use_cancelled;
    ReloadStarted, reload_started, publish_reload_started, project_reload_started;
    ReloadCompleted, reload_completed, publish_reload_completed, project_reload_completed;
    ReloadCancelled, reload_cancelled, publish_reload_cancelled, project_reload_cancelled;
}

owner_notification_group! { subscribe_item_use_completed;
    ItemUseCompleted, item_use_completed, publish_item_use_completed, project_item_use_completed, borrowed_utf8_pair;
}

owner_notification_group! { subscribe_local_observations_post;
    LandlineUsed, landline_used, publish_landline_used, project_landline_used, filtered_notification;
    SpectatingTargetChanged, spectating_target_changed, publish_spectating_target_changed, project_spectating_target_changed, filtered_notification;
}

owner_notification_group! { subscribe_player_arrival;
    PlayerAdded, player_added, publish_player_added, project_player_added;
    PlayerJoined, player_joined, publish_player_joined, project_player_joined;
}

owner_notification_group! { subscribe_player_leaving;
    PlayerLeaving, player_leaving, publish_player_leaving, project_player_leaving;
}

owner_notification_group! { subscribe_player_outcome_post;
    RoleChangeCompleted, role_change_completed, publish_role_change_completed, project_role_change_completed, borrowed_utf8;
    PlayerDied, player_died, publish_player_died, project_player_died;
}

owner_notification_group! { subscribe_player_transitions;
    PlayerEscaped, player_escaped, publish_player_escaped, project_player_escaped;
    PlayerTeleported, player_teleported, publish_player_teleported, project_player_teleported;
}

owner_notification_group! { subscribe_pocket_post;
    PocketDimensionCaptured, pocket_dimension_captured, publish_pocket_dimension_captured, project_pocket_dimension_captured;
    PocketDimensionEscaped, pocket_dimension_escaped, publish_pocket_dimension_escaped, project_pocket_dimension_escaped;
    PocketDimensionFailed, pocket_dimension_failed, publish_pocket_dimension_failed, project_pocket_dimension_failed;
}

owner_notification_group! { subscribe_round_cohort;
    RoundStarted, round_started, publish_round_started, project_round_started;
    RoundEnded, round_ended, publish_round_ended, project_round_ended;
    RoundRestarted, round_restarted, publish_round_restarted;
}

owner_notification_group! { subscribe_round_observations;
    WaveSpawned, wave_spawned, publish_wave_spawned, project_wave_spawned;
    RoundRestartRequested, round_restart_requested, publish_round_restart_requested, project_round_restart_requested;
    WaitingForPlayersEntered, waiting_for_players_entered, publish_waiting_for_players_entered, project_waiting_for_players_entered;
}

owner_notification_group! { subscribe_scp049_resurrection_post;
    Scp049ResurrectionCompleted, scp049_resurrection_completed, publish_scp049_resurrection_completed, project_scp049_resurrection_completed, filtered_notification;
}

owner_notification_group! { subscribe_scp914_item_outcome;
    Scp914ItemOutcome, scp914_item_outcome, publish_scp914_item_outcome, project_scp914_item_outcome, filtered_borrowed_rows;
}

owner_notification_group! { subscribe_scp914_post;
    Scp914Activated, scp914_activated, publish_scp914_activated, project_scp914_activated;
    Scp914KnobChanged, scp914_knob_changed, publish_scp914_knob_changed, project_scp914_knob_changed;
    Scp914CycleCompleted, scp914_cycle_completed, publish_scp914_cycle_completed, project_scp914_cycle_completed;
}

owner_notification_group! { subscribe_session_observations;
    AbilityUsed, ability_used, publish_ability_used, project_ability_used;
    TeslaShocked, tesla_shocked, publish_tesla_shocked, project_tesla_shocked;
    DecontaminationPhaseChanged, decontamination_phase_changed, publish_decontamination_phase_changed, project_decontamination_phase_changed;
}

owner_notification_group! { subscribe_stock_effect_state;
    EffectStateChanged, effect_state_changed, publish_effect_state_changed, project_effect_state_changed, borrowed_utf8;
}

owner_notification_group! { subscribe_stock_item_post;
    JailbirdAttacked, jailbird_attacked, publish_jailbird_attacked, project_jailbird_attacked, filtered_notification;
    JailbirdExploded, jailbird_exploded, publish_jailbird_exploded, project_jailbird_exploded, filtered_notification;
    MicroHidExploded, micro_hid_exploded, publish_micro_hid_exploded, project_micro_hid_exploded, filtered_notification;
    MicroHidWindDown, micro_hid_wind_down, publish_micro_hid_wind_down, project_micro_hid_wind_down, filtered_notification;
}

owner_notification_group! { subscribe_thrown_grenade_post;
    ThrowableThrown, throwable_thrown, publish_throwable_thrown, project_throwable_thrown, filtered_notification;
    GrenadeExploded, grenade_exploded, publish_grenade_exploded, project_grenade_exploded, filtered_notification;
}

owner_notification_group! { subscribe_voice_observations;
    VoiceChannelChanged, voice_channel_changed, publish_voice_channel_changed, project_voice_channel_changed;
    MuteFlagsChanged, mute_flags_changed, publish_mute_flags_changed, project_mute_flags_changed;
    VoiceStartedTransmitting, voice_started_transmitting, publish_voice_started_transmitting, project_voice_started_transmitting;
}

owner_notification_group! { subscribe_warhead_post;
    WarheadStarted, warhead_started, publish_warhead_started, project_warhead_started;
    WarheadDetonated, warhead_detonated, publish_warhead_detonated;
    WarheadCancelled, warhead_cancelled, publish_warhead_cancelled, project_warhead_cancelled;
    WarheadLeverToggled, warhead_lever_toggled, publish_warhead_lever_toggled, project_warhead_lever_toggled;
    WarheadPanelUnlocked, warhead_panel_unlocked, publish_warhead_panel_unlocked, project_warhead_panel_unlocked;
}
