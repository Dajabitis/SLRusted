// Derived from wire.json; projection and admission remain hand-written.
owner_notification_group! { subscribe_generator_cohort;
    GeneratorStarted, generator_started, publish_generator_started, project_generator_started;
    GeneratorEngaged, generator_engaged, publish_generator_engaged, project_generator_engaged;
    GeneratorUnlocked, generator_unlocked, publish_generator_unlocked, project_generator_unlocked;
    GeneratorDoorToggled, generator_door_toggled, publish_generator_door_toggled, project_generator_door_toggled;
    GeneratorActivationStopped, generator_activation_stopped, publish_generator_activation_stopped, project_generator_activation_stopped;
}
