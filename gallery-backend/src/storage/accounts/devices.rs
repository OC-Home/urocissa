use super::{
    Accounts, Identity, LIFETIME, Rejection, SESSIONS, Session, Strings, USERS, audit, current,
    get_user, random,
};
use anyhow::{Result, ensure};
use redb::{ReadableDatabase, ReadableTable, WriteTransaction};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(super) const DEVICES: Strings = redb::TableDefinition::new("mobile_devices");
const DEVICE_LIFETIME: i64 = 90 * 86400;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Device {
    pub installation_id: Uuid,
    pub name: String,
    pub model: String,
    pub android: String,
    pub app_version: String,
}

#[derive(Deserialize, Serialize)]
struct RegisteredDevice {
    info: Device,
    version: u64,
    credential_hash: String,
    expires_at: i64,
    #[serde(default)]
    last_active: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProfile {
    #[serde(flatten)]
    pub device: Device,
    pub last_active: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCredential {
    pub owner: String,
    pub installation_id: Uuid,
    pub credential: String,
}

fn device_key(owner: &str, id: Uuid) -> String {
    format!("{owner}/{id}")
}

fn digest(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

pub(super) fn initialize(tx: &WriteTransaction) -> Result<()> {
    tx.open_table(DEVICES)?;
    Ok(())
}

pub(super) fn valid_device(
    table: &impl ReadableTable<&'static str, &'static str>,
    owner: &str,
    id: Uuid,
    version: u64,
    now: i64,
) -> Result<bool> {
    let Some(value) = table.get(device_key(owner, id).as_str())? else {
        return Ok(false);
    };
    let device: RegisteredDevice = serde_json::from_str(value.value())?;
    Ok(device.version == version && device.expires_at > now)
}

pub(super) fn valid_device_in_write(
    tx: &WriteTransaction,
    actor: &Identity,
    now: i64,
) -> Result<bool> {
    match actor.device_id {
        Some(id) => valid_device(
            &tx.open_table(DEVICES)?,
            &actor.profile.id,
            id,
            actor.version,
            now,
        ),
        None => Ok(true),
    }
}

impl Accounts {
    pub fn enroll_device(
        &self,
        actor: &Identity,
        password: &str,
        info: Device,
        now: i64,
    ) -> Result<DeviceCredential> {
        ensure!(
            !info.installation_id.is_nil()
                && [&info.name, &info.model, &info.android, &info.app_version]
                    .iter()
                    .all(|s| s.len() <= 240 && !s.chars().any(char::is_control))
                && !info.name.trim().is_empty(),
            Rejection::Invalid
        );
        self.confirm(actor, password)?;
        let credential = blake3::hash(&random::<32>()?).to_hex().to_string();
        let owner = actor.profile.id.clone();
        let installation_id = info.installation_id;
        let tx = self.db.begin_write()?;
        let account = current(&tx, actor)?;
        let mut devices = tx.open_table(DEVICES)?;
        let key = device_key(&owner, installation_id);
        let previous = devices
            .get(key.as_str())?
            .map(|entry| serde_json::from_str::<RegisteredDevice>(entry.value()))
            .transpose()?;
        let mut info = info;
        if let Some(previous) = previous {
            info.name = previous.info.name;
        }
        let device = RegisteredDevice {
            info,
            version: account.version,
            credential_hash: digest(&credential),
            expires_at: now + DEVICE_LIFETIME,
            last_active: now,
        };
        devices.insert(key.as_str(), serde_json::to_string(&device)?.as_str())?;
        drop(devices);
        audit(&tx, &owner, &owner, "enroll_device")?;
        tx.commit()?;
        Ok(DeviceCredential {
            owner,
            installation_id,
            credential,
        })
    }

    pub fn renew_device(
        &self,
        owner: &str,
        installation_id: Uuid,
        credential: &str,
        now: i64,
    ) -> Result<String> {
        ensure!(
            Uuid::parse_str(owner).is_ok() && credential.len() == 64,
            Rejection::Credentials
        );
        let tx = self.db.begin_write()?;
        let account = get_user(&tx.open_table(USERS)?, owner).map_err(|err| {
            if err.downcast_ref::<Rejection>() == Some(&Rejection::Missing) {
                Rejection::Credentials.into()
            } else {
                err
            }
        })?;
        let key = device_key(owner, installation_id);
        let mut devices = tx.open_table(DEVICES)?;
        let mut device: RegisteredDevice = {
            let record = devices.get(key.as_str())?.ok_or(Rejection::Credentials)?;
            serde_json::from_str(record.value())?
        };
        ensure!(
            account.profile.enabled && account.version == device.version && device.expires_at > now,
            Rejection::Credentials
        );
        // Opaque, high-entropy credentials are hashed at rest and compared in constant time.
        let stored = blake3::Hash::from_hex(&device.credential_hash)?;
        ensure!(
            stored == blake3::hash(credential.as_bytes()),
            Rejection::Credentials
        );
        let token = blake3::hash(&random::<32>()?).to_hex().to_string();
        let session = Session {
            id: owner.to_owned(),
            version: account.version,
            expires: now + LIFETIME,
            previous_login: account.profile.last_login,
            device_id: Some(installation_id),
        };
        device.expires_at = now + DEVICE_LIFETIME;
        device.last_active = now;
        devices.insert(key.as_str(), serde_json::to_string(&device)?.as_str())?;
        drop(devices);
        let mut sessions = tx.open_table(SESSIONS)?;
        sessions.retain(|_, raw| {
            serde_json::from_str::<Session>(raw).is_ok_and(|old| {
                old.expires > now && !(old.id == owner && old.device_id == Some(installation_id))
            })
        })?;
        sessions.insert(
            digest(&token).as_str(),
            serde_json::to_string(&session)?.as_str(),
        )?;
        drop(sessions);
        tx.commit()?;
        Ok(token)
    }

    pub fn device_profile(&self, actor: &Identity) -> Result<DeviceProfile> {
        let id = actor.device_id.ok_or(Rejection::Missing)?;
        let tx = self.db.begin_read()?;
        let records = tx.open_table(DEVICES)?;
        let owner = &actor.profile.id;
        let key = device_key(owner, id);
        let value = records.get(key.as_str())?.ok_or(Rejection::Missing)?;
        let device: RegisteredDevice = serde_json::from_str(value.value())?;
        Ok(DeviceProfile {
            device: device.info,
            last_active: device.last_active,
        })
    }

    pub fn rename_device(&self, actor: &Identity, name: &str) -> Result<DeviceProfile> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && name.len() <= 240 && !name.chars().any(char::is_control),
            Rejection::Invalid
        );
        let id = actor.device_id.ok_or(Rejection::Missing)?;
        let owner = &actor.profile.id;
        let key = device_key(owner, id);
        let tx = self.db.begin_write()?;
        current(&tx, actor)?;
        let mut devices = tx.open_table(DEVICES)?;
        let mut device: RegisteredDevice = {
            let record = devices.get(key.as_str())?.ok_or(Rejection::Missing)?;
            serde_json::from_str(record.value())?
        };
        device.info.name = name.to_owned();
        devices.insert(key.as_str(), serde_json::to_string(&device)?.as_str())?;
        drop(devices);
        tx.commit()?;
        Ok(DeviceProfile {
            device: device.info,
            last_active: device.last_active,
        })
    }

    pub fn revoke_device(&self, actor: &Identity, id: Uuid) -> Result<()> {
        let tx = self.db.begin_write()?;
        current(&tx, actor)?;
        let owner = &actor.profile.id;
        tx.open_table(DEVICES)?
            .remove(device_key(owner, id).as_str())?;
        audit(&tx, owner, owner, "revoke_device")?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_revoke_and_password_reset_invalidate_renewal() {
        let root = tempfile::tempdir().unwrap();
        let password = "an example password";
        let now = chrono::Utc::now().timestamp();
        let accounts = Accounts::open(root.path(), Some(password)).unwrap();
        let web = accounts.login("admin", password, now).unwrap();
        let identity = accounts.identify(&web, now).unwrap().unwrap();
        let info = Device {
            installation_id: Uuid::new_v4(),
            name: "test phone".into(),
            model: "Android".into(),
            android: "API 36".into(),
            app_version: "1".into(),
        };
        let enrollment = accounts
            .enroll_device(&identity, password, info.clone(), now)
            .unwrap();
        let token = accounts
            .renew_device(
                &enrollment.owner,
                info.installation_id,
                &enrollment.credential,
                now,
            )
            .unwrap();
        assert_eq!(
            accounts.identify(&token, now).unwrap().unwrap().device_id,
            Some(info.installation_id)
        );
        accounts
            .revoke_device(&identity, info.installation_id)
            .unwrap();
        assert!(accounts.identify(&token, now).unwrap().is_none());
        assert!(accounts.identify(&web, now).unwrap().is_some());
        assert!(
            accounts
                .renew_device(
                    &enrollment.owner,
                    info.installation_id,
                    &enrollment.credential,
                    now
                )
                .is_err()
        );

        let enrollment = accounts
            .enroll_device(&identity, password, info.clone(), now)
            .unwrap();
        let token = accounts
            .renew_device(
                &enrollment.owner,
                info.installation_id,
                &enrollment.credential,
                now,
            )
            .unwrap();
        accounts
            .change(
                &identity,
                password,
                &identity.profile.id,
                super::super::Change::Password("a different password".into()),
            )
            .unwrap();
        assert!(accounts.identify(&token, now).unwrap().is_none());
        assert!(
            accounts
                .renew_device(
                    &enrollment.owner,
                    info.installation_id,
                    &enrollment.credential,
                    now
                )
                .is_err()
        );
    }
}
