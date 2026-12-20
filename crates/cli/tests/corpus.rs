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
fn automatic_names_match_corpus_except_ambiguous_short_name() {
    for row in CASES.lines() {
        let parts: Vec<_> = row.split('\t').collect();
        // Both GBK and UTF-8 are valid for this isolated name. Test the override below.
        if parts[0] != "short_gbk" {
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
