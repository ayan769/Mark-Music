pub fn track_identity(id: &str) -> Option<(&str, i64)> {
    let (bvid, cid) = id.strip_prefix("bilibili:")?.split_once(':')?;
    let value: i64 = cid.parse().ok()?;
    (bvid.starts_with("BV")
        && bvid.bytes().all(|c| c.is_ascii_alphanumeric())
        && value > 0
        && value.to_string() == cid)
        .then_some((bvid, value))
}
pub fn safe_cover(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str()
                .is_some_and(|h| h != "localhost" && h != "127.0.0.1" && h != "[::1]")
    })
}
