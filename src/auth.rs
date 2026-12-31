fn sub_ok(s: &str, prefix: &str) -> bool {
    s.starts_with(prefix)
        && s.len() > prefix.len()
        && s.len() <= 128
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
/// Stable AWG account identifiers: a verified explicit legacy mapping or a new,
/// provider-namespaced immutable UUID. Never map by email address.
pub fn valid_mapped_actor(id: &str) -> bool {
    sub_ok(id, "user_")
        || (id.len() == 35
            && id.starts_with("ba_")
            && id[3..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}
#[test]
fn mapped_actor_namespace_is_strict() {
    assert!(valid_mapped_actor("user_legacy123"));
    assert!(valid_mapped_actor("ba_0123456789abcdef0123456789abcdef"));
    assert!(!valid_mapped_actor("foo@example.com"));
    assert!(!valid_mapped_actor("ba_short"));
}
