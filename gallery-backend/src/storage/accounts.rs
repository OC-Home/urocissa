//! Durable administrator identities. No access to the gallery or its write queue.
pub mod devices;
pub mod uploads;

use anyhow::{Context, Result, ensure};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use chrono::Utc;
use rand::{TryRng, rngs::SysRng};
use redb::{
    Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition,
    WriteTransaction,
};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};
use uuid::Uuid;

type Strings = TableDefinition<'static, &'static str, &'static str>;
const USERS: Strings = TableDefinition::new("accounts");
const NAMES: Strings = TableDefinition::new("login_names");
const SESSIONS: Strings = TableDefinition::new("sessions");
const EVENTS: Strings = TableDefinition::new("events");
pub const LIFETIME: i64 = 7 * 86400;

#[derive(Debug, PartialEq)]
pub enum Rejection {
    Invalid,
    Credentials,
    Conflict,
    Missing,
    Revoked,
}
impl std::fmt::Display for Rejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Rejection {}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub enabled: bool,
    pub last_login: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct Account {
    profile: Profile,
    password: String,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct Session {
    id: String,
    version: u64,
    expires: i64,
    previous_login: Option<i64>,
    #[serde(default)]
    device_id: Option<Uuid>,
}

#[derive(Clone)]
pub struct Identity {
    pub profile: Profile,
    pub expires: i64,
    pub previous_login: Option<i64>,
    pub csrf: String,
    pub device_id: Option<Uuid>,
    key: String,
    version: u64,
}

#[derive(Clone)]
pub struct Accounts {
    db: Arc<Database>,
    dummy_hash: Arc<String>,
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    SysRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| anyhow::anyhow!("system RNG unavailable"))?;
    Ok(bytes)
}

fn hash_password(password: &str) -> Result<String> {
    let salt =
        SaltString::encode_b64(&random::<16>()?).map_err(|_| anyhow::anyhow!("invalid salt"))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| anyhow::anyhow!("password hashing failed"))
}

fn verify(password: &str, encoded: &str) -> Result<()> {
    let hash =
        PasswordHash::new(encoded).map_err(|_| anyhow::anyhow!("invalid password record"))?;
    ensure!(
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok(),
        Rejection::Credentials
    );
    Ok(())
}

fn password_issue(password: &str) -> Option<&'static str> {
    if password.trim().chars().count() < 12 {
        Some(
            "Password too short. Use at least 12 characters excluding leading and trailing whitespace.",
        )
    } else if password.len() > 256 {
        Some("Password too long. Use at most 256 UTF-8 bytes including whitespace.")
    } else {
        None
    }
}

fn new_hash(password: &str) -> Result<String> {
    ensure!(password_issue(password).is_none(), Rejection::Invalid);
    hash_password(password)
}

fn valid_username(username: &str) -> bool {
    (1..=48).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

// Parse only the two bootstrap settings. Values are literal, without shell
// expansion or escapes. Never include the original line in an error.
fn admin_value(value: &str) -> Result<&str> {
    let value = value.trim();
    if let Some(quote @ ('\'' | '"')) = value.chars().next() {
        let (literal, rest) = value[1..]
            .split_once(quote)
            .context("Unclosed quote in administrator settings")?;
        let rest = rest.trim_start();
        ensure!(
            rest.is_empty() || rest.starts_with('#'),
            "Invalid text after quoted administrator setting"
        );
        return Ok(literal);
    }
    Ok(value.split_once(" #").map_or(value, |(v, _)| v.trim_end()))
}

fn display_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(
        (1..=48).contains(&name.chars().count()) && !name.chars().any(char::is_control),
        Rejection::Invalid
    );
    Ok(name.to_owned())
}

fn get_user(table: &impl ReadableTable<&'static str, &'static str>, id: &str) -> Result<Account> {
    let user = table.get(id)?.ok_or(Rejection::Missing)?;
    Ok(serde_json::from_str(user.value())?)
}

fn audit(tx: &WriteTransaction, actor: &str, target: &str, action: &str) -> Result<()> {
    let key = format!("{}-{}", Utc::now().timestamp_millis(), Uuid::new_v4());
    let event = serde_json::json!({"actor":actor,"target":target,"action":action,"success":true});
    tx.open_table(EVENTS)?
        .insert(key.as_str(), event.to_string().as_str())?;
    Ok(())
}

fn insert_user(
    tx: &WriteTransaction,
    actor: &str,
    username: &str,
    name: &str,
    hash: String,
) -> Result<Profile> {
    let username = username.trim().to_ascii_lowercase();
    ensure!(valid_username(&username), Rejection::Invalid);
    let id = Uuid::new_v4().to_string();
    let profile = Profile {
        id: id.clone(),
        username,
        display_name: display_name(name)?,
        enabled: true,
        last_login: None,
    };
    let account = Account {
        profile: profile.clone(),
        password: hash,
        version: 0,
    };
    ensure!(
        tx.open_table(NAMES)?
            .insert(profile.username.as_str(), id.as_str())?
            .is_none(),
        Rejection::Conflict
    );
    tx.open_table(USERS)?
        .insert(id.as_str(), serde_json::to_string(&account)?.as_str())?;
    audit(tx, actor, &id, "create")?;
    Ok(profile)
}

// Check authorization again inside every mutation transaction. Password hashing
// happens before opening it, without preventing other writers from committing.
fn current(tx: &WriteTransaction, actor: &Identity) -> Result<Account> {
    let account = get_user(&tx.open_table(USERS)?, &actor.profile.id)?;
    ensure!(
        account.profile.enabled
            && actor.version == account.version
            && actor.expires > Utc::now().timestamp()
            && tx.open_table(SESSIONS)?.get(actor.key.as_str())?.is_some()
            && devices::valid_device_in_write(tx, actor, Utc::now().timestamp())?,
        Rejection::Revoked
    );
    Ok(account)
}

impl Accounts {
    pub fn open(root: &Path, legacy: Option<&str>) -> Result<Self> {
        let dir = root.join("db");
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("auth.redb");
        let marker = root.join(".accounts-initialized");
        let initialized = marker.try_exists()?;
        ensure!(
            !initialized || file.is_file(),
            "Missing auth.redb, restore it from backup"
        );
        let db = if file.try_exists()? {
            Database::open(&file)?
        } else {
            Database::create(&file)?
        };
        let tx = db.begin_write()?;
        let empty = tx.open_table(USERS)?.is_empty()?;
        ensure!(
            !initialized || !empty,
            "Empty identity database, restore it from backup"
        );
        tx.open_table(NAMES)?;
        tx.open_table(SESSIONS)?;
        uploads::initialize(&tx)?;
        devices::initialize(&tx)?;
        if empty && let Some(password) = legacy.filter(|s| !s.is_empty()) {
            insert_user(
                &tx,
                "migration",
                "admin",
                "管理员",
                hash_password(password)?,
            )?;
        }
        let ready = !tx.open_table(USERS)?.is_empty()?;
        tx.commit()?;
        if ready && !initialized {
            std::fs::write(marker, b"1")?;
        }
        Ok(Self {
            db: Arc::new(db),
            dummy_hash: Arc::new(hash_password("unavailable")?),
        })
    }

    pub fn ready(&self) -> Result<bool> {
        Ok(!self.db.begin_read()?.open_table(USERS)?.is_empty()?)
    }

    fn first_admin_from_env(&self, root: &Path, settings: &str) -> Result<()> {
        if self.ready()? {
            return Ok(());
        }
        let (mut username, mut password) = ("", "");
        for line in settings.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "ADMIN_USER" => username = admin_value(value)?,
                "ADMIN_PASSWORD" => password = admin_value(value)?,
                _ => {}
            }
        }
        if username.is_empty() && password.is_empty() {
            return Ok(());
        }
        ensure!(
            !username.is_empty() && !password.is_empty(),
            "Set both ADMIN_USER and ADMIN_PASSWORD in .env, or leave both empty"
        );
        ensure!(
            valid_username(username),
            "Invalid ADMIN_USER (use 1-48 letters, digits, dots, underscores or hyphens)"
        );
        if let Some(issue) = password_issue(password) {
            anyhow::bail!("Invalid ADMIN_PASSWORD. {issue}");
        }
        self.bootstrap(root, username, password, false)?;
        println!("First administrator created. Clear ADMIN_USER and ADMIN_PASSWORD in .env.");
        Ok(())
    }

    pub fn bootstrap(
        &self,
        root: &Path,
        username: &str,
        password: &str,
        recover: bool,
    ) -> Result<()> {
        let hash = new_hash(password)?;
        let tx = self.db.begin_write()?;
        if recover {
            let id = tx
                .open_table(NAMES)?
                .get(username.trim().to_ascii_lowercase().as_str())?
                .context("unknown account")?
                .value()
                .to_owned();
            let mut user = get_user(&tx.open_table(USERS)?, &id)?;
            user.password = hash;
            user.version += 1;
            user.profile.enabled = true;
            tx.open_table(USERS)?
                .insert(id.as_str(), serde_json::to_string(&user)?.as_str())?;
            audit(&tx, "console", &id, "recover")?;
        } else {
            ensure!(
                tx.open_table(USERS)?.is_empty()?,
                "Already initialized. Use admin recover instead."
            );
            insert_user(&tx, "console", username, username, hash)?;
        }
        tx.commit()?;
        std::fs::write(root.join(".accounts-initialized"), b"1")?;
        Ok(())
    }

    pub fn login(&self, username: &str, password: &str, now: i64) -> Result<String> {
        let name = username.trim().to_ascii_lowercase();
        let read = self.db.begin_read()?;
        let Some(id) = read.open_table(NAMES)?.get(name.as_str())? else {
            let _ = verify(password, &self.dummy_hash);
            return Err(Rejection::Credentials.into());
        };
        let id = id.value().to_owned();
        let before = get_user(&read.open_table(USERS)?, &id)?;
        verify(password, &before.password)?;
        let token = blake3::hash(&random::<32>()?).to_hex().to_string();
        let key = blake3::hash(token.as_bytes()).to_hex();
        let tx = self.db.begin_write()?;
        let mut user = get_user(&tx.open_table(USERS)?, &id)?;
        ensure!(
            user.profile.enabled && before.version == user.version,
            Rejection::Credentials
        );
        let session = Session {
            id: id.clone(),
            version: user.version,
            expires: now + LIFETIME,
            previous_login: user.profile.last_login,
            device_id: None,
        };
        user.profile.last_login = Some(now);
        tx.open_table(USERS)?
            .insert(id.as_str(), serde_json::to_string(&user)?.as_str())?;
        {
            let mut sessions = tx.open_table(SESSIONS)?;
            sessions.retain(|_, raw| {
                serde_json::from_str::<Session>(raw).is_ok_and(|s| s.expires > now)
            })?;
            sessions.insert(key.as_str(), serde_json::to_string(&session)?.as_str())?;
        }
        audit(&tx, &id, &id, "login")?;
        tx.commit()?;
        Ok(token)
    }

    pub fn identify(&self, token: &str, now: i64) -> Result<Option<Identity>> {
        if token.len() != 64 {
            return Ok(None);
        }
        let key = blake3::hash(token.as_bytes()).to_hex().to_string();
        let tx = self.db.begin_read()?;
        let Some(value) = tx.open_table(SESSIONS)?.get(key.as_str())? else {
            return Ok(None);
        };
        let session: Session = serde_json::from_str(value.value())?;
        if session.expires <= now {
            return Ok(None);
        }
        let user = get_user(&tx.open_table(USERS)?, &session.id)?;
        if !user.profile.enabled || user.version != session.version {
            return Ok(None);
        }
        if let Some(id) = session.device_id
            && !devices::valid_device(
                &tx.open_table(devices::DEVICES)?,
                &session.id,
                id,
                session.version,
                now,
            )?
        {
            return Ok(None);
        }
        Ok(Some(Identity {
            profile: user.profile,
            expires: session.expires,
            previous_login: session.previous_login,
            device_id: session.device_id,
            csrf: blake3::hash(format!("csrf:{token}").as_bytes())
                .to_hex()
                .to_string(),
            key,
            version: user.version,
        }))
    }

    pub fn logout(&self, actor: &Identity) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(SESSIONS)?.remove(actor.key.as_str())?;
        audit(&tx, &actor.profile.id, &actor.profile.id, "logout")?;
        Ok(tx.commit()?)
    }

    pub fn list(&self, query: &str) -> Result<Vec<Profile>> {
        let tx = self.db.begin_read()?;
        let table = tx.open_table(USERS)?;
        let q = query.trim().to_lowercase();
        let mut rows = vec![];
        for item in table.iter()? {
            let user: Account = serde_json::from_str(item?.1.value())?;
            if user.profile.username.contains(&q)
                || user.profile.display_name.to_lowercase().contains(&q)
            {
                rows.push(user.profile);
            }
        }
        rows.sort_by(|a, b| a.username.cmp(&b.username));
        Ok(rows)
    }

    pub fn rename(&self, actor: &Identity, name: &str) -> Result<Profile> {
        let tx = self.db.begin_write()?;
        let mut user = current(&tx, actor)?;
        user.profile.display_name = display_name(name)?;
        let id = &user.profile.id;
        tx.open_table(USERS)?
            .insert(id.as_str(), serde_json::to_string(&user)?.as_str())?;
        audit(&tx, id, id, "rename")?;
        tx.commit()?;
        Ok(user.profile)
    }

    fn confirm(&self, actor: &Identity, password: &str) -> Result<()> {
        let user = get_user(&self.db.begin_read()?.open_table(USERS)?, &actor.profile.id)?;
        ensure!(user.version == actor.version, Rejection::Revoked);
        verify(password, &user.password)
    }

    pub fn create(
        &self,
        actor: &Identity,
        proof: &str,
        username: &str,
        name: &str,
        password: &str,
    ) -> Result<Profile> {
        self.confirm(actor, proof)?;
        let hash = new_hash(password)?;
        let tx = self.db.begin_write()?;
        current(&tx, actor)?;
        let result = insert_user(&tx, &actor.profile.id, username, name, hash)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn change(
        &self,
        actor: &Identity,
        proof: &str,
        target: &str,
        change: Change,
    ) -> Result<Profile> {
        self.confirm(actor, proof)?;
        let own = target == actor.profile.id;
        let (action, hash, enabled) = match change {
            Change::Password(p) if own => ("password", Some(new_hash(&p)?), None),
            Change::Reset(p) if !own => ("reset", Some(new_hash(&p)?), None),
            Change::Enabled(enabled) if !own => (
                if enabled { "enable" } else { "disable" },
                None,
                Some(enabled),
            ),
            _ => return Err(Rejection::Invalid.into()),
        };
        let tx = self.db.begin_write()?;
        // The caller must still be enabled, and cannot disable themselves.
        current(&tx, actor)?;
        let mut user = get_user(&tx.open_table(USERS)?, target)?;
        if let Some(hash) = hash {
            user.password = hash;
        }
        if let Some(enabled) = enabled {
            user.profile.enabled = enabled;
        }
        user.version += 1;
        tx.open_table(USERS)?
            .insert(target, serde_json::to_string(&user)?.as_str())?;
        audit(&tx, &actor.profile.id, target, action)?;
        tx.commit()?;
        Ok(user.profile)
    }
}

pub enum Change {
    Password(String),
    Reset(String),
    Enabled(bool),
}
fn load_accounts() -> Result<Accounts> {
    use crate::public::{
        constant::storage::get_data_path,
        structure::config::{APP_CONFIG, AppConfig},
    };
    let legacy = APP_CONFIG
        .get()
        .context("configuration not loaded")?
        .read()
        .map_err(|_| anyhow::anyhow!("configuration poisoned"))?
        .private
        .password
        .clone();
    let accounts = Accounts::open(get_data_path(), legacy.as_deref())?;
    if legacy.is_some() {
        AppConfig::mutate(|config| {
            config.private.password = None;
            Ok(())
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    Ok(accounts)
}

pub fn load() -> Result<Accounts> {
    let accounts = load_accounts()?;
    if !accounts.ready()?
        && let Some(file) = std::env::var_os("UROCISSA_ADMIN_ENV_FILE")
        && Path::new(&file).try_exists()?
    {
        let settings =
            std::fs::read_to_string(file).context("Cannot read administrator .env file")?;
        accounts
            .first_admin_from_env(crate::public::constant::storage::get_data_path(), &settings)?;
    }
    if !accounts.ready()? {
        log::warn!("Gallery locked. Stop the server and run urocissa admin init <username>.");
    }
    Ok(accounts)
}

fn prompt_new_password() -> Result<String> {
    loop {
        let password =
            rpassword::prompt_password("New password (12+ characters, max 256 bytes): ")?;
        ensure!(
            !password.is_empty(),
            "Empty password. Cancelled without saving."
        );
        if let Some(issue) = password_issue(&password) {
            eprintln!("{issue}");
            continue;
        }
        if password == rpassword::prompt_password("Confirm password: ")? {
            return Ok(password);
        }
        eprintln!("Passwords do not match. Please try again.");
    }
}

pub fn cli() -> Result<()> {
    use crate::public::{constant::storage::get_data_path, structure::config::AppConfig};
    let args: Vec<_> = std::env::args().collect();
    let from_env = args.len() == 3 && args[2] == "init-from-env";
    ensure!(
        from_env || (args.len() == 4 && matches!(args[2].as_str(), "init" | "recover")),
        "Usage: urocissa admin <init|recover> <username> or urocissa admin init-from-env"
    );
    AppConfig::init();
    let accounts = load_accounts()?;
    if from_env {
        let settings = std::io::read_to_string(std::io::stdin())?;
        return accounts.first_admin_from_env(get_data_path(), &settings);
    }
    let recover = args[2] == "recover";
    ensure!(
        recover || !accounts.ready()?,
        "Administrator already exists"
    );
    ensure!(
        valid_username(&args[3]),
        "Invalid username. Use 1-48 letters, digits, dots, underscores or hyphens."
    );
    let pass = prompt_new_password()?;
    accounts.bootstrap(get_data_path(), &args[3], &pass, recover)?;
    println!("Administrator saved.");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const PASS: &str = "a unique sample password";
    const NEXT: &str = "another sample password";

    #[test]
    fn password_feedback_distinguishes_character_and_byte_limits() {
        assert!(
            password_issue(" 12345678901 ")
                .unwrap()
                .contains("12 characters")
        );
        assert!(password_issue("123456789012").is_none());
        assert!(password_issue(&"界".repeat(12)).is_none());
        assert!(password_issue(&"x".repeat(256)).is_none());
        assert!(
            password_issue(&"界".repeat(86))
                .unwrap()
                .contains("256 UTF-8 bytes")
        );
    }

    #[test]
    fn env_creates_once_and_preserves_changed_password_and_sessions() -> Result<()> {
        let dir = tempdir()?;
        let now = Utc::now().timestamp();
        let settings = "ADMIN_USER = 'Owner'\nADMIN_PASSWORD='a $tricky # pass=密码' # test";
        let db = Accounts::open(dir.path(), None)?;
        db.first_admin_from_env(dir.path(), settings)?;
        assert!(dir.path().join(".accounts-initialized").exists());
        let token = db.login("owner", "a $tricky # pass=密码", now)?;
        let actor = db.identify(&token, now)?.unwrap();
        db.change(
            &actor,
            "a $tricky # pass=密码",
            &actor.profile.id,
            Change::Password(NEXT.into()),
        )?;
        let current = db.login("owner", NEXT, now)?;
        drop(db);
        let db = Accounts::open(dir.path(), None)?;
        db.first_admin_from_env(dir.path(), settings)?;
        db.first_admin_from_env(
            dir.path(),
            "ADMIN_USER=other\nADMIN_PASSWORD=another sample password",
        )?;
        assert_eq!(db.list("")?.len(), 1);
        assert!(db.identify(&current, now)?.is_some());
        assert!(db.login("owner", NEXT, now).is_ok());
        assert!(db.login("owner", "a $tricky # pass=密码", now).is_err());
        Ok(())
    }

    #[test]
    fn env_errors_do_not_disclose_passwords_or_unlock_the_gallery() -> Result<()> {
        let dir = tempdir()?;
        let db = Accounts::open(dir.path(), None)?;
        db.first_admin_from_env(dir.path(), "ADMIN_USER=\nADMIN_PASSWORD=")?;
        for settings in [
            "ADMIN_USER=owner",
            "ADMIN_PASSWORD=secret-very-long",
            "ADMIN_USER=bad user\nADMIN_PASSWORD=secret-very-long",
            "ADMIN_USER=owner\nADMIN_PASSWORD=secret",
            "ADMIN_USER=owner\nADMIN_PASSWORD='secret-unfinished",
            &format!("ADMIN_USER=owner\nADMIN_PASSWORD=secret{}", "a".repeat(251)),
        ] {
            let error = db.first_admin_from_env(dir.path(), settings).unwrap_err();
            assert!(!format!("{error:#}").contains("secret"));
        }
        assert!(!db.ready()?);
        assert!(!dir.path().join(".accounts-initialized").exists());
        Ok(())
    }

    #[test]
    fn legacy_password_takes_priority_over_env() -> Result<()> {
        let dir = tempdir()?;
        let db = Accounts::open(dir.path(), Some("legacy"))?;
        db.first_admin_from_env(
            dir.path(),
            "ADMIN_USER=other\nADMIN_PASSWORD=another sample password",
        )?;
        assert_eq!(db.list("")?.len(), 1);
        assert!(db.login("admin", "legacy", Utc::now().timestamp()).is_ok());
        Ok(())
    }

    #[test]
    fn migration_sessions_survive_restart_but_expire_and_revoke() -> Result<()> {
        let dir = tempdir()?;
        let now = Utc::now().timestamp();
        let token = {
            let db = Accounts::open(dir.path(), Some("old"))?;
            db.login("admin", "old", now)?
        };
        let db = Accounts::open(dir.path(), Some("do not overwrite"))?;
        assert!(db.login("admin", "do not overwrite", now).is_err());
        assert!(db.identify(&token, now + LIFETIME - 1)?.is_some());
        assert!(db.identify(&token, now + LIFETIME)?.is_none());
        let admin = db.identify(&token, now)?.unwrap();
        assert!(
            db.change(&admin, "old", &admin.profile.id, Change::Enabled(false))
                .is_err()
        );
        db.logout(&admin)?;
        assert!(db.identify(&token, now)?.is_none());
        Ok(())
    }

    #[test]
    fn recovery_revokes_sessions_and_missing_database_fails_closed() -> Result<()> {
        let dir = tempdir()?;
        let now = Utc::now().timestamp();
        let db = Accounts::open(dir.path(), Some(PASS))?;
        let token = db.login("admin", PASS, now)?;
        db.bootstrap(dir.path(), "admin", NEXT, true)?;
        assert!(db.identify(&token, now)?.is_none());
        assert!(db.login("admin", PASS, now).is_err());
        assert!(db.login("admin", NEXT, now).is_ok());
        drop(db);
        std::fs::rename(dir.path().join("db/auth.redb"), dir.path().join("backup"))?;
        assert!(Accounts::open(dir.path(), Some(PASS)).is_err());
        assert!(!dir.path().join("db/auth.redb").exists());
        Ok(())
    }

    #[test]
    fn only_target_sessions_are_revoked() -> Result<()> {
        let dir = tempdir()?;
        let now = Utc::now().timestamp();
        let db = Accounts::open(dir.path(), None)?;
        assert!(!db.ready()?);
        db.bootstrap(dir.path(), "A", PASS, false)?;
        assert!(db.bootstrap(dir.path(), "B", PASS, false).is_err());
        let a = db.login("a", PASS, now)?;
        let actor = db.identify(&a, now)?.unwrap();
        let b = db.create(&actor, PASS, "B", "陈宇", PASS)?;
        assert!(db.create(&actor, PASS, "b", "duplicate", PASS).is_err());
        assert_eq!(db.list("陈")?.len(), 1);
        let first = db.login("b", PASS, now)?;
        let second = db.login("b", PASS, now)?;
        let stale = db.identify(&second, now)?.unwrap();
        assert!(
            db.change(&actor, "wrong", &b.id, Change::Reset(NEXT.into()))
                .is_err()
        );
        db.change(&actor, PASS, &b.id, Change::Reset(NEXT.into()))?;
        assert!(db.identify(&a, now)?.is_some());
        for token in [&first, &second] {
            assert!(db.identify(token, now)?.is_none());
        }
        assert!(db.login("b", PASS, now).is_err());
        let new_session = db.login("b", NEXT, now)?;
        db.change(&actor, PASS, &b.id, Change::Enabled(false))?;
        assert!(db.login("b", NEXT, now).is_err());
        db.change(&actor, PASS, &b.id, Change::Enabled(true))?;
        assert!(db.identify(&new_session, now)?.is_none());
        assert!(db.rename(&stale, "stale").is_err());
        db.change(
            &actor,
            PASS,
            &actor.profile.id,
            Change::Password(NEXT.into()),
        )?;
        assert!(db.identify(&a, now)?.is_none());
        Ok(())
    }
}
