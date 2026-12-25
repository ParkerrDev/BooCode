use super::{
    Shared, api,
    jobs::Files,
    upload::{self, Header},
};
use axum::{
    body::{Bytes, to_bytes},
    extract::{Request, State},
    http::{StatusCode, header},
    response::Response,
};
use omarchycode::DeliveryTarget;
use std::time::Duration;
use tokio::{sync::Semaphore, time::timeout};

/// Two uploads at a time. The tests all share one process.
static READERS: Semaphore = Semaphore::const_new(if cfg!(test) { 64 } else { 2 });
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub async fn run(State(state): State<Shared>, request: Request) -> Result<Response, StatusCode> {
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        != Some(upload::TYPE)
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let _reader = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let limit = usize::try_from(upload::MAX_BYTES)
        .map_err(|_| INVALID)?
        .saturating_add(upload::HEADER)
        .saturating_add(4);
    let input = timeout(
        Duration::from_secs(90),
        to_bytes(request.into_body(), limit),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let (text, files) = tokio::task::spawn_blocking(move || parse(&input))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    api::dispatch(state, text, files).await
}

fn parse(input: &Bytes) -> Result<(api::Text, Files), StatusCode> {
    let (len, rest) = input.split_first_chunk::<4>().ok_or(INVALID)?;
    let len = usize::try_from(u32::from_be_bytes(*len)).map_err(|_| INVALID)?;
    if len > upload::HEADER {
        return Err(INVALID);
    }
    let (head, mut rest) = rest.split_at_checked(len).ok_or(INVALID)?;
    let data: Header<DeliveryTarget> = serde_json::from_slice(head).map_err(|_| INVALID)?;
    if !upload::valid(&data.files) || !matches!(data.delivery, DeliveryTarget::Bound { .. }) {
        return Err(INVALID);
    }
    let mut files = Vec::with_capacity(data.files.len());
    for part in data.files {
        let count = usize::try_from(part.bytes).map_err(|_| INVALID)?;
        let (body, tail) = rest.split_at_checked(count).ok_or(INVALID)?;
        if (upload::image(body) && part.bytes > upload::MAX_IMAGES)
            || blake3::hash(body).to_hex().as_str() != part.digest
        {
            return Err(INVALID);
        }
        files.push((part.name, input.slice_ref(body)));
        rest = tail;
    }
    if !rest.is_empty() {
        return Err(INVALID);
    }
    let text = api::Text {
        id: data.id,
        body: data.body,
        delivery: Some(data.delivery),
    };
    Ok((text, Files::Uploads(files)))
}
