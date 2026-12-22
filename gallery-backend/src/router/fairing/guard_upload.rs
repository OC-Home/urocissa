use rocket::Request;
use rocket::http::Status;
use rocket::request::{FromRequest, Outcome};

use crate::public::error::{AppError, ErrorKind};
use crate::router::GuardError;

use super::auth_utils::require_admin;

pub struct GuardUpload;

#[rocket::async_trait]
impl<'r> FromRequest<'r> for GuardUpload {
    type Error = GuardError;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        match require_admin(req) {
            Ok(_) => return Outcome::Success(GuardUpload),
            Err(err) => {
                let full_err =
                    AppError::from_err(ErrorKind::Auth, err).context("Authentication error");
                Outcome::Error((Status::Unauthorized, full_err))
            }
        }
    }
}
