use fk_app::crash::Reports;

fn files(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[test]
fn a_report_names_version_thread_and_message() {
    let dir = tempfile::tempdir().unwrap();
    let reports = Reports::new(dir.path().to_path_buf(), 5);
    let path = reports
        .write("fk-ui", "index out of range", "src/ui/app.rs:10")
        .unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    assert!(text.contains("thread: fk-ui"), "{text}");
    assert!(text.contains("message: index out of range"), "{text}");
    assert!(text.contains("location: src/ui/app.rs:10"), "{text}");
}

#[test]
fn reports_stop_at_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let reports = Reports::new(dir.path().to_path_buf(), 2);
    let written: Vec<bool> = (0..3)
        .map(|i| reports.write("t", &format!("panic {i}"), "here").is_some())
        .collect();
    assert_eq!(written, vec![true, true, false]);
    assert_eq!(files(dir.path()).len(), 2);
}
