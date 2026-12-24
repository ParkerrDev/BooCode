pub fn image_type(data: &[u8]) -> Option<&'static str> {
    let kind = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if data.starts_with(&[255, 216, 255]) {
        "image/jpeg"
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        "image/gif"
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        match data.get(4..12)? {
            b"ftypheic" | b"ftypheix" | b"ftyphevc" | b"ftyphevx" => "image/heic",
            b"ftypmif1" | b"ftypmsf1" => "image/heif",
            b"ftypavif" | b"ftypavis" => "image/avif",
            _ => return None,
        }
    };
    Some(kind)
}
