use super::*;

#[test]
fn a_plain_host_stays_as_it_is() {
    let address = Address::parse(" files.example.com ");
    assert_eq!(address.host, "files.example.com");
    assert_eq!((address.user, address.port, address.protocol), (None, None, None));
}

#[test]
fn a_full_address_is_taken_apart_without_its_password() {
    let address = Address::parse("sftp://me:secret@example.com:2222/srv/api");
    assert_eq!(address.protocol, Some(Protocol::Sftp));
    assert_eq!(address.user.as_deref(), Some("me"));
    assert_eq!((address.host.as_str(), address.port), ("example.com", Some(2222)));
    assert_eq!(address.folder, Some(RemotePath::new("/srv/api")));
}

#[test]
fn ipv6_addresses_keep_their_colons() {
    assert_eq!(Address::parse("fe80::1").host, "fe80::1");
    let address = Address::parse("[fe80::1]:2222");
    assert_eq!((address.host.as_str(), address.port), ("fe80::1", Some(2222)));
}
