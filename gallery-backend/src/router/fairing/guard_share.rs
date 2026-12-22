use rocket::Request;
use rocket::http::Status;
use rocket::request::{FromRequest, Outcome};

use super::auth_utils::{
    require_admin, try_resolve_share_from_headers, try_resolve_share_from_query,
};
use crate::public::error::{AppError, ErrorKind};
use crate::router::GuardError;
use crate::router::claims::claims::Claims;

pub struct GuardShare {
    pub claims: Claims,
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for GuardShare {
    type Error = GuardError;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        if super::session::identity(req).is_none() {
            return Outcome::Error((
                Status::Unauthorized,
                AppError::new(ErrorKind::Auth, "Login required"),
            ));
        }
        // headers
        match try_resolve_share_from_headers(req) {
            Ok(Some(claims)) => return Outcome::Success(GuardShare { claims }),
            Ok(None) => {} // No share headers, continue
            Err(err) => {
                let status = err.http_status();
                return Outcome::Error((status, err));
            }
        }

        // query
        match try_resolve_share_from_query(req) {
            Ok(Some(claims)) => return Outcome::Success(GuardShare { claims }),
            Ok(None) => {}
            Err(err) => {
                let status = err.http_status();
                return Outcome::Error((status, err));
            }
        }

        // Fall back to session authentication (Admin)
        match require_admin(req) {
            Ok(claims) => return Outcome::Success(GuardShare { claims }),
            Err(err) => {
                return Outcome::Error((
                    Status::Unauthorized,
                    AppError::from_err(ErrorKind::Auth, err).context("Authentication error"),
                ));
            }
        }
    }
}
