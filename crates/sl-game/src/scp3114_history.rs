//! `PlayerRoles.PlayableScps.Scp3114.Scp3114History`: the round's SCP-3114 identity history,
//! printed by the `scp3114history` command.
//!
//! The original keeps a static `RoundOverallHistory` of `RoundInstance`s, cleared when the
//! uptime round id changes, and a per-subroutine `_historyIndex`. Here every instance is keyed
//! by the SCP-3114's connection; the list is cleared when a new round starts.

use std::collections::HashMap;

use sl_net::ConnectionId;

/// `Scp3114History.LoggedIdentity`.
#[derive(Clone, Debug, PartialEq)]
pub struct LoggedIdentity {
    /// `Nickname`; `None` for "No disguise".
    pub nickname: Option<String>,
    /// `Role`; `None` for `RoleTypeId.None`.
    pub role: Option<i8>,
    pub at: f64,
}

/// `Scp3114History.RoundInstance`.
#[derive(Clone, Debug, PartialEq)]
pub struct RoundInstance {
    /// `OwnerFootprint.Nickname` at spawn.
    pub owner: String,
    pub spawned_at: f64,
    pub history: Vec<LoggedIdentity>,
}

/// `Scp3114History.RoundOverallHistory` plus the per-subroutine index.
#[derive(Default)]
pub struct Scp3114History {
    instances: Vec<RoundInstance>,
    by_connection: HashMap<ConnectionId, usize>,
}

impl Scp3114History {
    /// `Scp3114History.SpawnObject`: a new instance with its first "No disguise" entry.
    pub fn spawn(&mut self, conn: ConnectionId, owner: String, now: f64) {
        let index = self.instances.len();
        self.instances.push(RoundInstance {
            owner,
            spawned_at: now,
            history: vec![LoggedIdentity {
                nickname: None,
                role: None,
                at: now,
            }],
        });
        self.by_connection.insert(conn, index);
    }

    /// `Scp3114History.ResetObject`: the live history is dropped with the role.
    pub fn forget(&mut self, conn: ConnectionId) {
        self.by_connection.remove(&conn);
    }

    /// `Scp3114History.OnStatusChanged`: the ragdoll's identity, or "No disguise".
    pub fn record_status(
        &mut self,
        conn: ConnectionId,
        nickname: Option<String>,
        role: Option<i8>,
        now: f64,
    ) {
        let Some(&index) = self.by_connection.get(&conn) else {
            return;
        };
        if let Some(instance) = self.instances.get_mut(index) {
            instance.history.push(LoggedIdentity {
                nickname,
                role,
                at: now,
            });
        }
    }

    /// `Scp3114History.PrintHistory`.
    pub fn print(
        &self,
        specific: Option<i32>,
        now: f64,
        colored_name: impl Fn(i8) -> String,
    ) -> String {
        if self.instances.is_empty() {
            return "There are no recorded SCP-3114 instances this round.".to_owned();
        }
        let specific = match specific {
            Some(id) => Some(id),
            None if self.instances.len() != 1 => return self.print_all(now),
            None => Some(0),
        };
        let Some(index) = specific
            .filter(|id| *id >= 0)
            .map(|id| id as usize)
            .filter(|id| *id < self.instances.len())
        else {
            return "Argument out of range: Invalid instance ID.".to_owned();
        };
        self.print_instance(index, now, &colored_name)
    }

    /// `Scp3114History.PrintAllInstances`.
    fn print_all(&self, now: f64) -> String {
        let mut out = "Multiple instances of SCP-3114 have been recorded during this round, \
                       please run this command again with a specified ID argument.\n\
                       List of instances, indexed by their ID:"
            .to_owned();
        for (i, instance) in self.instances.iter().enumerate() {
            out.push_str(&format!(
                "\n[{i}] -> {}, spawned {} ago.",
                instance.owner,
                elapsed(now - instance.spawned_at)
            ));
        }
        out
    }

    /// `RoundInstance.PrintInstanceHistory`.
    fn print_instance(
        &self,
        index: usize,
        now: f64,
        colored_name: &impl Fn(i8) -> String,
    ) -> String {
        let instance = &self.instances[index];
        let mut out = format!(
            "\nIdentity history of {}, spawned as SCP-3114 [ID: {index}], {} ago:",
            instance.owner,
            elapsed(now - instance.spawned_at)
        );
        for entry in &instance.history {
            out.push_str(&format!("\n({} ago) ", elapsed(now - entry.at)));
            match (entry.nickname.as_deref(), entry.role) {
                (Some(nickname), Some(r)) if !nickname.is_empty() => {
                    out.push_str(&format!("{nickname} ({})", colored_name(r)));
                }
                _ => out.push_str("<color=red>No disguise</color>"),
            }
        }
        out
    }
}

/// `Scp3114History.AppendTime`: whole minutes, then the seconds component.
fn elapsed(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    format!(
        "{}m {}s",
        (seconds / 60.0) as i64,
        seconds.rem_euclid(60.0) as i64
    )
}

/// `PlayerRolesUtils.GetColoredName`: `<color=#RRGGBBAA>Name</color>`.
pub fn colored_role_name(role: i8, color: Option<[f32; 4]>) -> String {
    match color {
        Some([r, g, b, a]) => {
            let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            format!(
                "<color=#{:02X}{:02X}{:02X}{:02X}>{}</color>",
                channel(r),
                channel(g),
                channel(b),
                channel(a),
                crate::roles::role_display_name(role)
            )
        }
        None => crate::roles::role_display_name(role).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_instances() {
        let history = Scp3114History::default();
        assert_eq!(
            history.print(None, 0.0, |_| String::new()),
            "There are no recorded SCP-3114 instances this round."
        );
    }

    #[test]
    fn single_instance_lists_its_history() {
        let mut history = Scp3114History::default();
        history.spawn(1, "Owner".into(), 10.0);
        history.record_status(1, Some("Victim".into()), Some(3), 70.0);
        let text = history.print(None, 130.0, |_| "Scientist".into());
        assert_eq!(
            text,
            "\nIdentity history of Owner, spawned as SCP-3114 [ID: 0], 2m 0s ago:\
             \n(2m 0s ago) <color=red>No disguise</color>\
             \n(1m 0s ago) Victim (Scientist)"
        );
    }

    #[test]
    fn multiple_instances_need_an_id() {
        let mut history = Scp3114History::default();
        history.spawn(1, "First".into(), 0.0);
        history.spawn(2, "Second".into(), 30.0);
        let text = history.print(None, 90.0, |_| String::new());
        assert!(text.starts_with("Multiple instances of SCP-3114"));
        assert!(text.contains("\n[1] -> Second, spawned 1m 0s ago."));
        assert_eq!(
            history.print(Some(5), 90.0, |_| String::new()),
            "Argument out of range: Invalid instance ID."
        );
    }

    #[test]
    fn role_names_are_colored_with_the_role_color() {
        assert_eq!(
            colored_role_name(crate::roles::role::SCIENTIST, Some([1.0, 0.5, 0.0, 1.0])),
            "<color=#FF8000FF>Scientist</color>"
        );
        assert_eq!(
            colored_role_name(crate::roles::role::SCIENTIST, None),
            "Scientist"
        );
    }
}
