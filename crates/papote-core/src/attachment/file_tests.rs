use super::*;

#[test]
fn a_name_is_one_plain_file_name() {
    assert_eq!(safe_name("report.pdf"), "report.pdf");
    assert_eq!(safe_name("../../etc/passwd"), "passwd");
    assert_eq!(safe_name("..\\..\\Windows\\win.ini"), "win.ini");
    assert_eq!(safe_name("C:\\Users\\x\\notes.txt"), "notes.txt");
    assert_eq!(safe_name("/abs/path/"), "file");
    assert_eq!(safe_name(".."), "file");
    assert_eq!(safe_name("."), "file");
    assert_eq!(safe_name(""), "file");
    assert_eq!(safe_name("   "), "file");
    assert_eq!(safe_name("a:b*c?.txt"), "a_b_c_.txt");
    assert_eq!(safe_name("bell\u{7}\n.txt"), "bell__.txt");
    assert_eq!(safe_name("trailing. . "), "trailing");
    assert_eq!(safe_name(".env"), ".env");
    assert_eq!(safe_name("CON"), "_CON");
    assert_eq!(safe_name("con.txt"), "_con.txt");
    assert_eq!(safe_name("lpt1.log"), "_lpt1.log");
    assert_eq!(safe_name("console.txt"), "console.txt");
    assert_eq!(safe_name("rapport été.docx"), "rapport été.docx");
}

#[test]
fn a_long_name_is_cut_and_keeps_its_extension() {
    let long = format!("{}.pdf", "a".repeat(300));
    let cut = safe_name(&long);
    assert_eq!(cut.chars().count(), 120);
    assert!(cut.ends_with(".pdf"));
    let odd = format!("x.{}", "b".repeat(300));
    assert_eq!(safe_name(&odd).chars().count(), 120);
}

#[test]
fn a_cut_name_ends_in_no_dot_or_space() {
    let raw = format!("{} .{}", "x".repeat(118), "b".repeat(25));
    let name = safe_name(&raw);
    assert!(!name.ends_with(['.', ' ']), "{name:?}");
    assert_eq!(name, "x".repeat(118));
}

#[test]
fn a_name_stays_within_the_bytes_of_a_disk_name() {
    let wide = format!("{}.x", "界".repeat(84));
    let name = safe_name(&wide);
    assert!(
        name.len() <= NAME_MAX_BYTES && name.ends_with(".x"),
        "{name:?}"
    );
    let again = unique_name(&wide, [wide.as_str()]);
    assert!(again.len() <= 255 && again.ends_with("-2.x"), "{again:?}");
    let huge = "界".repeat(120);
    assert!(safe_name(&huge).len() <= NAME_MAX_BYTES);
}

#[test]
fn a_taken_name_gets_a_number() {
    assert_eq!(unique_name("a.pdf", ["b.pdf"]), "a.pdf");
    assert_eq!(unique_name("a.pdf", ["A.PDF"]), "a-2.pdf");
    assert_eq!(unique_name("a.pdf", ["a.pdf", "a-2.pdf"]), "a-3.pdf");
    assert_eq!(unique_name("Makefile", ["makefile"]), "Makefile-2");
    assert_eq!(unique_name(".env", [".env"]), ".env-2");
}

#[test]
fn what_the_model_reads_names_the_file_its_size_and_its_path() {
    let conv = ConversationId::parse(&format!("c_{:026}", 1)).unwrap();
    let path = placed_path(&conv, "report.pdf");
    assert_eq!(path, format!(".papote/attachments/c_{:026}/report.pdf", 1));
    assert!(is_plain_relative(&path));
    assert_eq!(
        attached_text("report.pdf", 120 * 1024, &path),
        format!("[file attached: report.pdf (120 KB), saved at {path} in the working folder]")
    );
    assert_eq!(human_size(10), "10 B");
    assert_eq!(human_size(1025), "2 KB");
    assert_eq!(human_size(3 * 1024 * 1024 / 2), "1.5 MB");
}

#[test]
fn only_plain_relative_paths_are_placed() {
    for bad in [
        "", "/a", "a//b", "a/../b", "./a", "a\\b", "C:/a", "c:a", "a/",
    ] {
        assert!(!is_plain_relative(bad), "{bad:?}");
    }
    assert!(is_plain_relative(".papote/attachments/c_1/a b.txt"));
}

#[test]
fn no_staging_refuses_new_files_and_holds_nothing() {
    crate::fakes::block_on(no_staging());
}

async fn no_staging() {
    let id = AttachmentId::parse(&format!("a_{:026}", 1)).unwrap();
    let staging = NoFileStaging;
    assert_eq!(staging.create(&id).await, Err(StagingError::Unavailable));
    assert_eq!(
        staging.append(&id, 0, vec![1]).await,
        Err(StagingError::Unavailable)
    );
    assert_eq!(staging.len(&id).await, Ok(None));
    assert_eq!(staging.remove(&id).await, Ok(()));
    assert_eq!(staging.place(&id, Path::new("."), "a.txt").await, Ok(false));
    assert_eq!(staging.staged().await, Ok(Vec::new()));
}

#[test]
fn staging_errors_say_what_failed() {
    assert_eq!(
        StagingError::WrongOffset {
            offset: 2,
            received: 6
        }
        .to_string(),
        "the part starts at byte 2, but 6 bytes were received"
    );
    assert!(StagingError::Outside("x".into()).to_string().contains('x'));
    assert_eq!(StagingError::Io("disk".into()).to_string(), "disk");
    assert!(!StagingError::Unavailable.to_string().is_empty());
}

#[test]
fn a_long_name_with_a_long_extension_is_cut_as_a_whole() {
    let raw = format!("{}.{}", "a".repeat(50), "e".repeat(70));
    assert!(safe_name(&raw).chars().count() <= 120);
    assert_eq!(unique_name("a", ["a", "a-2", "a-3"]), "a-4");
}
