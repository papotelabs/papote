//! Tests of the image record's parsing, hostile inputs first: digests, references, platforms
//! and the inspect output are all typed or pasted by a person, or written by a build.

use super::*;
use semver::Version;

const D: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const E: &str = "sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

#[test]
fn digests_have_one_spelling() {
    assert_eq!(Digest::parse(D).unwrap().as_str(), D);
    let upper = D.to_uppercase().replace("SHA256", "sha256");
    for bad in [
        "",
        "sha256:",
        "sha256:0123",
        &D[7..],
        &format!("{D}0"),
        &format!(" {D}"),
        &format!("{D}\n"),
        &upper,
        &D.replace("sha256", "SHA256"),
        &D.replace("sha256", "sha512"),
        &D.replace('0', "g"),
        "sha256:../../../../etc/passwd",
    ] {
        assert!(Digest::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn references_are_a_registry_and_a_repository_without_tag() {
    for fine in [
        DEFAULT_REFERENCE,
        "localhost:5000/papote-server",
        "registry.example.com:443/team/papote__server",
        "ghcr.io/a/b.c-d--e",
    ] {
        assert!(check_reference(fine).is_ok(), "{fine:?}");
    }
    for bad in [
        "",
        "papote-server",
        "papotelabs/papote-server",
        "ghcr.io",
        "ghcr.io/",
        "GHCR.io/papotelabs/papote-server",
        "ghcr.io/PapoteLabs/papote-server",
        "ghcr.io/papotelabs/papote-server:1.0.0",
        &format!("ghcr.io/papotelabs/papote-server@{D}"),
        "https://ghcr.io/papotelabs/papote-server",
        "ghcr.io/papotelabs/../papote-server",
        "ghcr.io/papotelabs//papote-server",
        "ghcr.io/papotelabs/papote-server/",
        "ghcr.io/papotelabs/-x",
        "ghcr.io/papotelabs/x_",
        "ghcr.io/papotelabs/a___b",
        "ghcr.io/papotelabs/a b",
        "ghcr.io:99999x/a",
        "-ghcr.io/a",
        "ghcr.io/a\nb",
    ] {
        assert!(check_reference(bad).is_err(), "{bad:?}");
    }
    assert!(check_reference(&format!("ghcr.io/{}", "a".repeat(260))).is_err());
}

#[test]
fn platforms_are_os_arch_and_an_optional_variant() {
    let p = parse_platform_arg(&format!("linux/arm64/v8={D}")).unwrap();
    assert_eq!(p.platform, "linux/arm64/v8");
    assert_eq!(p.digest.unwrap().as_str(), D);
    assert_eq!(parse_platform_arg("linux/amd64").unwrap().digest, None);
    for bad in [
        "linux",
        "linux/",
        "/amd64",
        "linux/amd64/v8/x",
        "Linux/amd64",
        "linux/../x",
        "linux/amd64=",
        "linux/amd64=sha256:00",
        "linux\\amd64",
    ] {
        assert!(parse_platform_arg(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_record_is_sorted_checked_and_reads_back() {
    let v = Version::parse("0.4.0-beta.1").unwrap();
    let platforms = vec![
        parse_platform_arg(&format!("linux/arm64={E}")).unwrap(),
        parse_platform_arg(&format!("linux/amd64={D}")).unwrap(),
    ];
    let file = ImageFile::new(DEFAULT_REFERENCE, Digest::parse(D).unwrap(), &v, platforms).unwrap();
    assert_eq!(file.platforms[0].platform, "linux/amd64");
    assert_eq!(file.pinned(), format!("{DEFAULT_REFERENCE}@{D}"));
    let bytes = file.to_bytes().unwrap();
    assert_eq!(ImageFile::from_bytes(&bytes).unwrap(), file);

    let twice = vec![
        parse_platform_arg("linux/amd64").unwrap(),
        parse_platform_arg(&format!("linux/amd64={D}")).unwrap(),
    ];
    assert!(ImageFile::new(DEFAULT_REFERENCE, Digest::parse(D).unwrap(), &v, twice).is_err());
    assert!(ImageFile::new(DEFAULT_REFERENCE, Digest::parse(D).unwrap(), &v, vec![]).is_err());
}

#[test]
fn a_recorded_file_with_unknown_or_bad_fields_is_refused() {
    let good = format!(
        r#"{{"reference":"{DEFAULT_REFERENCE}","digest":"{D}","version":"1.0.0","platforms":[{{"platform":"linux/amd64"}}]}}"#
    );
    assert!(ImageFile::from_bytes(good.as_bytes()).is_ok());
    for bad in [
        good.replace(D, "sha256:00"),
        good.replace("1.0.0", "../1"),
        good.replace("linux/amd64", "linux"),
        good.replace(r#""platforms""#, r#""yanked":false,"platforms""#),
        good.replace(DEFAULT_REFERENCE, "ghcr.io/x:latest"),
    ] {
        assert!(ImageFile::from_bytes(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn image_targets_stay_in_their_folder() {
    let v = Version::parse("1.2.3-rc.1+build.5").unwrap();
    assert_eq!(
        image_target(&v).unwrap(),
        "papote-server/1.2.3-rc.1+build.5/image.json"
    );
}

/// As `docker buildx imagetools inspect --format '{{json .Manifest}}'` prints a two-platform
/// index with provenance attestations.
fn inspect(media: &str) -> String {
    format!(
        r#"{{
  "schemaVersion": 2,
  "mediaType": "{media}",
  "digest": "{D}",
  "size": 1609,
  "manifests": [
    {{"mediaType": "application/vnd.oci.image.manifest.v1+json", "digest": "{E}", "size": 1,
      "platform": {{"architecture": "amd64", "os": "linux"}}}},
    {{"mediaType": "application/vnd.oci.image.manifest.v1+json", "digest": "{D}", "size": 1,
      "platform": {{"architecture": "arm64", "os": "linux", "variant": "v8"}}}},
    {{"mediaType": "application/vnd.oci.image.manifest.v1+json", "digest": "{E}", "size": 1,
      "annotations": {{"vnd.docker.reference.digest": "{E}",
                      "vnd.docker.reference.type": "attestation-manifest"}},
      "platform": {{"architecture": "unknown", "os": "unknown"}}}}
  ]
}}"#
    )
}

#[test]
fn inspect_output_gives_the_index_digest_and_runnable_platforms() {
    let (digest, platforms) = from_inspect(&inspect(OCI_INDEX)).unwrap();
    assert_eq!(digest.as_str(), D);
    let names: Vec<&str> = platforms.iter().map(|p| p.platform.as_str()).collect();
    assert_eq!(names, ["linux/amd64", "linux/arm64/v8"]);
    assert_eq!(platforms[0].digest.as_ref().unwrap().as_str(), E);
    assert!(from_inspect(&inspect(DOCKER_LIST)).is_ok());
}

#[test]
fn inspect_output_that_is_not_a_clean_index_is_refused() {
    let single =
        inspect(OCI_INDEX).replace(OCI_INDEX, "application/vnd.oci.image.manifest.v1+json");
    let no_digest = inspect(OCI_INDEX).replacen(&format!("\"digest\": \"{D}\","), "", 1);
    let bad_digest = inspect(OCI_INDEX).replacen(D, "sha256:abc", 1);
    let bad_platform = inspect(OCI_INDEX).replace("\"amd64\"", "\"../x\"");
    let only_attestation = format!(
        r#"{{"mediaType":"{OCI_INDEX}","digest":"{D}","manifests":[
        {{"digest":"{E}","platform":{{"architecture":"unknown","os":"unknown"}}}}]}}"#
    );
    for bad in [
        single,
        no_digest,
        bad_digest,
        bad_platform,
        only_attestation,
        "not json".into(),
        "[]".into(),
    ] {
        assert!(from_inspect(&bad).is_err(), "{bad}");
    }
}
