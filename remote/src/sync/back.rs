//! Pairing gives one computer a way to the other. This is the way back.
use super::{Shared, blocking};
use crate::{
    grants::{caller, digest},
    pairing::home,
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};

pub(crate) const PATH: &str = "/v2/sync/back";

/// Pair with the computer that sent its code. It already syncs with this one,
/// so this pairing only reaches its threads. The code has to be its own: a
/// paired computer cannot bring in another one.
pub(super) async fn meet(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(code): Json<String>,
) -> Result<Json<()>, StatusCode> {
    let key = digest(&headers).ok_or(StatusCode::FORBIDDEN)?;
    let known = blocking(&s, move |store| caller(&store, &key))
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?;
    let to = home(&code).map_err(|_| StatusCode::FORBIDDEN)?;
    if !known.uses {
        return Err(StatusCode::FORBIDDEN);
    }
    // Paired before computers said who they are.
    let from = known.computer.ok_or(StatusCode::PRECONDITION_FAILED)?;
    if to.workspace != from {
        return Err(StatusCode::FORBIDDEN);
    }
    blocking(&s, move |store| {
        crate::computers::meet(&store, &code, false)
    })
    .await
    .map(Json)
}
