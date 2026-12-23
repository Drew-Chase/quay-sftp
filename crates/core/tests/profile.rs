use super::*;

#[test]
fn an_old_profile_with_few_fields_still_opens() {
    let text = r#"{"id":"6f1c2b0e-3f0a-4b57-9f43-1d5a4a1f7c11","host":"example.test","port":2222}"#;
    let profile: Profile = serde_json::from_str(text).unwrap();
    assert_eq!(profile.protocol, Protocol::Sftp);
    assert_eq!(profile.auth, Auth::Password);
    assert_eq!(profile.title(), "example.test");
    assert_eq!(profile.address(), "example.test:2222");
}

#[test]
fn a_profile_survives_saving() {
    let mut profile = Profile::new(Protocol::Ftps, "example.test", "deploy");
    profile.auth = Auth::Key {
        file: "id_ed25519".into(),
    };
    profile.tag = Some(Tag::Production);
    profile.folder = Some(RemotePath::new("/srv"));
    let text = serde_json::to_string(&profile).unwrap();
    assert_eq!(serde_json::from_str::<Profile>(&text).unwrap(), profile);
    assert_eq!(profile.address(), "deploy@example.test");
}
