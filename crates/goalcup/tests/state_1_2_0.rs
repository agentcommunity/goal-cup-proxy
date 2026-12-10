//! Written by goalcup 1.2.0. Never regenerate: a later release adds its own folder.
//!
//! `fixtures/state-1.2.0/` holds the seven state files of one 1.2.0 practice run continued once
//! (the first part's own files). A release during the event reads each with the type the program
//! reads it with (AGENTS.md: a release during the event continues what an earlier one started).

mod common;

use std::path::{Path, PathBuf};

use common::home::TempHome;
use common::worker::{CREDENTIAL, FakeWorker};
use goalcup::cli::continue_run::{Args, prepare};
use goalcup::cli::{ServerJson, read_json, saved_harness, server_json};
use goalcup::pipeline::counts::count_at;
use goalcup::pipeline::cursors::{Cursors, DurablePos};
use goalcup::pipeline::status::{Mode, Status};
use goalcup::upload::client::{ServerClient, Token};
use goalcup::upload::state::{self, State};
use serde_json::Value;

const RUN: &str = "r00000000000000a1";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/state-1.2.0")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

/// Every key and value of the fixture `name` is in `read`, the program's type written back. A type
/// that defaults a field would parse a renamed field to its default: this is what sees it.
fn keeps_every_value(name: &str, read: &impl serde::Serialize) {
    fn within(want: &Value, got: &Value, at: &str) {
        match (want, got) {
            (Value::Object(want), Value::Object(got)) => {
                for (k, v) in want {
                    let got = got.get(k).unwrap_or(&Value::Null);
                    within(v, got, &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(want, got, "{at}"),
        }
    }
    let want: Value = serde_json::from_slice(&fixture(name)).unwrap();
    within(&want, &serde_json::to_value(read).unwrap(), name);
}

#[test]
fn server_json_written_by_1_2_0_is_read() {
    let sj = read_json::<ServerJson>(&server_json(&fixtures())).expect("server.json parses");
    assert_eq!(sj.run, RUN);
    keeps_every_value("server.json", &sj);
}

#[test]
fn status_json_written_by_1_2_0_is_read() {
    let st = Status::read(&fixtures()).expect("status.json parses");
    assert_eq!(st.mode, Mode::Sealed);
    keeps_every_value("status.json", &st);
}

#[test]
fn upload_json_written_by_1_2_0_is_read() {
    let up = state::read(&fixtures()).expect("upload.json parses");
    assert_eq!(up.state, State::Done);
    keeps_every_value("upload.json", &up);
}

#[test]
fn setup_json_written_by_1_2_0_is_read() {
    assert_eq!(saved_harness(&fixtures()).as_deref(), Some("tester"));
}

#[test]
fn cursors_json_written_by_1_2_0_is_read() {
    let durable = DurablePos {
        part: "rec-00000000000000000000.gcr.zst".into(),
        index_len: 158,
    };
    let cursors = Cursors::read(&fixtures());
    assert_eq!(cursors.durable, Some(durable));
    keeps_every_value("cursors.json", &cursors);
}

#[test]
fn counts_jsonl_written_by_1_2_0_is_read() {
    let count = count_at(&fixtures(), 1).expect("the line of seq 1 parses");
    let count: Value = serde_json::from_slice(&count).unwrap();
    assert_eq!(count["held_peak"], 862);
}

/// The server made the part the saved call asked for, and its reply was lost: only the session id
/// read from `continue.json` gets that part back. A new id after a part that is not the last is a
/// `409`.
#[test]
fn continue_json_written_by_1_2_0_is_read() {
    let worker = FakeWorker::start();
    let t = TempHome::new();
    let (gc, project) = (t.home().join("b/gc"), t.home().join("p"));
    let run_dir = gc.join("runs").join(RUN);
    let first = run_dir.join("e0000000000000001");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    let connector = t.home().join("tester.toml");
    std::fs::write(
        &connector,
        "id = \"tester\"\nname = \"Tester\"\nprogram = \"true\"\n",
    )
    .unwrap();

    // The run as 1.2.0 left it before the call: its first part, pointed at this test's server,
    // connector file and folder.
    let mut sj: Value = serde_json::from_slice(&fixture("server.json")).unwrap();
    sj["server"] = worker.url().into();
    sj["connector"]["source"] = connector.to_string_lossy().into_owned().into();
    sj["entries"].as_array_mut().unwrap().truncate(1);
    sj["entries"][0]["workspace"] = project.to_string_lossy().into_owned().into();
    std::fs::write(server_json(&run_dir), sj.to_string()).unwrap();
    std::fs::write(run_dir.join("credential"), CREDENTIAL).unwrap();
    std::fs::write(run_dir.join("continue.json"), fixture("continue.json")).unwrap();
    std::fs::write(first.join("status.json"), fixture("status.json")).unwrap();

    let call: Value = serde_json::from_slice(&fixture("continue.json")).unwrap();
    let client = ServerClient::new(&worker.url(), Some(Token::new(CREDENTIAL)));
    let path = format!("/v1/runs/{RUN}/continue");
    let _: Value = client.json("POST", &path, Some(&call)).unwrap();

    let vars = [("PATH".to_owned(), std::env::var("PATH").unwrap_or_default())].into();
    let ready = prepare(&Args { run: None }, &gc, &project, &vars, &mut Vec::new())
        .unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(ready.facts.entry, "e0000000000000002");
    assert_eq!(worker.entries().len(), 2);
}
