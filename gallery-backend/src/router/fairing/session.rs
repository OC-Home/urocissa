//! Reject requests before route guards, form parsing or media I/O.
use crate::storage::accounts::{Accounts, Identity};
use chrono::Utc;
use rocket::{
    Request,
    fairing::AdHoc,
    http::{Method, Status},
    request::{FromRequest, Outcome},
};

pub const COOKIE: &str = "urocissa_session";

struct Checked(Option<Identity>);
pub fn identity<'a>(req: &'a Request<'_>) -> Option<&'a Identity> {
    req.local_cache(|| {
        let value = req.cookies().get(COOKIE).and_then(|cookie| {
            req.rocket()
                .state::<Accounts>()?
                .identify(cookie.value(), Utc::now().timestamp())
                .unwrap_or_else(|err| {
                    log::error!("Session database unavailable: {err}");
                    None
                })
        });
        Checked(value)
    })
    .0
    .as_ref()
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for Identity {
    type Error = ();
    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        match identity(req) {
            Some(actor) => Outcome::Success(actor.clone()),
            None => Outcome::Error((Status::Unauthorized, ())),
        }
    }
}

fn same_origin(req: &Request<'_>) -> bool {
    let Some(host) = req.host() else { return false };
    let Some(origin) = req.headers().get_one("Origin") else {
        return false;
    };
    if origin == format!("https://{host}") {
        return true;
    }
    let local = matches!(host.domain().as_str(), "localhost" | "127.0.0.1" | "[::1]");
    origin == format!("http://{host}")
        && (local || std::env::var("UROCISSA_ALLOW_HTTP").as_deref() == Ok("true"))
}

fn page(path: &str) -> bool {
    matches!(
        path,
        "/" | "/account"
            | "/account/admins"
            | "/account/android-releases"
            | "/setting"
            | "/map"
            | "/config"
            | "/links"
            | "/tags"
            | "/upload"
            | "/redirect-to-login"
    ) || path.starts_with("/album-")
        || matches!(
            path.split('/').nth(1),
            Some(
                "home"
                    | "favorite"
                    | "albums"
                    | "archived"
                    | "trashed"
                    | "all"
                    | "videos"
                    | "share"
            )
        )
}

pub fn gate() -> AdHoc {
    AdHoc::on_request("Require an active administrator", |req, _| {
        Box::pin(async move {
            let path = req.uri().path().as_str();
            let read = matches!(req.method(), Method::Get | Method::Head);
            if read
                && (crate::router::android_releases::is_public_path(path)
                    || path.starts_with("/assets/")
                    || matches!(
                        path,
                        "/favicon.ico" | "/serviceWorker.js" | "/registerSW.js" | "/certificates"
                    ))
            {
                return;
            }
            let login = matches!(path, "/post/authenticate" | "/mobile/device/session")
                && req.method() == Method::Post;
            let actor = identity(req);
            if read && path == "/login" {
                if actor.is_some() {
                    req.set_uri(uri!("/session-home"));
                }
                return;
            }
            if actor.is_none() && !login {
                let redirect = read && page(path);
                req.set_method(Method::Get);
                req.set_uri(if redirect {
                    uri!("/redirect-to-login")
                } else {
                    uri!("/unauthorized")
                });
                return;
            }
            if !read
                && (!same_origin(req)
                    || (!login
                        && actor.is_none_or(|a| {
                            req.headers().get_one("X-CSRF-Token") != Some(a.csrf.as_str())
                        })))
            {
                req.set_method(Method::Get);
                req.set_uri(uri!("/session-forbidden"));
            }
        })
    })
}

#[get("/session-forbidden")]
pub fn forbidden() -> Status {
    Status::Forbidden
}

#[get("/session-home")]
pub fn home() -> rocket::response::Redirect {
    rocket::response::Redirect::to(uri!("/home"))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::builder::{build_rocket_with_config, create_dummy_config};
    use rocket::{
        http::{ContentType, Header},
        local::asynchronous::Client,
    };
    use serde_json::{Value, json};

    #[rocket::async_test]
    async fn logged_out_routes_are_closed_and_cookie_is_required() {
        let dir = tempfile::tempdir().unwrap();
        let db = Accounts::open(dir.path(), Some("example-only")).unwrap();
        let app = build_rocket_with_config(create_dummy_config(), db);
        let client = Client::tracked(app).await.unwrap();
        for path in [
            "/get/config",
            "/get/session",
            "/get/admins",
            "/get/prefetch",
            "/get/config/export",
            "/get/thumbnail/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef/0",
            "/get/video-preview/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "/object/private/imported/ab/test.jpg",
            "/object/private/compressed/ab/test.mp4",
            "/new-api",
        ] {
            let result = client
                .get(path)
                .header(Header::new("x-share-id", "old"))
                .dispatch()
                .await;
            assert_eq!(result.status(), Status::Unauthorized, "{path}");
            assert_eq!(
                result.headers().get_one("Cache-Control"),
                Some("private, no-store")
            );
        }
        for path in ["/", "/home", "/account", "/share/old"] {
            assert_eq!(
                client
                    .get(path)
                    .dispatch()
                    .await
                    .headers()
                    .get_one("Location"),
                Some("/login")
            );
        }
        for path in [
            "/upload",
            "/post/admins",
            "/post/renew-hash-token",
            "/post/renew-timestamp-token",
        ] {
            assert_eq!(
                client.post(path).dispatch().await.status(),
                Status::Unauthorized,
                "{path}"
            );
        }
        let origin = Header::new("Origin", "https://gallery.test");
        let host = rocket::http::uri::Host::parse("gallery.test").unwrap();
        let post = |uri: &'static str| {
            let mut req = client.post(uri);
            req.set_host(host.clone());
            req
        };
        let result = post("/post/authenticate")
            .header(origin.clone())
            .header(ContentType::JSON)
            .body(json!({"username":"admin","password":"example-only"}).to_string())
            .dispatch()
            .await;
        assert_eq!(result.status(), Status::NoContent);
        let cookie = result.cookies().get(COOKIE).unwrap();
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.secure(), Some(true));
        assert_eq!(cookie.max_age().unwrap().whole_seconds(), 604800);
        let session: Value = client
            .get("/get/session")
            .dispatch()
            .await
            .into_json()
            .await
            .unwrap();
        assert_eq!(session["user"]["username"], "admin");
        assert_eq!(
            client
                .get("/get/video-preview/invalid")
                .dispatch()
                .await
                .status(),
            Status::BadRequest
        );
        let csrf = Header::new("X-CSRF-Token", session["csrf"].as_str().unwrap().to_owned());
        assert_eq!(
            post("/post/logout")
                .header(origin.clone())
                .dispatch()
                .await
                .status(),
            Status::Forbidden
        );
        assert_eq!(
            post("/post/logout")
                .header(Header::new("Origin", "https://other.test"))
                .header(csrf.clone())
                .dispatch()
                .await
                .status(),
            Status::Forbidden
        );
        assert_eq!(
            post("/post/logout")
                .header(origin)
                .header(csrf)
                .dispatch()
                .await
                .status(),
            Status::NoContent
        );
        assert_eq!(
            client.get("/get/session").dispatch().await.status(),
            Status::Unauthorized
        );
    }
}
