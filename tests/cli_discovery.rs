use std::{collections::BTreeSet, process::Command};

#[test]
fn json_discovery_matches_top_level_help_without_creating_a_project() {
    let root = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_dormant"))
            .args(args)
            .current_dir(root.path())
            .env("DORMANT_DATA_DIR", root.path().join("state"))
            .env("DORMANT_CONFIG_DIR", root.path().join("config"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        assert!(output.stderr.is_empty(), "{:?}", output);
        output.stdout
    };

    let help = String::from_utf8(run(&["--help"])).unwrap();
    let commands = help
        .split_once("Commands:\n")
        .unwrap()
        .1
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .collect::<BTreeSet<_>>();

    let report: serde_json::Value = serde_json::from_slice(&run(&["--json"])).unwrap();
    assert_eq!(report["schema"], 1);
    assert_eq!(report["hint"], "Run dormant --help");
    let names = report["commands"].as_array().unwrap();
    let actual = names
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(actual.len(), names.len());
    assert!(actual.contains("demo") && actual.contains("audit"));
    assert_eq!(actual, commands);

    assert!(!root.path().read_dir().unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("dormant-practice-")
    }));
    let scan: serde_json::Value = serde_json::from_slice(&run(&["scan", "--json"])).unwrap();
    assert!(scan["projects"].as_array().unwrap().is_empty());
}
