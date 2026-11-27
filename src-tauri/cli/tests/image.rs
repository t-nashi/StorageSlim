use std::{fs, path::PathBuf, process::Command};

use serde_json::Value;

fn sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/size-increase/lowquality-640x480.jpg")
}

fn cli() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_storageslim-cli"));
    command.args(["image", "--jpeg-quality", "80", "--quiet"]);
    command
}

#[test]
fn writes_original_bytes_and_reports_other_inputs_separately() {
    let dir = tempfile::tempdir().unwrap();
    let source = sample();
    let result = cli()
        .arg("--output")
        .arg(dir.path())
        .arg(&source)
        .arg(dir.path().join("missing.jpg"))
        .output()
        .unwrap();

    assert_eq!(result.status.code(), Some(1));
    assert!(result.stderr.is_empty());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    assert_eq!(report["results"][0]["success"], true);
    assert_eq!(report["results"][0]["savedSize"], 0);
    let output = dir.path().join(source.file_name().unwrap());
    assert_eq!(fs::read(output).unwrap(), fs::read(source).unwrap());
}

#[test]
fn overwrite_refuses_to_replace_a_different_input_in_the_same_batch() {
    let dir = tempfile::tempdir().unwrap();
    let input_jpeg = dir.path().join("image.jpg");
    let input_png = dir.path().join("image.png");
    fs::copy(sample(), &input_jpeg).unwrap();
    let png =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/input/sample-graphic.png");
    fs::copy(png, &input_png).unwrap();

    let result = cli()
        .args(["--format", "jpeg", "--overwrite", "--output"])
        .arg(dir.path())
        .args([&input_jpeg, &input_png])
        .output()
        .unwrap();

    assert_eq!(result.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["success"], true);
    assert_eq!(results[1]["success"], false);
    assert_eq!(fs::read(input_jpeg).unwrap(), fs::read(sample()).unwrap());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}
