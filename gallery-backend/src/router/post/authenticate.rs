use crate::{
    router::fairing::session::COOKIE,
    storage::accounts::{Accounts, Change, Identity, LIFETIME, Profile, Rejection},
};
use chrono::Utc;
use rocket::{
    Request, State,
    http::{Cookie, CookieJar, SameSite, Status},
    request::{FromRequest, Outcome},
    serde::json::Json,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

pub fn routes() -> Vec<rocket::Route> {
    routes![
        authenticate,
        session,
        logout,
        profile,
        password,
        admins,
        create,
        reset,
        status,
        enroll_device,
        renew_device,
        revoke_device,
        device_profile,
        rename_device
    ]
}

type Api<T> = Result<T, Status>;
static HASH_LIMIT: Semaphore = Semaphore::const_new(4);

fn map_error(err: anyhow::Error) -> Status {
    match err.downcast_ref::<Rejection>() {
        Some(Rejection::Revoked) => Status::Unauthorized,
        Some(Rejection::Credentials) => Status::Forbidden,
        Some(Rejection::Conflict) => Status::Conflict,
        Some(Rejection::Missing) => Status::NotFound,
        Some(Rejection::Invalid) => Status::BadRequest,
        None => {
            log::error!("Account operation failed: {err}");
            Status::InternalServerError
        }
    }
}

async fn blocking<T: Send + 'static>(
    db: &State<Accounts>,
    f: impl FnOnce(Accounts) -> anyhow::Result<T> + Send + 'static,
) -> Api<T> {
    let permit = HASH_LIMIT
        .try_acquire()
        .map_err(|_| Status::TooManyRequests)?;
    let accounts = db.inner().clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        f(accounts).map_err(map_error)
    })
    .await
    .map_err(|_| Status::InternalServerError)?
}

pub struct Client {
    source: String,
    secure: bool,
}
#[rocket::async_trait]
impl<'r> FromRequest<'r> for Client {
    type Error = ();
    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let source = req
            .remote()
            .and_then(|r| r.tcp())
            .map(|addr| addr.ip().to_string())
            .unwrap_or_default();
        let secure = req
            .headers()
            .get_one("Origin")
            .is_some_and(|o| o.starts_with("https://"));
        Outcome::Success(Self { source, secure })
    }
}

type Attempts = HashMap<String, (Instant, u32)>;
static ATTEMPTS: LazyLock<Mutex<Attempts>> = LazyLock::new(|| Mutex::new(HashMap::new()));
fn limit(source: &str, name: &str) -> Api<()> {
    let mut entries = ATTEMPTS.lock().map_err(|_| Status::InternalServerError)?;
    entries.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(60));
    for (key, max) in [
        (format!("ip:{source}"), 60),
        (format!("user:{}", name.trim().to_ascii_lowercase()), 10),
    ] {
        let counter = entries.entry(key).or_insert((Instant::now(), 0));
        if counter.1 >= max {
            return Err(Status::TooManyRequests);
        }
        counter.1 += 1;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    username: String,
    password: String,
}

#[post("/post/authenticate", format = "json", data = "<form>")]
pub async fn authenticate(
    db: &State<Accounts>,
    client: Client,
    cookies: &CookieJar<'_>,
    form: Json<Login>,
) -> Api<Status> {
    let form = form.into_inner();
    if form.username.len() > 128 || form.password.len() > 4096 {
        return Err(Status::Unauthorized);
    }
    limit(&client.source, &form.username)?;
    let token = blocking(db, move |db| {
        db.login(&form.username, &form.password, Utc::now().timestamp())
    })
    .await
    .map_err(|status| {
        if status == Status::Forbidden {
            Status::Unauthorized
        } else {
            status
        }
    })?;
    set_session_cookie(cookies, token, client.secure);
    cookies.remove(Cookie::build("jwt").path("/"));
    Ok(Status::NoContent)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    user: Profile,
    expires_at: i64,
    csrf: String,
}

#[get("/get/session")]
fn session(mut actor: Identity) -> Json<Info> {
    actor.profile.last_login = actor.previous_login;
    Json(Info {
        user: actor.profile,
        expires_at: actor.expires,
        csrf: actor.csrf,
    })
}

#[post("/post/logout")]
fn logout(actor: Identity, db: &State<Accounts>, cookies: &CookieJar<'_>) -> Api<Status> {
    db.logout(&actor).map_err(map_error)?;
    cookies.remove(Cookie::build(COOKIE).path("/"));
    Ok(Status::NoContent)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rename {
    display_name: String,
}

#[put("/put/account/profile", format = "json", data = "<form>")]
fn profile(actor: Identity, db: &State<Accounts>, form: Json<Rename>) -> Api<Json<Profile>> {
    db.rename(&actor, &form.display_name)
        .map(Json)
        .map_err(map_error)
}

#[derive(Serialize)]
struct Listing {
    items: Vec<Profile>,
    total: usize,
}

#[get("/get/admins?<q>&<page>")]
fn admins(
    _actor: Identity,
    db: &State<Accounts>,
    q: Option<&str>,
    page: Option<usize>,
) -> Api<Json<Listing>> {
    let rows = db.list(q.unwrap_or_default()).map_err(map_error)?;
    let total = rows.len();
    let offset = page.unwrap_or(1).saturating_sub(1).saturating_mul(20);
    Ok(Json(Listing {
        items: rows.into_iter().skip(offset).take(20).collect(),
        total,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewAccount {
    username: String,
    display_name: String,
    password: String,
    current_password: String,
}

#[post("/post/admins", format = "json", data = "<form>")]
async fn create(
    actor: Identity,
    db: &State<Accounts>,
    form: Json<NewAccount>,
) -> Api<Json<Profile>> {
    limit("admin", &actor.profile.id)?;
    blocking(db, move |db| {
        db.create(
            &actor,
            &form.current_password,
            &form.username,
            &form.display_name,
            &form.password,
        )
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Password {
    current_password: String,
    password: String,
}

#[put("/put/account/password", format = "json", data = "<form>")]
async fn password(
    actor: Identity,
    db: &State<Accounts>,
    cookies: &CookieJar<'_>,
    form: Json<Password>,
) -> Api<Status> {
    limit("admin", &actor.profile.id)?;
    let form = form.into_inner();
    blocking(db, move |db| {
        db.change(
            &actor,
            &form.current_password,
            &actor.profile.id,
            Change::Password(form.password),
        )
    })
    .await?;
    cookies.remove(Cookie::build(COOKIE).path("/"));
    Ok(Status::NoContent)
}

#[put("/put/admins/<id>/password", format = "json", data = "<form>")]
async fn reset(
    actor: Identity,
    id: String,
    db: &State<Accounts>,
    form: Json<Password>,
) -> Api<Json<Profile>> {
    limit("admin", &actor.profile.id)?;
    let form = form.into_inner();
    blocking(db, move |db| {
        db.change(
            &actor,
            &form.current_password,
            &id,
            Change::Reset(form.password),
        )
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateStatus {
    current_password: String,
    enabled: bool,
}

#[put("/put/admins/<id>/status", format = "json", data = "<form>")]
async fn status(
    actor: Identity,
    id: String,
    db: &State<Accounts>,
    form: Json<UpdateStatus>,
) -> Api<Json<Profile>> {
    limit("admin", &actor.profile.id)?;
    blocking(db, move |db| {
        db.change(
            &actor,
            &form.current_password,
            &id,
            Change::Enabled(form.enabled),
        )
    })
    .await
    .map(Json)
}

fn set_session_cookie(cookies: &CookieJar<'_>, token: String, secure: bool) {
    cookies.add(
        Cookie::build((COOKIE, token))
            .http_only(true)
            .secure(secure)
            .path("/")
            .same_site(SameSite::Lax)
            .max_age(rocket::time::Duration::seconds(LIFETIME)),
    );
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnrollDevice {
    current_password: String,
    device: crate::storage::accounts::devices::Device,
}

#[post("/mobile/device", format = "json", data = "<form>")]
async fn enroll_device(
    actor: Identity,
    db: &State<Accounts>,
    form: Json<EnrollDevice>,
) -> Api<Json<crate::storage::accounts::devices::DeviceCredential>> {
    limit("device", &actor.profile.id)?;
    let request = form.into_inner();
    blocking(db, move |db| {
        db.enroll_device(
            &actor,
            &request.current_password,
            request.device,
            Utc::now().timestamp(),
        )
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenewDevice {
    owner: String,
    installation_id: uuid::Uuid,
    credential: String,
}

#[post("/mobile/device/session", format = "json", data = "<form>")]
async fn renew_device(
    db: &State<Accounts>,
    client: Client,
    cookies: &CookieJar<'_>,
    form: Json<RenewDevice>,
) -> Api<Status> {
    let request = form.into_inner();
    limit(&client.source, &request.owner)?;
    let token = blocking(db, move |db| {
        db.renew_device(
            &request.owner,
            request.installation_id,
            &request.credential,
            Utc::now().timestamp(),
        )
    })
    .await
    .map_err(|status| {
        if status == Status::Forbidden {
            Status::Unauthorized
        } else {
            status
        }
    })?;
    set_session_cookie(cookies, token, client.secure);
    Ok(Status::NoContent)
}

#[delete("/mobile/device/<id>")]
fn revoke_device(actor: Identity, id: &str, db: &State<Accounts>) -> Api<Status> {
    let id = uuid::Uuid::parse_str(id).map_err(|_| Status::BadRequest)?;
    db.revoke_device(&actor, id).map_err(map_error)?;
    Ok(Status::NoContent)
}

#[get("/mobile/device")]
fn device_profile(
    actor: Identity,
    db: &State<Accounts>,
) -> Api<Json<crate::storage::accounts::devices::DeviceProfile>> {
    db.device_profile(&actor).map(Json).map_err(map_error)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameDevice {
    name: String,
}

#[put("/mobile/device", format = "json", data = "<form>")]
fn rename_device(
    actor: Identity,
    db: &State<Accounts>,
    form: Json<RenameDevice>,
) -> Api<Json<crate::storage::accounts::devices::DeviceProfile>> {
    db.rename_device(&actor, &form.name)
        .map(Json)
        .map_err(map_error)
}
