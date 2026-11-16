//! Player gameplay commands: roles (`ForceRoleCommand`, overwatch), items (`GiveCommand`,
//! `StripCommand`), health (`HealCommand`, `SetHealthCommand`, `KillCommand`), admin flags
//! (`GodCommand`, `NoclipCommand`, `BypassCommand`) and teleports (`BringCommand`,
//! `GotoCommand`).
//!
//! Not ported yet: `DisarmCommand`/`ReleaseCommand` (admin custody without a disarmer),
//! `EffectCommand`, `ClearEffectsCommand`, `ForceEquipCommand`, `RemoveItemCommand`,
//! `PlayerInventoryCommand`, `CustomKeycardCommand`, `GiveLoadoutCommand`,
//! `SetMaxHealthCommand`, name and size commands.

use sl_admin::logs::{LogType, Module};
use sl_admin::permissions::perm;
use sl_net::ConnectionId;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome, Registry};
use crate::admin::{Ctx, Sender, targets};
use crate::roles::{is_supported, role, role_name};
use crate::session::admin::admin_flag;

pub fn commands() -> Vec<Entry> {
    vec![
        Entry::new(
            "ForceRoleCommand",
            CommandDef::new("forcerole", "Forces a player to a specified role.", force_role)
                .aliases(&["fc", "fr", "forceclass"])
                .usage(&["%player%", "%role%"]),
        ),
        Entry::new(
            "GiveCommand",
            CommandDef::new("give", "Give player(s) a specified item.", give)
                .usage(&["%player%", "%item%"]),
        ),
        Entry::new(
            "StripCommand",
            CommandDef::new("strip", "Clears the specified player(s) inventory.", strip)
                .aliases(&["clear"])
                .usage(&["%player%"]),
        ),
        Entry::new(
            "HealCommand",
            CommandDef::new("heal", "Heals player(s) a specified amount.", heal)
                .usage(&["%player%", "Amount (0 = full)"]),
        ),
        Entry::new(
            "SetHealthCommand",
            CommandDef::new(
                "hp",
                "Sets the player(s) health to the specified amount.",
                set_health,
            )
            .aliases(&["sethealth", "sethp"])
            .usage(&["%player%", "Amount"]),
        ),
        Entry::new(
            "KillCommand",
            CommandDef::new("kill", "Kills the specified player(s).", kill).usage(&["PlayerId"]),
        ),
        Entry::new(
            "GodCommand",
            CommandDef::new(
                "god",
                "Changes the status of god mode for the specified player(s).",
                god,
            )
            .usage(&["%player%", "enable/disable (Leave blank for toggle)"]),
        ),
        Entry::new(
            "NoclipCommand",
            CommandDef::new(
                "noclip",
                "Toggles noclip on the selected player(s). Press the Left Alt key (by default) to toggle, use scroll to change speed.",
                noclip,
            )
            .aliases(&["n", "nc"])
            .usage(&["%player%", "enable/disable (Leave blank for toggle)"]),
        ),
        Entry::new(
            "BypassCommand",
            CommandDef::new(
                "bypass",
                "Changes the status of bypass mode for the specified player(s).",
                bypass,
            )
            .aliases(&["bm"])
            .usage(&["%player%", "enable/disable (Leave blank for toggle)"]),
        ),
        Entry::new(
            "OverwatchCommand",
            CommandDef::new(
                "overwatch",
                "Changes the status of overwatch mode for the specified player(s).",
                overwatch,
            )
            .aliases(&["ovr"])
            .usage(&["%player%", "enable/disable (Leave blank for toggle)"]),
        ),
        Entry::new(
            "Dot.OverwatchCommand",
            CommandDef::new("overwatch", "Toggle overwatch mode.", dot_overwatch)
                .aliases(&["ovr", "ow"])
                .subcommands(dot_overwatch_subcommands),
        ),
        Entry::new(
            "BringCommand",
            CommandDef::new(
                "bring",
                "Brings the specified player(s) to your position.",
                bring,
            )
            .usage(&["%player%"]),
        ),
        Entry::new(
            "GotoCommand",
            CommandDef::new("goto", "Teleports you to the specified player.", goto)
                .usage(&["%player%"]),
        ),
    ]
}

fn def_of(name: &str) -> CommandDef {
    commands()
        .into_iter()
        .map(|e| e.def)
        .find(|c| c.name == name)
        .expect("command defined in this module")
}

fn not_enough(name: &str, count: usize) -> Outcome {
    let plural = if count == 1 { "argument" } else { "arguments" };
    (
        false,
        format!(
            "To execute this command provide at least {count} {plural}!\nUsage: {name} {}",
            def_of(name).display_usage()
        ),
    )
}

fn affected(n: usize) -> String {
    format!(
        "Done! The request affected {n} player{}",
        if n == 1 { "!" } else { "s!" }
    )
}

fn game_changing(ctx: &mut Ctx, text: &str) {
    ctx.server_log(
        Module::Administrative,
        text,
        LogType::RemoteAdminActivityGameChanging,
    );
}

/// `{sender} {verb} player{s} {names}.`, the summary line several commands log.
fn log_players(ctx: &mut Ctx, sender: &Sender, verb: &str, names: &[String]) {
    if names.is_empty() {
        return;
    }
    let text = format!(
        "{} {verb} player{}{}.",
        ctx.log_name(sender),
        if names.len() == 1 { " " } else { "s " },
        names.join(", ")
    );
    game_changing(ctx, &text);
}

/// `ForceRoleCommand.HasPerms`.
fn force_role_permissions(target: i8, own: bool) -> &'static [u64] {
    match target {
        role::SPECTATOR if own => &[
            perm::FORCECLASS_WITHOUT_RESTRICTIONS,
            perm::FORCECLASS_TO_SPECTATOR,
            perm::FORCECLASS_SELF,
            perm::OVERWATCH,
        ],
        role::SPECTATOR => &[
            perm::FORCECLASS_WITHOUT_RESTRICTIONS,
            perm::FORCECLASS_TO_SPECTATOR,
        ],
        _ if own => &[perm::FORCECLASS_WITHOUT_RESTRICTIONS, perm::FORCECLASS_SELF],
        _ => &[perm::FORCECLASS_WITHOUT_RESTRICTIONS],
    }
}

fn check_force_role(ctx: &Ctx, sender: &Sender, target: i8, own: bool) -> Result<(), String> {
    if target == role::OVERWATCH {
        ctx.check_permission(sender, perm::OVERWATCH)?;
        if own {
            return Ok(());
        }
        return ctx.check_any_permission(
            sender,
            &[
                perm::FORCECLASS_WITHOUT_RESTRICTIONS,
                perm::FORCECLASS_TO_SPECTATOR,
            ],
        );
    }
    ctx.check_any_permission(sender, force_role_permissions(target, own))
}

/// A role by `RoleTypeId` name (ignoring case) or number, with a template.
///
/// Difference from C#: an unknown name fails. The official `TryParseRole` falls back to the
/// first role whose translated name differs from the text, so any word picks some role.
fn parse_role_arg(ctx: &Ctx, text: &str) -> Option<i8> {
    let value = ctx.schema.enum_value("RoleTypeId", text)?;
    let r = i8::try_from(value).ok()?;
    (r != role::NONE && r != role::CUSTOM_ROLE).then_some(r)
}

/// `PlayerRoleManager.ServerSetRole(role, RemoteAdmin)`.
fn set_role(ctx: &mut Ctx, conn: ConnectionId, r: i8) {
    let mut rng = rand::thread_rng();
    ctx.session.set_role(
        conn,
        r,
        ctx.players,
        ctx.world,
        ctx.server,
        ctx.now,
        &mut rng,
    );
}

/// `ForceRoleCommand`. Spawn flags (the third argument) are not ported: the role always
/// spawns at its spawnpoint with its loadout (`RoleSpawnFlags.All`).
fn force_role(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if args.len() < 2 {
        return not_enough("forcerole", 2);
    }
    let t = targets::process(ctx, args, 0, false);
    let own = matches!(sender, Sender::Player(c) if t.players == [*c]);
    let Some(r) = t
        .rest
        .as_ref()
        .and_then(|a| a.first())
        .and_then(|a| parse_role_arg(ctx, a))
    else {
        return (false, "Invalid role ID / name.".to_owned());
    };
    if let Err(e) = check_force_role(ctx, sender, r, own) {
        return (false, e);
    }
    if !is_supported(r) {
        return (
            false,
            format!("{} is not ported to this server yet.", role_name(r)),
        );
    }
    let any_not_overwatch = t
        .players
        .iter()
        .any(|c| ctx.session.role(*c).map_or(role::NONE, |s| s.role) != role::OVERWATCH);
    let mut count = 0;
    for target in t.players {
        let current = ctx.session.role(target).map_or(role::NONE, |s| s.role);
        if any_not_overwatch && current == role::OVERWATCH {
            continue;
        }
        set_role(ctx, target, r);
        let text = format!(
            "{} changed role of player {} to {}.",
            ctx.log_name(sender),
            ctx.logged_name(target),
            role_name(r)
        );
        ctx.server_log(
            Module::ClassChange,
            &text,
            LogType::RemoteAdminActivityGameChanging,
        );
        count += 1;
    }
    (
        true,
        format!(
            "Done! Changed role of {count} player{} to {}!",
            if count == 1 { "" } else { "s" },
            role_name(r)
        ),
    )
}

/// `GiveCommand.ParseItems`: `id.id.id`, numbers of defined `ItemType` members only.
fn parse_items(ctx: &Ctx, text: &str) -> Vec<i32> {
    text.split('.')
        .filter_map(|p| p.parse::<i32>().ok())
        .filter(|n| *n >= 0 && ctx.schema.enum_name("ItemType", i64::from(*n)).is_some())
        .collect()
}

/// `GiveCommand.AddItem`: `ServerAddItem(id, AdminCommand)`. Ammo becomes reserve ammo
/// (`AmmoItem.OnAdded` adds the drop model's `SavedAmmo`).
fn add_item(ctx: &mut Ctx, sender: &Sender, conn: ConnectionId, item: i32) -> Result<(), String> {
    let name = ctx
        .schema
        .enum_name("ItemType", i64::from(item))
        .unwrap_or("?")
        .to_owned();
    let given = match ctx.session.inventories_mut() {
        Some(inv) => {
            let amount = if inv.is_ammo(item) {
                inv.ammo_drop_amount(item)
            } else {
                0
            };
            inv.give(
                conn,
                item,
                amount,
                ctx.players,
                ctx.world,
                ctx.server,
                ctx.now,
            )
        }
        None => None,
    };
    let text = format!(
        "{} gave {name} to {}.",
        ctx.log_name(sender),
        ctx.logged_name(conn)
    );
    game_changing(ctx, &text);
    given.map(|_| ()).ok_or_else(|| {
        format!("Could not add {name}. Inventory is full or the item is not defined.")
    })
}

/// `GiveCommand`.
fn give(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::GIVING_ITEMS) {
        return (false, e);
    }
    if args.len() < 2 {
        return not_enough("give", 2);
    }
    let t = targets::process(ctx, args, 0, false);
    let Some(first) = t.rest.as_ref().and_then(|r| r.first()) else {
        return (false, "You must specify item(s) to give.".to_owned());
    };
    let items = parse_items(ctx, first);
    if items.is_empty() {
        return (false, "You didn't input any items.".to_owned());
    }
    let (mut failures, mut done) = (0, 0);
    let mut last = String::new();
    for target in t.players {
        let mut failed = false;
        for &item in &items {
            if let Err(e) = add_item(ctx, sender, target, item) {
                failed = true;
                last = e;
                break;
            }
        }
        if failed {
            failures += 1;
        } else {
            done += 1;
        }
    }
    if failures == 0 {
        (true, affected(done))
    } else {
        (
            true,
            format!("Failed to execute the command! Failures: {failures}\nLast error log:\n{last}"),
        )
    }
}

/// `StripCommand`.
fn strip(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::PLAYERS_MANAGEMENT) {
        return (false, e);
    }
    if args.is_empty() {
        return not_enough("strip", 1);
    }
    let t = targets::process(ctx, args, 0, false);
    let total = t.players.len();
    let (mut failures, mut done) = (0, 0);
    for target in t.players {
        if !ctx
            .session
            .strip(target, ctx.players, ctx.world, ctx.server, ctx.now)
        {
            failures += 1;
            continue;
        }
        let text = format!(
            "{} cleared {}'s inventory.",
            ctx.log_name(sender),
            ctx.logged_name(target)
        );
        game_changing(ctx, &text);
        done += 1;
    }
    let text = format!(
        "{} ran the STRIP command on {total} players.",
        ctx.log_name(sender)
    );
    game_changing(ctx, &text);
    if failures == 0 {
        (true, affected(done))
    } else {
        (
            true,
            format!(
                "Failed to execute the command! Failures: {failures}\nLast error log:\n inventories are not loaded"
            ),
        )
    }
}

/// `HealCommand`: `amount` HP up to `percentageCap` of the maximum, or full health for 0.
fn heal(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::PLAYERS_MANAGEMENT) {
        return (false, e);
    }
    if args.is_empty() {
        return not_enough("heal", 1);
    }
    let t = targets::process(ctx, args, 0, false);
    let rest = t.rest.unwrap_or_default();
    let amount = rest
        .first()
        .and_then(|a| a.parse::<i32>().ok())
        .unwrap_or(0);
    let cap = rest
        .get(1)
        .and_then(|a| a.parse::<f32>().ok())
        .unwrap_or(1.0);
    let mut names = Vec::new();
    for target in t.players {
        let (players, server, now) = (ctx.players, &mut *ctx.server, ctx.now);
        if amount > 0 {
            ctx.session.add_health(
                target,
                amount.unsigned_abs() as f32,
                cap,
                players,
                server,
                now,
            );
        } else if let Some(max) = ctx.session.max_health(target) {
            ctx.session.set_health(target, max, players, server, now);
        }
        names.push(ctx.logged_name(target));
    }
    log_players(ctx, sender, "healed", &names);
    (true, affected(names.len()))
}

/// `SetHealthCommand`: the amount, or full health for 0 or less.
fn set_health(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::PLAYERS_MANAGEMENT) {
        return (false, e);
    }
    if args.len() < 2 {
        return not_enough("hp", 2);
    }
    let t = targets::process(ctx, args, 0, false);
    let amount = t
        .rest
        .as_ref()
        .and_then(|r| r.first())
        .and_then(|a| a.parse::<i32>().ok())
        .unwrap_or(0);
    let mut names = Vec::new();
    for target in t.players {
        let value = if amount > 0 {
            Some(amount as f32)
        } else {
            ctx.session.max_health(target)
        };
        if let Some(value) = value {
            ctx.session
                .set_health(target, value, ctx.players, ctx.server, ctx.now);
        }
        names.push(ctx.logged_name(target));
    }
    if !names.is_empty() {
        let text = format!(
            "{} set health of player{}{} to {amount}.",
            ctx.log_name(sender),
            if names.len() == 1 { " " } else { "s " },
            names.join(", ")
        );
        game_changing(ctx, &text);
    }
    (true, affected(names.len()))
}

/// `KillCommand`.
fn kill(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::PLAYERS_MANAGEMENT) {
        return (false, e);
    }
    if args.is_empty() {
        // `$"... {Usage}"` prints the array's type name.
        return (
            false,
            "To execute this command provide at least 1 argument!\nUsage: kill System.String[]"
                .to_owned(),
        );
    }
    let t = targets::process(ctx, args, 0, false);
    let mut names = Vec::new();
    for target in t.players {
        if ctx
            .session
            .admin_kill(target, ctx.players, ctx.world, ctx.server, ctx.now)
        {
            names.push(ctx.logged_name(target));
        }
    }
    log_players(ctx, sender, "administratively killed", &names);
    (true, affected(names.len()))
}

/// `Misc.CommandOperationMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Enable,
    Disable,
    Toggle,
}

/// `Misc.TryCommandModeFromArgs`: `Err` carries the invalid option.
fn command_mode(args: Option<&[String]>) -> Result<Mode, String> {
    let Some(first) = args.and_then(|a| a.first()) else {
        return Ok(Mode::Toggle);
    };
    match first.to_lowercase().as_str() {
        "1" | "true" | "enable" | "on" => Ok(Mode::Enable),
        "0" | "false" | "disable" | "off" => Ok(Mode::Disable),
        _ => Err(first.clone()),
    }
}

/// The god, bypass and overwatch commands target the sender when a player runs them with no
/// argument or with one argument that has no `.` or `@` (which then is not read as a mode:
/// the mode stays a toggle, as in C#).
fn self_or_targets(
    ctx: &Ctx,
    args: &[&str],
    sender: &Sender,
) -> (Vec<ConnectionId>, Option<Vec<String>>) {
    if let Sender::Player(conn) = *sender
        && (args.is_empty()
            || (args.len() == 1 && !args[0].contains('.') && !args[0].contains('@')))
    {
        return (vec![conn], None);
    }
    let t = targets::process(ctx, args, 0, false);
    (t.players, t.rest)
}

fn invalid_option(option: &str) -> Outcome {
    (
        false,
        format!(
            "Invalid option {option} - leave null for toggle or use 1/0, true/false, enable/disable or on/off."
        ),
    )
}

/// What the flag commands share: the mode, the per-player change and the log lines.
struct FlagCommand {
    /// "god mode", "noclip", "bypass mode", "overwatch mode".
    label: &'static str,
    get: fn(&Ctx, ConnectionId) -> bool,
    set: fn(&mut Ctx, ConnectionId, bool),
    /// The toggle log says "enabled" when this is true after the change (`NoclipCommand`
    /// checks the bypass flag here, a slip kept from the C#).
    toggle_logged_on: fn(&Ctx, ConnectionId) -> bool,
}

fn run_flag_command(
    cmd: &FlagCommand,
    players: Vec<ConnectionId>,
    rest: Option<Vec<String>>,
    sender: &Sender,
    ctx: &mut Ctx,
    skip: impl Fn(&Ctx, ConnectionId) -> bool,
) -> Outcome {
    let mode = match command_mode(rest.as_deref()) {
        Ok(m) => m,
        Err(option) => return invalid_option(&option),
    };
    let mut names = Vec::new();
    let mut count = 0;
    for target in players {
        if skip(ctx, target) {
            continue;
        }
        let on = (cmd.get)(ctx, target);
        match mode {
            Mode::Enable | Mode::Disable => {
                let want = mode == Mode::Enable;
                if on == want {
                    continue;
                }
                (cmd.set)(ctx, target, want);
                names.push(ctx.logged_name(target));
            }
            Mode::Toggle => {
                (cmd.set)(ctx, target, !on);
                let verb = if (cmd.toggle_logged_on)(ctx, target) {
                    "enabled"
                } else {
                    "disabled"
                };
                let text = format!(
                    "{} {verb} {} for player {} using {} toggle command.",
                    ctx.log_name(sender),
                    cmd.label,
                    ctx.logged_name(target),
                    cmd.label
                );
                game_changing(ctx, &text);
            }
        }
        count += 1;
    }
    if count > 0 && mode != Mode::Toggle {
        let verb = if mode == Mode::Enable {
            "enabled"
        } else {
            "disabled"
        };
        let text = format!(
            "{} {verb} {} for player{}{}.",
            ctx.log_name(sender),
            cmd.label,
            if count == 1 { " " } else { "s " },
            names.join(", ")
        );
        game_changing(ctx, &text);
    }
    (true, affected(count))
}

fn admin_flag_of(ctx: &Ctx, conn: ConnectionId, flag: u8) -> bool {
    ctx.session.has_admin_flag(conn, flag)
}

fn set_admin_flag(ctx: &mut Ctx, conn: ConnectionId, flag: u8, on: bool) {
    ctx.session
        .set_admin_flag(conn, flag, on, ctx.players, ctx.server, ctx.now);
}

const GOD: FlagCommand = FlagCommand {
    label: "god mode",
    get: |ctx, c| admin_flag_of(ctx, c, admin_flag::GOD_MODE),
    set: |ctx, c, on| set_admin_flag(ctx, c, admin_flag::GOD_MODE, on),
    toggle_logged_on: |ctx, c| admin_flag_of(ctx, c, admin_flag::GOD_MODE),
};

const BYPASS: FlagCommand = FlagCommand {
    label: "bypass mode",
    get: |ctx, c| admin_flag_of(ctx, c, admin_flag::BYPASS_MODE),
    set: |ctx, c, on| set_admin_flag(ctx, c, admin_flag::BYPASS_MODE, on),
    toggle_logged_on: |ctx, c| admin_flag_of(ctx, c, admin_flag::BYPASS_MODE),
};

/// `FpcNoclip.PermitPlayer` / `UnpermitPlayer`.
fn set_noclip_permitted(ctx: &mut Ctx, conn: ConnectionId, on: bool) {
    ctx.session.set_noclip_permitted(conn, on);
    if on {
        ctx.game_console(conn, "Noclip is now permitted.", "green");
    } else {
        set_admin_flag(ctx, conn, admin_flag::NOCLIP, false);
        ctx.game_console(conn, "Noclip permission revoked.", "yellow");
    }
}

const NOCLIP: FlagCommand = FlagCommand {
    label: "noclip",
    get: |ctx, c| ctx.session.noclip_permitted(c),
    set: set_noclip_permitted,
    toggle_logged_on: |ctx, c| admin_flag_of(ctx, c, admin_flag::BYPASS_MODE),
};

fn is_overwatch(ctx: &Ctx, conn: ConnectionId) -> bool {
    ctx.session
        .role(conn)
        .is_some_and(|r| r.role == role::OVERWATCH)
}

/// `ServerRoles.IsInOverwatch` setter: Overwatch or Spectator.
fn set_overwatch(ctx: &mut Ctx, conn: ConnectionId, on: bool) {
    if on != is_overwatch(ctx, conn) {
        set_role(
            ctx,
            conn,
            if on { role::OVERWATCH } else { role::SPECTATOR },
        );
    }
}

const OVERWATCH: FlagCommand = FlagCommand {
    label: "overwatch mode",
    get: is_overwatch,
    set: set_overwatch,
    toggle_logged_on: is_overwatch,
};

/// `GodCommand`.
fn god(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::PLAYERS_MANAGEMENT) {
        return (false, e);
    }
    let (players, rest) = self_or_targets(ctx, args, sender);
    run_flag_command(&GOD, players, rest, sender, ctx, |_, _| false)
}

/// `BypassCommand`.
fn bypass(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, e);
    }
    let (players, rest) = self_or_targets(ctx, args, sender);
    run_flag_command(&BYPASS, players, rest, sender, ctx, |_, _| false)
}

/// `NoclipCommand`: permits noclip; the player then toggles it with its noclip key
/// (`FpcNoclipToggleMessage`).
fn noclip(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::NOCLIP) {
        return (false, e);
    }
    if matches!(sender, Sender::Player(_))
        && args.len() == 1
        && !args[0].contains('.')
        && !args[0].contains('@')
    {
        // The C# writes the option into an empty array here and throws.
        return (
            false,
            "Command execution failed! Error: System.IndexOutOfRangeException: Index was outside the bounds of the array.".to_owned(),
        );
    }
    let (players, rest) = self_or_targets(ctx, args, sender);
    run_flag_command(&NOCLIP, players, rest, sender, ctx, |_, _| false)
}

/// `OverwatchCommand` (Remote Admin). Players with the bypass-bans flag are skipped unless
/// the sender may manage permissions; that flag comes from the badge token, which is not
/// ported.
fn overwatch(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::OVERWATCH) {
        return (false, e);
    }
    if !matches!(sender, Sender::Player(_)) {
        // `(PlayerCommandSender)sender` throws for the console.
        return (
            false,
            "Command execution failed! Error: System.InvalidCastException: Specified cast is not valid.".to_owned(),
        );
    }
    let (players, rest) = self_or_targets(ctx, args, sender);
    run_flag_command(&OVERWATCH, players, rest, sender, ctx, |_, _| false)
}

fn dot_overwatch_subcommands() -> Registry {
    Registry::of([
        CommandDef::new("disable", "Disables overwatch.", |_, s, ctx| {
            set_own_overwatch(s, ctx, Some(false))
        })
        .aliases(&["off", "false", "0"]),
        CommandDef::new("enable", "Enables overwatch.", |_, s, ctx| {
            set_own_overwatch(s, ctx, Some(true))
        })
        .aliases(&["on", "true", "1"]),
    ])
}

/// `Dot.OverwatchCommand.SetOverwatchStatus`: `None` toggles.
fn set_own_overwatch(sender: &Sender, ctx: &mut Ctx, status: Option<bool>) -> Outcome {
    let Sender::Player(conn) = *sender else {
        return (false, "You must be in-game to use this command!".to_owned());
    };
    let on = is_overwatch(ctx, conn);
    let want = status.unwrap_or(!on);
    if !want {
        if !on {
            return (true, "Overwatch mode is already disabled.".to_owned());
        }
        set_overwatch(ctx, conn, false);
        return (true, "Overwatch mode has been disabled.".to_owned());
    }
    if on {
        return (true, "Overwatch mode is already enabled.".to_owned());
    }
    if let Err(e) = ctx.check_permission(sender, perm::OVERWATCH) {
        return (false, e);
    }
    set_overwatch(ctx, conn, true);
    (true, "Overwatch mode has been enabled.".to_owned())
}

/// `Dot.OverwatchCommand` (the `.overwatch` game console command).
fn dot_overwatch(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    dot_overwatch_subcommands().execute_parent(args, sender, ctx, |args, sender, ctx| {
        if args.is_empty() {
            set_own_overwatch(sender, ctx, None)
        } else {
            (false, "SYNTAX: overwatch [enable/disable]".to_owned())
        }
    })
}

/// The checks `BringCommand` and `GotoCommand` start with; the sender's connection.
fn alive_sender(
    name: &str,
    args: &[&str],
    sender: &Sender,
    ctx: &Ctx,
) -> Result<ConnectionId, Outcome> {
    ctx.check_permission(sender, perm::PLAYERS_MANAGEMENT)
        .map_err(|e| (false, e))?;
    let Sender::Player(conn) = *sender else {
        return Err((false, "You must be in-game to use this command!".to_owned()));
    };
    if args.is_empty() {
        return Err(not_enough(name, 1));
    }
    if !ctx.session.role(conn).is_some_and(|r| r.is_alive()) {
        return Err((false, "Command disabled when you are not alive!".to_owned()));
    }
    Ok(conn)
}

/// `BringCommand`.
fn bring(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let me = match alive_sender("bring", args, sender, ctx) {
        Ok(c) => c,
        Err(o) => return o,
    };
    let Some(position) = ctx.session.role(me).map(|r| r.position) else {
        return (true, affected(0));
    };
    let t = targets::process(ctx, args, 0, false);
    let mut names = Vec::new();
    for target in t.players {
        if ctx.session.role(target).is_some_and(|r| r.is_alive())
            && ctx.session.teleport(target, position, ctx.server, ctx.now)
        {
            names.push(ctx.logged_name(target));
        }
    }
    log_players(ctx, sender, "brought", &names);
    (true, affected(names.len()))
}

/// `GotoCommand`.
fn goto(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let me = match alive_sender("goto", args, sender, ctx) {
        Ok(c) => c,
        Err(o) => return o,
    };
    let t = targets::process(ctx, args, 0, false);
    let [target] = t.players[..] else {
        return (
            false,
            "This commands you to specify exactly one specific player!".to_owned(),
        );
    };
    let position = ctx
        .session
        .role(target)
        .map(|r| r.position)
        .unwrap_or_default();
    if ctx.session.teleport(me, position, ctx.server, ctx.now) {
        let text = format!(
            "{} teleported themself to player {}.",
            ctx.log_name(sender),
            ctx.logged_name(target)
        );
        game_changing(ctx, &text);
        return (true, "Done!".to_owned());
    }
    (
        false,
        "Your current role does not support this operation.".to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        let args = |s: &str| Some(vec![s.to_owned()]);
        assert_eq!(command_mode(None), Ok(Mode::Toggle));
        assert_eq!(command_mode(args("ON").as_deref()), Ok(Mode::Enable));
        assert_eq!(command_mode(args("0").as_deref()), Ok(Mode::Disable));
        assert_eq!(
            command_mode(args("maybe").as_deref()),
            Err("maybe".to_owned())
        );
    }

    #[test]
    fn force_role_permission_rules() {
        assert_eq!(
            force_role_permissions(role::CLASS_D, false),
            &[perm::FORCECLASS_WITHOUT_RESTRICTIONS]
        );
        assert!(force_role_permissions(role::CLASS_D, true).contains(&perm::FORCECLASS_SELF));
        assert!(
            force_role_permissions(role::SPECTATOR, false).contains(&perm::FORCECLASS_TO_SPECTATOR)
        );
        assert!(force_role_permissions(role::SPECTATOR, true).contains(&perm::OVERWATCH));
    }
}
