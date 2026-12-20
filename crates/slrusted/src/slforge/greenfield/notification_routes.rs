// Derived from wire.json; projection and admission remain hand-written.
owner_notification_group! { subscribe_facility_cohort;
    DoorInteracted, door_interacted, publish_door_interacted, project_door_interacted;
    ElevatorUsed, elevator_used, publish_elevator_used, project_elevator_used;
    LockerToggled, locker_toggled, publish_locker_toggled, project_locker_toggled;
}

owner_notification_group! { subscribe_generator_cohort;
    GeneratorStarted, generator_started, publish_generator_started, project_generator_started;
    GeneratorEngaged, generator_engaged, publish_generator_engaged, project_generator_engaged;
    GeneratorUnlocked, generator_unlocked, publish_generator_unlocked, project_generator_unlocked;
    GeneratorDoorToggled, generator_door_toggled, publish_generator_door_toggled, project_generator_door_toggled;
    GeneratorActivationStopped, generator_activation_stopped, publish_generator_activation_stopped, project_generator_activation_stopped;
}

owner_notification_group! { subscribe_player_arrival;
    PlayerAdded, player_added, publish_player_added, project_player_added;
    PlayerJoined, player_joined, publish_player_joined, project_player_joined;
}

owner_notification_group! { subscribe_round_cohort;
    RoundStarted, round_started, publish_round_started, project_round_started;
    RoundEnded, round_ended, publish_round_ended, project_round_ended;
    RoundRestarted, round_restarted, publish_round_restarted;
}
