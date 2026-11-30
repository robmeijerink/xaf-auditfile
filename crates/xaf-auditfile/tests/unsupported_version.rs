use xaf_auditfile::{Auditfile, Error, Version, detect_version};

#[test]
fn a_3_2_file_is_an_unsupported_version() {
    match Auditfile::from_path("tests/fixtures/xaf32.xaf") {
        Err(Error::UnsupportedVersion(namespace)) => {
            assert_eq!(namespace, "http://www.auditfiles.nl/XAF/3.2");
        }
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn the_version_is_reported_before_the_contents_are_read() {
    let result = Auditfile::from_path("tests/fixtures/xaf32.xaf");
    assert!(!matches!(result, Err(Error::Deserialize(_))));
}

#[test]
fn a_3_2_file_is_recognised_by_detect_version() {
    let bytes = std::fs::read("tests/fixtures/xaf32.xaf").unwrap();
    assert_eq!(detect_version(&bytes), Some(Version::V3_2));
}

#[test]
fn a_4_0_file_is_recognised_by_detect_version() {
    let bytes = std::fs::read("tests/fixtures/webshop.xaf").unwrap();
    assert_eq!(detect_version(&bytes), Some(Version::V4_0));
}
