use super::*;
use crate::pi::protocol::MessageUpdate;
use std::path::PathBuf;

fn mock(mode: &str, workspace: &Path) -> (Client, ExitGuard, broadcast::Receiver<Record>) {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/mock-pi.mjs");
    let mut command = tokio::process::Command::new("node");
    command
        .arg(fixture)
        .arg(mode)
        .current_dir(workspace)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Client::spawn(command).expect("mock Pi starts with Node.js")
}

#[tokio::test]
async fn matches_out_of_order_responses_and_preserves_the_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("ภาษาไทย with spaces");
    std::fs::create_dir(&workspace).unwrap();
    let (client, _exit, _) = mock("reorder", &workspace);
    let (state, models) = tokio::try_join!(
        client.request(Command::State),
        client.request(Command::Models)
    )
    .unwrap();
    assert_eq!(Path::new(state["cwd"].as_str().unwrap()), workspace);
    assert_eq!(models["models"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn streams_text_and_tools_and_can_abort() {
    let temp = tempfile::tempdir().unwrap();
    let (client, _exit, mut events) = mock("stream", temp.path());
    let accepted = client
        .request(Command::Prompt {
            message: "Hello".into(),
            images: vec![],
        })
        .await
        .unwrap();
    assert_eq!(accepted["disposition"], "started");
    let mut saw_delta = false;
    let mut saw_tool = false;
    while !(saw_delta && saw_tool) {
        match timeout(Duration::from_secs(3), events.recv())
            .await
            .unwrap()
            .unwrap()
        {
            Record::MessageUpdate {
                update: MessageUpdate::TextDelta { delta, .. },
            } => {
                saw_delta = delta == "ภาษาไทย";
            }
            Record::ToolExecutionEnd { name, .. } => saw_tool = name == "read",
            _ => {}
        }
    }
    client.request(Command::Abort).await.unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(3), events.recv())
            .await
            .unwrap()
            .unwrap(),
        Record::AgentSettled
    ));
    let path = PathBuf::from("session.jsonl");
    let result = client
        .request(Command::SwitchSession { path })
        .await
        .unwrap();
    assert_eq!(result["sessionPath"], "session.jsonl");
}

#[tokio::test]
async fn disconnects_after_bad_frames_or_child_exit() {
    let temp = tempfile::tempdir().unwrap();
    for mode in ["malformed", "exit"] {
        let (client, _exit, mut events) = mock(mode, temp.path());
        assert!(client.request(Command::State).await.is_err());
        assert!(matches!(
            timeout(Duration::from_secs(3), events.recv())
                .await
                .unwrap()
                .unwrap(),
            Record::Disconnected { .. }
        ));
    }
}

#[tokio::test]
async fn accepts_crlf_and_rejects_unbounded_frames() {
    let mut good = BufReader::new(&b"abc\r\n"[..]);
    assert_eq!(read_frame(&mut good, 10).await.unwrap().unwrap(), b"abc");
    let mut bad = BufReader::new(&b"abcde\n"[..]);
    assert_eq!(
        read_frame(&mut bad, 4).await.unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[tokio::test]
async fn shutdown_closes_the_process_and_request_queue() {
    let temp = tempfile::tempdir().unwrap();
    let (client, exit, mut events) = mock("idle", temp.path());
    client.request(Command::State).await.unwrap();
    exit.stop().await;
    assert!(client.request(Command::State).await.is_err());
    assert!(matches!(
        events.recv().await.unwrap(),
        Record::Disconnected { .. }
    ));
}
