use std::fmt;

use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;

use crate::{Error, document};

pub(crate) const NAMESPACE_V4: &str =
    "http://www.odb.belastingdienst.nl/Belastingdienst/BCPP/1.1/structures/XmlauditfileXAF_4.0";

/// A version of the XAF format, as recognised by [`detect_version`].
///
/// Only [`Version::V4_0`] can be read; the others are recognised so that a caller can tell the
/// user which version a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Version {
    /// XAF 3.1.
    V3_1,
    /// XAF 3.2.
    V3_2,
    /// XAF 4.0.x. The minor revisions share one namespace.
    V4_0,
}

impl Version {
    const ALL: [Self; 3] = [Self::V3_1, Self::V3_2, Self::V4_0];

    /// The namespace of the root element that identifies this version.
    pub fn namespace(self) -> &'static str {
        match self {
            Self::V3_1 => "http://www.auditfiles.nl/XAF/3.1",
            Self::V3_2 => "http://www.auditfiles.nl/XAF/3.2",
            Self::V4_0 => NAMESPACE_V4,
        }
    }

    /// The version number, for example `"4.0"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V3_1 => "3.1",
            Self::V3_2 => "3.2",
            Self::V4_0 => "4.0",
        }
    }

    /// Whether this crate can read files of this version.
    pub fn is_supported(self) -> bool {
        self == Self::V4_0
    }

    fn from_namespace(namespace: &[u8]) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|version| version.namespace().as_bytes() == namespace)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Determines the XAF version of a file from the root element and its namespace.
///
/// Only the start of the file is read, up to the root element, so this is cheap even for a large
/// file and works for versions this crate cannot read. Returns `None` when the input is not an
/// auditfile of a known version: not XML, a different root element, no or an unknown namespace,
/// or an encoding the reader does not support (UTF-16 and UTF-32).
///
/// ```
/// use xaf_auditfile::{Version, detect_version};
///
/// let xml = br#"<auditfile xmlns="http://www.auditfiles.nl/XAF/3.2"><header/></auditfile>"#;
/// assert_eq!(detect_version(xml), Some(Version::V3_2));
/// assert!(!Version::V3_2.is_supported());
/// assert_eq!(detect_version(b"<invoice/>"), None);
/// ```
pub fn detect_version(xml: &[u8]) -> Option<Version> {
    recognise_root(xml).ok()
}

/// Rejects the encodings the reader cannot parse: UTF-16 and UTF-32. They are recognised by a byte
/// order mark, or by a null byte among the first four bytes, which no ASCII-compatible encoding
/// has there. Other encodings are handled while reading.
pub(crate) fn check_encoding(head: &[u8]) -> Result<(), Error> {
    let byte_order_mark = head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]);
    let null_byte = head.iter().take(4).any(|&byte| byte == 0);
    if byte_order_mark || null_byte {
        return Err(Error::Encoding(
            "UTF-16 and UTF-32 are not supported, convert the file to UTF-8".into(),
        ));
    }
    Ok(())
}

/// Determines the XAF version from the namespace of the root element, without reading further,
/// and rejects a version that cannot be read.
pub(crate) fn detect(xml: &[u8]) -> Result<Version, Error> {
    let version = recognise_root(xml)?;
    supported(version)?;
    Ok(version)
}

/// Finds the root element and recognises its version, supported or not.
fn recognise_root(xml: &[u8]) -> Result<Version, Error> {
    check_encoding(xml)?;
    let mut reader = NsReader::from_reader(xml);
    loop {
        let (namespace, event) = reader.read_resolved_event()?;
        match event {
            Event::Start(root) | Event::Empty(root) => return recognise(&namespace, &root),
            Event::Text(text) if !document::is_blank(&text) => return Err(document::outside_root()),
            Event::Eof => {
                return Err(Error::NotAnAuditfile("the file has no root element".into()));
            }
            _ => {}
        }
    }
}

/// Decides from the root element and its namespace whether this is a supported auditfile.
pub(crate) fn classify(
    namespace: &ResolveResult<'_>,
    root: &BytesStart<'_>,
) -> Result<Version, Error> {
    let version = recognise(namespace, root)?;
    supported(version)?;
    Ok(version)
}

fn supported(version: Version) -> Result<(), Error> {
    if version.is_supported() {
        Ok(())
    } else {
        Err(Error::UnsupportedVersion(version.namespace().into()))
    }
}

/// Decides from the root element and its namespace which version of auditfile this is.
fn recognise(namespace: &ResolveResult<'_>, root: &BytesStart<'_>) -> Result<Version, Error> {
    let name = root.local_name();
    if name.as_ref() != b"auditfile" {
        return Err(Error::NotAnAuditfile(format!(
            "the root element is `{}`, expected `auditfile`",
            String::from_utf8_lossy(name.as_ref())
        )));
    }

    match namespace {
        ResolveResult::Bound(ns) => Version::from_namespace(ns.as_ref()).ok_or_else(|| {
            Error::UnsupportedVersion(String::from_utf8_lossy(ns.as_ref()).into_owned())
        }),
        ResolveResult::Unbound => Err(Error::NotAnAuditfile(
            "the root element has no namespace".into(),
        )),
        ResolveResult::Unknown(prefix) => Err(Error::NotAnAuditfile(format!(
            "the root element uses the undeclared prefix `{}`",
            String::from_utf8_lossy(prefix)
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(attributes: &str) -> String {
        format!("<auditfile {attributes}><header/></auditfile>")
    }

    fn v4() -> String {
        root(&format!("xmlns=\"{NAMESPACE_V4}\""))
    }

    #[test]
    fn detects_version_4_with_default_namespace() {
        assert_eq!(detect(v4().as_bytes()).unwrap(), Version::V4_0);
    }

    #[test]
    fn detects_version_4_with_prefixed_namespace() {
        let xml = format!("<x:auditfile xmlns:x=\"{NAMESPACE_V4}\"/>");
        assert_eq!(detect(xml.as_bytes()).unwrap(), Version::V4_0);
    }

    #[test]
    fn skips_declaration_comments_and_whitespace() {
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- exported -->\n{}",
            v4()
        );
        assert_eq!(detect(xml.as_bytes()).unwrap(), Version::V4_0);
    }

    #[test]
    fn accepts_a_byte_order_mark() {
        let mut xml = b"\xEF\xBB\xBF".to_vec();
        xml.extend_from_slice(v4().as_bytes());
        assert_eq!(detect(&xml).unwrap(), Version::V4_0);
    }

    #[test]
    fn other_namespace_is_an_unsupported_version() {
        let xml = root("xmlns=\"http://www.auditfiles.nl/XAF/3.2\"");
        match detect(xml.as_bytes()) {
            Err(Error::UnsupportedVersion(ns)) => {
                assert_eq!(ns, "http://www.auditfiles.nl/XAF/3.2")
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn other_version_is_reported_even_when_the_body_is_not_valid_for_4() {
        let xml = "<auditfile xmlns=\"urn:other\"><nonsense/></auditfile>";
        assert!(matches!(
            detect(xml.as_bytes()),
            Err(Error::UnsupportedVersion(_))
        ));
    }

    #[test]
    fn missing_namespace_is_not_an_auditfile() {
        assert!(matches!(
            detect(root("").as_bytes()),
            Err(Error::NotAnAuditfile(_))
        ));
    }

    #[test]
    fn undeclared_prefix_is_not_an_auditfile() {
        assert!(matches!(
            detect(b"<x:auditfile/>"),
            Err(Error::NotAnAuditfile(_))
        ));
    }

    #[test]
    fn other_root_element_is_not_an_auditfile() {
        let xml = format!("<invoice xmlns=\"{NAMESPACE_V4}\"/>");
        match detect(xml.as_bytes()) {
            Err(Error::NotAnAuditfile(message)) => assert!(message.contains("`invoice`")),
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn empty_input_has_no_root() {
        assert!(matches!(detect(b""), Err(Error::NotAnAuditfile(_))));
        assert!(matches!(detect(b"  \n"), Err(Error::NotAnAuditfile(_))));
    }

    #[test]
    fn detect_version_recognises_versions_that_cannot_be_read() {
        for version in Version::ALL {
            let xml = root(&format!("xmlns=\"{}\"", version.namespace()));
            assert_eq!(detect_version(xml.as_bytes()), Some(version));
        }
    }

    #[test]
    fn detect_version_only_supports_4_0() {
        let supported: Vec<_> = Version::ALL
            .into_iter()
            .filter(|v| v.is_supported())
            .collect();
        assert_eq!(supported, [Version::V4_0]);
    }

    #[test]
    fn detect_version_ignores_the_body() {
        let xml = format!(
            "<auditfile xmlns=\"{}\"><nonsense",
            Version::V3_2.namespace()
        );
        assert_eq!(detect_version(xml.as_bytes()), Some(Version::V3_2));
    }

    #[test]
    fn detect_version_is_none_for_anything_else() {
        assert_eq!(detect_version(b""), None);
        assert_eq!(detect_version(b"not xml"), None);
        assert_eq!(detect_version(root("").as_bytes()), None);
        assert_eq!(detect_version(root("xmlns=\"urn:other\"").as_bytes()), None);
        assert_eq!(detect_version(b"<invoice xmlns=\"urn:other\"/>"), None);
        assert_eq!(detect_version(b"\xFF\xFE<\0a\0"), None);
    }

    #[test]
    fn version_shows_its_number() {
        assert_eq!(Version::V4_0.to_string(), "4.0");
        assert_eq!(Version::V3_2.to_string(), "3.2");
    }

    #[test]
    fn broken_xml_before_the_root_is_an_xml_error() {
        assert!(matches!(detect(b"<!-- never closed"), Err(Error::Xml(_))));
    }
}
