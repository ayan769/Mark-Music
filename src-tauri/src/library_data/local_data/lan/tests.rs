use super::*;

#[tokio::test]
async fn receives_only_one_valid_backup_over_paired_tls() {
    let (session, info) = open_session(
        Device::Windows,
        vec![Ipv4Addr::new(192, 168, 1, 3)],
        String::new(),
    )
    .await
    .unwrap();
    assert!(info.code.starts_with(PREFIX));
    assert_eq!(info.code.len(), 92);
    let mut pairing = decode_pairing(&info.code).unwrap();
    assert!(pairing.device == Device::Windows);
    pairing.addresses = vec![Ipv4Addr::LOCALHOST];
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    crate::infrastructure::migrations::migrate(&connection).unwrap();
    let data = library::capture(&connection, std::path::Path::new("."), "").unwrap();
    let bundle = files::build(&connection, super::super::Scope::Guest, &data).unwrap();
    let expected_hash = files::parse(&bundle.manifest_json, &bundle.backup_json)
        .unwrap()
        .0
        .backup_sha256;
    let body = encode_payload(bundle);

    let other = rcgen::generate_simple_self_signed(vec![HOST.to_string()]).unwrap();
    let wrong_cert = Pairing {
        fingerprint: tls::fingerprint(other.cert.der()),
        ..pairing.clone()
    };
    let error = upload(wrong_cert, body.clone()).await.unwrap_err();
    assert!(error.contains("证书与配对码不一致"), "{error}");
    let correct_token = pairing.token;
    pairing.token = Uuid::new_v4();
    let failure = upload(pairing.clone(), body.clone()).await.unwrap_err();
    assert!(failure.contains("配对已失效"));
    pairing.token = correct_token;
    assert!(
        upload(pairing.clone(), Bytes::from_static(&[0, 0, 0, 1, 0]))
            .await
            .is_err()
    );
    assert!(matches!(*session.inbox.lock().unwrap(), Inbox::Waiting));

    upload(pairing.clone(), body.clone()).await.unwrap();
    assert!(
        upload(pairing, body)
            .await
            .unwrap_err()
            .contains("已收到资料")
    );
    let inbox = session.inbox.lock().unwrap();
    let Inbox::Received(received) = &*inbox else {
        panic!("backup not staged")
    };
    assert_eq!(received.manifest.backup_sha256, expected_hash);
}

#[test]
fn legacy_codes_preserve_certificate_identity_when_read_as_fingerprints() {
    let identity = rcgen::generate_simple_self_signed(vec![HOST.to_string()]).unwrap();
    let old = LegacyPairing {
        device: Device::Tv,
        addresses: vec![Ipv4Addr::new(192, 168, 1, 3)],
        port: 51000,
        cert: URL_SAFE_NO_PAD.encode(identity.cert.der()),
        token: Uuid::new_v4(),
    };
    let json = serde_json::to_string(&old).unwrap();
    for code in [
        format!("{JSON_PREFIX}{json}"),
        format!("{LEGACY_PREFIX}{}", URL_SAFE_NO_PAD.encode(&json)),
    ] {
        let pairing = decode_pairing(&code).unwrap();
        assert!(pairing.device == old.device);
        assert_eq!(pairing.token, old.token);
        assert_eq!(pairing.addresses, old.addresses);
        assert_eq!(pairing.port, old.port);
        assert_eq!(pairing.fingerprint, tls::fingerprint(identity.cert.der()));
    }
}
