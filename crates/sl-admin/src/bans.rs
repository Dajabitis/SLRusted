//! Local bans: `BanHandler` and `BanDetails` (`UserIdBans.txt`, `IpBans.txt`), plus the pure
//! helpers the `ban` command and `BanPlayer` use.
//!
//! One ban per line, six fields separated by `;`:
//!
//! ```text
//! OriginalName;Id;Expires;Reason;Issuer;IssuanceTime
//! ```
//!
//! `Expires` and `IssuanceTime` are `DateTime.UtcNow.Ticks` (100 ns since 0001-01-01 UTC).
//! Text fields have `;` replaced with `:` when written. A user id without `@` is read as a
//! Steam id (`@steam` is appended). A ban is active while `now < Expires`.
//!
//! The C# reads the file again on every call, so edits made by hand are picked up at once; this
//! port does the same.

use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::config_file::{YamlConfig, parse_comma_separated_string};
use crate::fileio::{self, LineStore};
use crate::permissions::perm;
use crate::time;

/// `BanHandler.BanType`, values from `schema.json` `enums` (`NULL = -1` is `None` here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum BanType {
    UserId = 0,
    Ip = 1,
}

impl BanType {
    /// `BanHandler.GetBanType`: -1 is `NULL` (`None`), out-of-range values become `UserId`.
    pub fn from_i32(value: i32) -> Option<Self> {
        match value {
            -1 => None,
            1 => Some(Self::Ip),
            _ => Some(Self::UserId),
        }
    }

    /// The ban file name (`BanHandler.GetPath`).
    pub fn file_name(self) -> &'static str {
        match self {
            Self::UserId => "UserIdBans.txt",
            Self::Ip => "IpBans.txt",
        }
    }
}

/// `BanDetails`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BanDetails {
    pub original_name: String,
    /// User id or IP address.
    pub id: String,
    /// `DateTime.Ticks` (UTC) when the ban ends.
    pub expires: i64,
    pub reason: String,
    pub issuer: String,
    /// `DateTime.Ticks` (UTC) when the ban was issued.
    pub issuance_time: i64,
}

impl BanDetails {
    /// A ban issued at `now` for `duration` seconds, as `BanPlayer.BanUser` builds it
    /// (`GetBanExpirationTime((uint)duration)`).
    pub fn new(
        original_name: &str,
        id: &str,
        duration: i64,
        reason: &str,
        issuer: &str,
        now: DateTime<Utc>,
    ) -> Self {
        let issued = time::ticks_from_datetime(now);
        Self {
            original_name: original_name.to_owned(),
            id: id.to_owned(),
            expires: ban_expiration_ticks(issued, duration),
            reason: reason.to_owned(),
            issuer: issuer.to_owned(),
            issuance_time: issued,
        }
    }

    /// `BanDetails.ToString`: the line written to the ban file.
    pub fn to_line(&self) -> String {
        format!(
            "{};{};{};{};{};{}",
            self.original_name.replace(';', ":"),
            self.id.replace(';', ":"),
            self.expires,
            self.reason.replace(';', ":"),
            self.issuer.replace(';', ":"),
            self.issuance_time
        )
    }

    /// `BanHandler.ProcessBanItem`: parses a ban line. `None` for anything that is not six
    /// `;`-separated fields; a user id without `@` gets `@steam`.
    ///
    /// Difference from C#: unparsable tick fields make the line invalid (`None`) instead of
    /// throwing from `Convert.ToInt64`.
    pub fn parse(line: &str, ban_type: BanType) -> Option<Self> {
        if !line.contains(';') {
            return None;
        }
        let fields: Vec<&str> = line.split(';').collect();
        let [name, id, expires, reason, issuer, issued] = fields[..] else {
            return None;
        };
        let mut id = id.trim().to_owned();
        if ban_type == BanType::UserId && !id.contains('@') {
            id.push_str("@steam");
        }
        Some(Self {
            original_name: name.to_owned(),
            id,
            expires: parse_integer_style(expires.trim())?,
            reason: reason.to_owned(),
            issuer: issuer.to_owned(),
            issuance_time: parse_integer_style(issued.trim())?,
        })
    }

    /// The end of the ban as a UTC time.
    pub fn expires_at(&self) -> Option<DateTime<Utc>> {
        time::datetime_from_ticks(self.expires)
    }

    /// `BanHandler.CheckExpiration` without side effects: the ban is still running at `now`.
    pub fn is_active(&self, now_ticks: i64) -> bool {
        self.expires > now_ticks
    }
}

/// .NET `long.Parse`/`Convert.ToInt64` with `NumberStyles.Integer`: surrounding whitespace and
/// one leading sign allowed, digits only.
pub fn parse_integer_style(text: &str) -> Option<i64> {
    let t = text.trim_matches(|c: char| matches!(c, '\u{09}'..='\u{0D}' | ' '));
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: i128 = digits.parse().ok()?;
    i64::try_from(if negative { -value } else { value }).ok()
}

/// `TimeBehaviour.GetBanExpirationTime((uint)duration)` relative to `now_ticks`: the duration
/// is cast to `uint` first (so negative or huge values wrap, as in C#).
pub fn ban_expiration_ticks(now_ticks: i64, duration: i64) -> i64 {
    let seconds = i64::from(duration as u32);
    now_ticks.saturating_add(seconds * time::TICKS_PER_SECOND)
}

/// `Misc.RelativeTimeToSeconds`: a plain integer is multiplied by `default_factor` (the `ban`
/// command passes 60, so `ban x 5` is five minutes); otherwise the last character is a unit:
/// `s`/`S` seconds, `m` minutes, `h`/`H` hours, `d`/`D` days, `M` months (30 days), `y`/`Y`
/// years (365 days). `None` where the C# throws. Multiplication wraps like unchecked C#.
pub fn relative_time_to_seconds(time: &str, default_factor: i32) -> Option<i64> {
    if let Some(value) = parse_integer_style(time) {
        return Some(value.wrapping_mul(i64::from(default_factor)));
    }
    let unit = time.chars().last()?;
    if time.encode_utf16().count() < 2 || unit.len_utf16() != 1 {
        return None;
    }
    let value = parse_integer_style(&time[..time.len() - unit.len_utf8()])?;
    let factor = match unit {
        's' | 'S' => 1,
        'm' => 60,
        'h' | 'H' => 3600,
        'd' | 'D' => 86400,
        'M' => 2_592_000,
        'y' | 'Y' => 31_536_000,
        _ => return None,
    };
    Some(value.wrapping_mul(factor))
}

/// The permission the `ban` command (`BanCommand`) requires for a duration in seconds, as a
/// mask checked with "any" semantics: a kick (0) needs any banning permission, up to an hour
/// `KickingAndShortTermBanning`, up to a day `BanningUpToDay`, longer `LongTermBanning`.
/// Negative durations are clamped to 0 by the command first.
pub fn required_ban_permission(duration: i64) -> u64 {
    const HOUR: i64 = 3600;
    const DAY: i64 = 86400;
    if duration <= 0 {
        perm::KICKING_AND_SHORT_TERM_BANNING | perm::BANNING_UP_TO_DAY | perm::LONG_TERM_BANNING
    } else if duration <= HOUR {
        perm::KICKING_AND_SHORT_TERM_BANNING
    } else if duration <= DAY {
        perm::BANNING_UP_TO_DAY
    } else {
        perm::LONG_TERM_BANNING
    }
}

/// `BanPlayer.ValidateNick`: `(no nick)` for an empty name, non-ASCII characters removed when
/// `ban_nickname_trimunicode` (default true), then cut to `ban_nickname_maxlength` (default 30)
/// UTF-16 units.
pub fn validate_nick(username: &str, max_length: i32, trim_unicode: bool) -> String {
    let mut text: String = if username.is_empty() {
        "(no nick)".to_owned()
    } else {
        username.to_owned()
    };
    if trim_unicode {
        text.retain(|c| c.is_ascii());
    }
    let max = usize::try_from(max_length).unwrap_or(0);
    let mut units = 0;
    let mut cut = text.len();
    for (i, c) in text.char_indices() {
        units += c.len_utf16();
        if units > max {
            cut = i;
            break;
        }
    }
    text.truncate(cut);
    text
}

/// `Misc.ReplaceUnsafeCharacters`: every UTF-16 unit outside 0x20..0x7E becomes `?`.
pub fn replace_unsafe_characters(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let safe = (' '..='~').contains(&c);
            std::iter::repeat_n(
                if safe { c } else { '?' },
                if safe { 1 } else { c.len_utf16() },
            )
        })
        .collect()
}

/// The sanitising `BanHandler.RemoveBan`/`QueryBan` apply to a searched id.
fn sanitize_query(id: &str) -> String {
    id.replace(';', ":")
        .replace(fileio::NEWLINE, "")
        .replace('\n', "")
}

/// `ServerConfigSynchronizer.PredefinedBanTemplate`: a ban preset of the Remote Admin panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredefinedBanTemplate {
    /// Whole minutes (`(int)TimeSpan.TotalMinutes`).
    pub duration: i32,
    /// The largest unit: `1y`, `7d`, `1h`, `5m` or `0s`.
    pub formatted_duration: String,
    pub reason: String,
}

/// `ServerConfigSynchronizer.RefreshRAConfigs` for ban presets: reads
/// `enable_predefined_ban_templates` and `PredefinedBanTemplates` (`- [seconds, reason]`).
/// Returns whether presets are enabled (false when none is valid) and the valid ones.
pub fn predefined_ban_templates(config: &YamlConfig) -> (bool, Vec<PredefinedBanTemplate>) {
    if !config.get_bool("enable_predefined_ban_templates", true) {
        return (false, Vec::new());
    }
    let mut templates = Vec::new();
    for item in config.get_string_list("PredefinedBanTemplates") {
        let Some(parts) = parse_comma_separated_string(&item) else {
            continue;
        };
        let [seconds, reason] = &parts[..] else {
            continue;
        };
        let Some(seconds) = parse_integer_style(seconds).and_then(|s| i32::try_from(s).ok()) else {
            continue;
        };
        if seconds < 0 {
            continue;
        }
        let days = seconds / 86400;
        let formatted_duration = if days / 365 > 0 {
            format!("{}y", days / 365)
        } else if days > 0 {
            format!("{days}d")
        } else if seconds / 3600 % 24 > 0 {
            format!("{}h", seconds / 3600 % 24)
        } else if seconds / 60 % 60 > 0 {
            format!("{}m", seconds / 60 % 60)
        } else {
            format!("{}s", seconds % 60)
        };
        templates.push(PredefinedBanTemplate {
            duration: seconds / 60,
            formatted_duration,
            reason: reason.clone(),
        });
    }
    (!templates.is_empty(), templates)
}

/// `BanHandler`: the two local ban files.
#[derive(Debug, Clone)]
pub struct BanHandler {
    user_ids: LineStore,
    ips: LineStore,
}

impl BanHandler {
    /// `BanHandler.Init`: creates missing ban files, removes blank lines from existing ones and
    /// drops invalid and expired bans (`ValidateBans`).
    pub fn init(
        user_id_path: impl Into<PathBuf>,
        ip_path: impl Into<PathBuf>,
        now: DateTime<Utc>,
    ) -> io::Result<Self> {
        let mut handler = Self {
            user_ids: LineStore::File(user_id_path.into()),
            ips: LineStore::File(ip_path.into()),
        };
        for ban_type in [BanType::UserId, BanType::Ip] {
            let store = handler.store_mut(ban_type);
            if store.exists() {
                if let Some(path) = store.path() {
                    fileio::remove_empty_lines(path)?;
                }
            } else {
                store.write_string("")?;
            }
        }
        handler.remove_expired_bans(now)?;
        Ok(handler)
    }

    /// Ban lists kept in memory only (for tests).
    pub fn in_memory() -> Self {
        Self {
            user_ids: LineStore::Memory(String::new()),
            ips: LineStore::Memory(String::new()),
        }
    }

    /// The ban file of a type (`GetPath`), `None` in memory.
    pub fn path(&self, ban_type: BanType) -> Option<&Path> {
        self.store(ban_type).path()
    }

    fn store(&self, ban_type: BanType) -> &LineStore {
        match ban_type {
            BanType::UserId => &self.user_ids,
            BanType::Ip => &self.ips,
        }
    }

    fn store_mut(&mut self, ban_type: BanType) -> &mut LineStore {
        match ban_type {
            BanType::UserId => &mut self.user_ids,
            BanType::Ip => &mut self.ips,
        }
    }

    /// `BanHandler.IssueBan`: adds the ban, or replaces the existing ban of the same id
    /// (case-sensitive match). `;` in text fields becomes `:` and unsafe characters in the name
    /// and issuer become `?`. An IP ban of `localClient` is refused (`Ok(false)`).
    ///
    /// Differences from C#: line breaks in any field are replaced with spaces so a ban can
    /// never split into two lines, and LabApi's `BanIssuing`/`BanUpdating` events are not
    /// raised (no plugin API yet).
    pub fn issue_ban(&mut self, mut ban: BanDetails, ban_type: BanType) -> io::Result<bool> {
        if ban_type == BanType::Ip && ban.id.eq_ignore_ascii_case("localClient") {
            return Ok(false);
        }
        let one_line = |s: &str| s.replace(['\r', '\n'], " ");
        ban.original_name =
            replace_unsafe_characters(&one_line(&ban.original_name).replace(';', ":"));
        ban.issuer = replace_unsafe_characters(&one_line(&ban.issuer).replace(';', ":"));
        ban.reason = one_line(&ban.reason).replace(';', ":");
        ban.id = one_line(&ban.id).replace(';', ":").trim().to_owned();
        if ban_type == BanType::UserId && !ban.id.contains('@') {
            ban.id.push_str("@steam");
        }
        let store = self.store_mut(ban_type);
        let mut lines = store.read()?;
        lines.retain(|line| {
            BanDetails::parse(line, ban_type).is_none_or(|entry| entry.id != ban.id)
        });
        lines.push(ban.to_line());
        store.write(lines.iter().filter(|l| !fileio::is_blank_line(l)))?;
        Ok(true)
    }

    /// `BanHandler.RemoveBan`: removes every ban of `id` (exact match after sanitising), and
    /// with it every line that is not a valid ban.
    pub fn remove_ban(&mut self, id: &str, ban_type: BanType) -> io::Result<()> {
        let id = sanitize_query(id);
        let store = self.store_mut(ban_type);
        let lines = store.read()?;
        let kept: Vec<&String> = lines
            .iter()
            .filter(|l| BanDetails::parse(l, ban_type).is_some_and(|b| b.id != id))
            .collect();
        store.write(kept)
    }

    /// `BanHandler.GetBans`: every valid ban line, expired ones included.
    pub fn get_bans(&self, ban_type: BanType) -> io::Result<Vec<BanDetails>> {
        Ok(self
            .store(ban_type)
            .read()?
            .iter()
            .filter_map(|l| BanDetails::parse(l, ban_type))
            .collect())
    }

    /// `BanHandler.GetBan`: the first ban of `id`, compared case-insensitively.
    pub fn get_ban(&self, id: &str, ban_type: BanType) -> io::Result<Option<BanDetails>> {
        Ok(self
            .get_bans(ban_type)?
            .into_iter()
            .find(|b| b.id.eq_ignore_ascii_case(id)))
    }

    /// `BanHandler.CheckExpiration`: true while the ban runs; an expired ban is removed from
    /// the file of `ban_type` (`None` is `BanType.NULL`, which only checks).
    pub fn check_expiration(
        &mut self,
        ban: &BanDetails,
        ban_type: Option<BanType>,
        now: DateTime<Utc>,
    ) -> io::Result<bool> {
        if ban.is_active(time::ticks_from_datetime(now)) {
            return Ok(true);
        }
        if let Some(ban_type) = ban_type {
            self.remove_ban(&ban.id, ban_type)?;
        }
        Ok(false)
    }

    /// `BanHandler.QueryBan`: the active user id ban and IP ban, by exact id. Expired bans
    /// found this way are removed from their file.
    pub fn query_ban(
        &mut self,
        user_id: Option<&str>,
        ip: Option<&str>,
        now: DateTime<Utc>,
    ) -> io::Result<(Option<BanDetails>, Option<BanDetails>)> {
        let find = |this: &mut Self, query: Option<&str>, ban_type: BanType| {
            let Some(query) = query.filter(|q| !q.is_empty()) else {
                return Ok(None);
            };
            let query = sanitize_query(query);
            let Some(ban) = this.get_bans(ban_type)?.into_iter().find(|b| b.id == query) else {
                return Ok(None);
            };
            Ok::<_, io::Error>(
                this.check_expiration(&ban, Some(ban_type), now)?
                    .then_some(ban),
            )
        };
        let user = find(self, user_id, BanType::UserId)?;
        let ip = find(self, ip, BanType::Ip)?;
        Ok((user, ip))
    }

    /// `BanHandler.ValidateBans(BanType)`: rewrites the file without invalid or expired lines.
    pub fn validate_bans(&mut self, ban_type: BanType, now: DateTime<Utc>) -> io::Result<()> {
        let now = time::ticks_from_datetime(now);
        let store = self.store_mut(ban_type);
        let lines = store.read()?;
        let kept: Vec<&String> = lines
            .iter()
            .filter(|l| BanDetails::parse(l, ban_type).is_some_and(|b| b.is_active(now)))
            .collect();
        store.write(kept)
    }

    /// `BanHandler.ValidateBans()`: both files.
    pub fn remove_expired_bans(&mut self, now: DateTime<Utc>) -> io::Result<()> {
        self.validate_bans(BanType::UserId, now)?;
        self.validate_bans(BanType::Ip, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileio::test_dir::TestDir;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 14, 12, 0, 0).unwrap()
    }

    #[test]
    fn line_round_trip() {
        let ban = BanDetails::new("Na;me", "1@steam", 3600, "r;eason", "Admin", now());
        let line = ban.to_line();
        let t = time::ticks_from_datetime(now());
        assert_eq!(
            line,
            format!(
                "Na:me;1@steam;{};r:eason;Admin;{t}",
                t + 3600 * time::TICKS_PER_SECOND
            )
        );
        let parsed = BanDetails::parse(&line, BanType::UserId).unwrap();
        assert_eq!(parsed.original_name, "Na:me");
        assert_eq!(parsed.expires, ban.expires);
        assert_eq!(
            parsed.expires_at().unwrap(),
            now() + chrono::Duration::hours(1)
        );
    }

    #[test]
    fn parse_rules() {
        let steam = BanDetails::parse("n; 7656 ; 5 ;r;i; 3 ", BanType::UserId).unwrap();
        assert_eq!(steam.id, "7656@steam");
        assert_eq!((steam.expires, steam.issuance_time), (5, 3));
        let ip = BanDetails::parse("n;1.2.3.4;5;r;i;3", BanType::Ip).unwrap();
        assert_eq!(ip.id, "1.2.3.4");
        assert!(BanDetails::parse("n;1.2.3.4;5;r;i", BanType::Ip).is_none());
        assert!(BanDetails::parse("n;a;b;c;d;e;f", BanType::Ip).is_none());
        assert!(BanDetails::parse("n;a;x;r;i;3", BanType::Ip).is_none());
        assert!(BanDetails::parse("", BanType::Ip).is_none());
    }

    #[test]
    fn relative_time() {
        assert_eq!(relative_time_to_seconds("5", 60), Some(300));
        assert_eq!(relative_time_to_seconds("-5", 60), Some(-300));
        assert_eq!(relative_time_to_seconds("30s", 60), Some(30));
        assert_eq!(relative_time_to_seconds("2m", 60), Some(120));
        assert_eq!(relative_time_to_seconds("2M", 60), Some(5_184_000));
        assert_eq!(relative_time_to_seconds("3h", 1), Some(10_800));
        assert_eq!(relative_time_to_seconds("1D", 1), Some(86_400));
        assert_eq!(relative_time_to_seconds("1y", 1), Some(31_536_000));
        assert_eq!(relative_time_to_seconds("1w", 1), None);
        assert_eq!(relative_time_to_seconds("h", 1), None);
        assert_eq!(relative_time_to_seconds("", 1), None);
        assert_eq!(relative_time_to_seconds("xh", 1), None);
    }

    #[test]
    fn helpers() {
        assert_eq!(
            required_ban_permission(0),
            perm::KICKING_AND_SHORT_TERM_BANNING
                | perm::BANNING_UP_TO_DAY
                | perm::LONG_TERM_BANNING
        );
        assert_eq!(
            required_ban_permission(3600),
            perm::KICKING_AND_SHORT_TERM_BANNING
        );
        assert_eq!(required_ban_permission(3601), perm::BANNING_UP_TO_DAY);
        assert_eq!(required_ban_permission(86400), perm::BANNING_UP_TO_DAY);
        assert_eq!(required_ban_permission(86401), perm::LONG_TERM_BANNING);
        assert_eq!(validate_nick("", 30, true), "(no nick)");
        assert_eq!(validate_nick("Привет Bob", 30, true), " Bob");
        assert_eq!(validate_nick("abcdef", 3, true), "abc");
        assert_eq!(validate_nick("ab😀c", 3, false), "ab");
        assert_eq!(replace_unsafe_characters("a\tb😀é"), "a?b???");
        // (uint)-1 wraps to 4294967295 seconds.
        assert_eq!(
            ban_expiration_ticks(0, -1),
            4_294_967_295 * time::TICKS_PER_SECOND
        );
        assert_eq!(BanType::from_i32(-1), None);
        assert_eq!(BanType::from_i32(7), Some(BanType::UserId));
        assert_eq!(BanType::from_i32(1), Some(BanType::Ip));
    }

    #[test]
    fn ban_expiry_uses_numeric_order() {
        let date = now();
        let ticks = time::ticks_from_datetime(date);
        let mut ban = BanDetails::new("Player", "player@steam", 60, "reason", "issuer", date);
        for expiry in [i64::MIN, ticks - 1, ticks] {
            ban.expires = expiry;
            assert!(!ban.is_active(ticks));
        }
        for expiry in [ticks + 1, i64::MAX] {
            ban.expires = expiry;
            assert!(ban.is_active(ticks));
        }
    }

    #[test]
    fn reissuing_a_ban_matches_the_persisted_id() {
        let date = now();
        let mut handler = BanHandler::in_memory();
        for (id, reason) in [("guest;profile", "old"), ("guest:profile@steam", "new")] {
            let ban = BanDetails::new("Player", id, 60, reason, "Issuer", date);
            handler.issue_ban(ban, BanType::UserId).unwrap();
        }
        let bans = handler.get_bans(BanType::UserId).unwrap();
        assert_eq!(bans.len(), 1);
        assert_eq!(bans[0].reason, "new");
    }

    #[test]
    fn issue_query_remove() {
        let dir = TestDir::new("bans");
        let users = dir.join("UserIdBans.txt");
        let ips = dir.join("IpBans.txt");
        let mut bans = BanHandler::init(&users, &ips, now()).unwrap();
        assert!(users.exists() && ips.exists());

        let ban = BanDetails::new("Bob", "1@steam", 3600, "spam", "Admin", now());
        assert!(bans.issue_ban(ban.clone(), BanType::UserId).unwrap());
        let ip_ban = BanDetails::new("Bob", "1.2.3.4", 60, "spam", "Admin", now());
        assert!(bans.issue_ban(ip_ban, BanType::Ip).unwrap());
        let local = BanDetails::new("Bob", "LOCALCLIENT", 60, "x", "Admin", now());
        assert!(!bans.issue_ban(local, BanType::Ip).unwrap());

        let (user, ip) = bans
            .query_ban(Some("1@steam"), Some("1.2.3.4"), now())
            .unwrap();
        assert_eq!(user.unwrap().reason, "spam");
        assert!(ip.is_some());
        assert_eq!(
            bans.query_ban(Some("1@STEAM"), None, now()).unwrap(),
            (None, None)
        );
        assert!(bans.get_ban("1@STEAM", BanType::UserId).unwrap().is_some());

        // Re-issuing replaces the old ban.
        let longer = BanDetails::new("Bob", "1@steam", 7200, "again", "Admin", now());
        bans.issue_ban(longer, BanType::UserId).unwrap();
        let all = bans.get_bans(BanType::UserId).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].reason, "again");

        // Two minutes later the IP ban has expired: the query removes it from the file.
        let later = now() + chrono::Duration::minutes(2);
        let (user, ip) = bans
            .query_ban(Some("1@steam"), Some("1.2.3.4"), later)
            .unwrap();
        assert!(user.is_some() && ip.is_none());
        assert!(bans.get_bans(BanType::Ip).unwrap().is_empty());

        bans.remove_ban("1@steam", BanType::UserId).unwrap();
        assert!(bans.get_bans(BanType::UserId).unwrap().is_empty());
    }

    #[test]
    fn init_validates_files() {
        let dir = TestDir::new("bans-validate");
        let users = dir.join("UserIdBans.txt");
        let ips = dir.join("IpBans.txt");
        let t = time::ticks_from_datetime(now());
        fileio::write_string(
            &users,
            &format!(
                "a;1;{};r;i;0\n\n   \ngarbage\nb;2@steam;{};r;i;0\n",
                t + 1,
                t - 1
            ),
        )
        .unwrap();
        let bans = BanHandler::init(&users, &ips, now()).unwrap();
        assert_eq!(
            fileio::read_lines(&users).unwrap(),
            [format!("a;1;{};r;i;0", t + 1)]
        );
        assert_eq!(bans.get_bans(BanType::UserId).unwrap()[0].id, "1@steam");
    }

    #[test]
    fn sanitises_new_bans() {
        let mut bans = BanHandler::in_memory();
        let ban = BanDetails::new("Bö\nb", "9@steam", 60, "line\r\nbreak;", "Ad;min", now());
        bans.issue_ban(ban, BanType::UserId).unwrap();
        let stored = bans.get_bans(BanType::UserId).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].original_name, "B? b");
        assert_eq!(stored[0].reason, "line  break:");
        assert_eq!(stored[0].issuer, "Ad:min");
    }

    #[test]
    fn ban_templates() {
        let config = YamlConfig::from_text(
            "PredefinedBanTemplates:\n - [0, Kick]\n - [3600, One hour]\n - [90, a, b]\n \
             - [-1, x]\n - [604800, Week]\n - [63072000, Two years]\n - [150, Mins]\n",
        );
        let (enabled, templates) = predefined_ban_templates(&config);
        assert!(enabled);
        let summary: Vec<(i32, &str, &str)> = templates
            .iter()
            .map(|t| (t.duration, t.formatted_duration.as_str(), t.reason.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                (0, "0s", "Kick"),
                (60, "1h", "One hour"),
                (10080, "7d", "Week"),
                (1_051_200, "2y", "Two years"),
                (2, "2m", "Mins"),
            ]
        );
        let off = YamlConfig::from_text("enable_predefined_ban_templates: false\n");
        assert_eq!(predefined_ban_templates(&off), (false, Vec::new()));
        assert!(!predefined_ban_templates(&YamlConfig::from_text("")).0);
    }
}
