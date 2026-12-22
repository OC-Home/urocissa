use crate::storage::accounts::Accounts;
use rocket::fairing::AdHoc;
pub fn cache_control_fairing() -> AdHoc {
    AdHoc::on_response("Private gallery cache policy", |req, res| {
        Box::pin(async move {
            let path = req.uri().path().as_str();
            if path.starts_with("/assets/") && res.status().code == 200 {
                res.set_raw_header("Cache-Control", "max-age=31536000, public");
            } else {
                res.set_raw_header("Cache-Control", "private, no-store");
            }
            if path == "/unauthorized" {
                res.set_raw_header("X-Session-Expired", "1");
                if req
                    .rocket()
                    .state::<Accounts>()
                    .is_some_and(|db| matches!(db.ready(), Ok(false)))
                {
                    res.set_raw_header("X-Setup-Required", "1");
                }
            }
        })
    })
}
