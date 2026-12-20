use std::path::Path;
use std::process::Command;

const CASES: &str = include_str!("../../../tests/corpus/expected.tsv");

fn run(case: &str, args: &[&str]) -> std::process::Output {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(format!("{case}.zip"));
    Command::new(env!("CARGO_BIN_EXE_zip-list"))
        .args(args)
        .arg(path)
        .output()
        .unwrap()
}

fn check(case: &str, args: &[&str], expected: &[&str]) -> String {
    let output = run(case, args);
    assert!(
        output.status.success(),
        "{case}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let mut lines = stdout.lines();
    let header = lines.next().expect("missing encoding").to_owned();
    assert_eq!(lines.collect::<Vec<_>>(), expected, "{case} {args:?}");
    header
}

#[test]
fn automatic_names_match_unambiguous_reference_cases() {
    for row in CASES.lines() {
        let parts: Vec<_> = row.split('\t').collect();
        if !parts[0].starts_with("ambiguous_") {
            check(parts[0], &[], &parts[2..]);
        }
    }
}

#[test]
fn manual_encoding_matches_all_labelled_cases() {
    for row in CASES.lines() {
        let parts: Vec<_> = row.split('\t').collect();
        if parts[1] != "-" {
            check(parts[0], &["--encoding", parts[1]], &parts[2..]);
        }
    }
}

#[test]
fn identical_bytes_warn_and_offer_both_readings() {
    let mut first = None;
    for key in ["ambiguous_gbk", "ambiguous_utf8"] {
        let output = run(key, &[]);
        assert!(output.status.success());
        let warning = String::from_utf8(output.stderr).unwrap();
        for word in ["歧义", "UTF-8", "GBK", "--encoding"] {
            assert!(warning.contains(word), "{warning}");
        }
        let stdout = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<_> = stdout.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(matches!(lines[1], "©.txt" | "漏.txt"));
        if let Some(previous) = first {
            assert_eq!(stdout, previous);
        }
        first = Some(stdout);
        for (label, expected) in [("gbk", "漏.txt"), ("utf-8", "©.txt")] {
            let args = ["--encoding", label];
            check(key, &args, &[expected]);
            assert!(run(key, &args).stderr.is_empty());
        }
    }
}

#[test]
fn declared_unicode_and_ascii_need_no_warning() {
    for key in ["ascii", "utf8", "unicode_path", "flag_first"] {
        let output = run(key, &[]);
        assert!(output.status.success() && output.stderr.is_empty(), "{key}");
    }
}

#[test]
fn manual_gbk_resolves_ambiguous_short_name() {
    let header = check("short_gbk", &["--encoding", "GbK"], &["图片.jpg"]);
    assert!(header.contains("GBK"), "{header}");
}

#[test]
fn manual_encoding_respects_explicit_unicode() {
    check("flag_first", &["--encoding", "big5"], &["优先.txt"]);
    check("central_only", &["--encoding", "gbk"], &["仅中央目录.txt"]);
}

#[test]
fn unknown_encoding_fails_without_printing_names() {
    let output = run("gbk", &["--encoding", "no-such-codec"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such-codec"));
}
