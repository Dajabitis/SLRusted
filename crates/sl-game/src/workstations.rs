//! `InventorySystem.Items.Firearms.Attachments.WorkstationController` state transitions.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    #[default]
    Offline = 0,
    PoweringUp = 1,
    PoweringDown = 2,
    Online = 3,
}

// WorkstationController constants in SCP:SL 14.2.9.
const POWERUP_TIME: f32 = 1.0;
const POWERDOWN_TIME: f32 = 2.5;
const UPKEEP_TIME: f32 = 30.0;
const CHECK_TIME: f32 = 5.0;

#[derive(Default)]
pub struct Workstation {
    pub status: Status,
    elapsed: f32,
    check_elapsed: f32,
}

impl Workstation {
    /// `ServerInteract`: only the offline activation collider starts the one-second boot.
    pub fn activate(&mut self, is_activation_collider: bool) -> bool {
        if self.status != Status::Offline || !is_activation_collider {
            return false;
        }
        self.status = Status::PoweringUp;
        self.elapsed = 0.0;
        true
    }

    /// Server update. Nearby means any alive player within the 2.4 m axis checks.
    pub fn update(&mut self, dt: f32, someone_nearby: bool) -> Option<Status> {
        let before = self.status;
        match self.status {
            Status::Offline => {}
            Status::PoweringUp => {
                self.elapsed += dt;
                if self.elapsed > POWERUP_TIME {
                    self.status = Status::Online;
                    self.elapsed = 0.0;
                    self.check_elapsed = 0.0;
                }
            }
            Status::Online => {
                self.elapsed += dt;
                self.check_elapsed += dt;
                if self.check_elapsed > CHECK_TIME {
                    self.check_elapsed = 0.0;
                    if someone_nearby {
                        self.elapsed = 0.0;
                    }
                }
                if self.elapsed >= UPKEEP_TIME {
                    self.status = Status::PoweringDown;
                    self.elapsed = 0.0;
                }
            }
            Status::PoweringDown => {
                self.elapsed += dt;
                if self.elapsed > POWERDOWN_TIME {
                    self.status = Status::Offline;
                    self.elapsed = 0.0;
                }
            }
        }
        (before != self.status).then_some(self.status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workstation_access_boot_and_upkeep_follow_server_states() {
        let mut ws = Workstation::default();
        assert!(!ws.activate(false));
        assert!(ws.activate(true));
        assert_eq!(ws.status, Status::PoweringUp);
        assert_eq!(ws.update(1.01, false), Some(Status::Online));
        assert_eq!(ws.update(5.1, true), None);
        assert_eq!(ws.update(30.1, false), Some(Status::PoweringDown));
        assert_eq!(ws.update(2.51, false), Some(Status::Offline));
    }
}
