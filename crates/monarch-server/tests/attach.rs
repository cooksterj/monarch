//! End to end: a real server, a real PTY, a client speaking the protocol.

use std::path::Path;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use monarch_core::{AgentState, PaneId};
use monarch_proto::{AgentStatus, ClientMsg, FrameCodec, Hello, HelloAck, ScreenSize, ServerMsg};
use monarch_server::{LaunchConfig, PaneSpec, Server, ServerConfig};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::time::timeout;
use tokio_util::codec::{FramedRead, FramedWrite};

type Rx = FramedRead<OwnedReadHalf, FrameCodec<ServerMsg, ClientMsg>>;
type Tx = FramedWrite<OwnedWriteHalf, FrameCodec<ServerMsg, ClientMsg>>;

const WAIT: Duration = Duration::from_secs(10);

async fn connect(socket: &Path) -> (Rx, Tx) {
    let mut stream = timeout(WAIT, async {
        loop {
            if let Ok(s) = UnixStream::connect(socket).await {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("server socket");
    let mut hello = serde_json::to_vec(&Hello::attach("test")).expect("json");
    hello.push(b'\n');
    stream.write_all(&hello).await.expect("hello");
    let mut line = Vec::new();
    while let Ok(byte) = stream.read_u8().await {
        if byte == b'\n' {
            break;
        }
        line.push(byte);
    }
    let ack: HelloAck = serde_json::from_slice(&line).expect("ack");
    assert!(ack.ok, "{ack:?}");
    let (rd, wr) = stream.into_split();
    (
        FramedRead::new(rd, FrameCodec::default()),
        FramedWrite::new(wr, FrameCodec::default()),
    )
}

/// Reads until a frame satisfies `pred`, returning that message.
async fn until(rx: &mut Rx, mut pred: impl FnMut(&ServerMsg) -> bool) -> ServerMsg {
    timeout(WAIT, async {
        loop {
            let msg = rx.next().await.expect("stream open").expect("valid frame");
            if pred(&msg) {
                return msg;
            }
        }
    })
    .await
    .expect("expected message in time")
}

fn config(socket: &Path, pane: PaneSpec) -> ServerConfig {
    ServerConfig {
        session: "t".into(),
        socket: Some(socket.into()),
        panes: vec![pane],
        launch: LaunchConfig {
            scrollback: 100,
            ..LaunchConfig::default()
        },
        ..ServerConfig::default()
    }
}

fn shows(msg: &ServerMsg, text: &str) -> bool {
    let runs: Vec<_> = match msg {
        ServerMsg::Snapshot(s) => s.rows.iter().flatten().collect(),
        ServerMsg::Delta(d) => d.rows.iter().flat_map(|r| &r.runs).collect(),
        _ => return false,
    };
    runs.iter().any(|run| run.text.contains(text))
}

#[tokio::test(flavor = "multi_thread")]
async fn attach_type_echo_ping_and_exit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("t.sock");
    let cat = PaneSpec {
        argv: vec!["cat".into()],
        ..PaneSpec::default()
    };
    let server = tokio::spawn(Server::serve(config(&socket, cat)));
    let (mut rx, mut tx) = connect(&socket).await;

    let layout = until(&mut rx, |m| matches!(m, ServerMsg::Layout(_))).await;
    assert!(matches!(layout, ServerMsg::Layout(l) if l.focus == Some(PaneId(1))));
    tx.send(ClientMsg::Resize(ScreenSize::new(40, 5)))
        .await
        .expect("resize");
    until(
        &mut rx,
        |m| matches!(m, ServerMsg::Snapshot(s) if s.size == ScreenSize::new(40, 5)),
    )
    .await;

    let input = ClientMsg::Input {
        pane: PaneId(1),
        bytes: b"monarch-ok\r".to_vec(),
    };
    tx.send(input).await.expect("input");
    until(&mut rx, |m| shows(m, "monarch-ok")).await;

    tx.send(ClientMsg::Ping(7)).await.expect("ping");
    until(&mut rx, |m| *m == ServerMsg::Pong(7)).await;

    tx.send(ClientMsg::Input {
        pane: PaneId(1),
        bytes: vec![0x04],
    })
    .await
    .expect("eof");
    until(&mut rx, |m| *m == ServerMsg::PaneExited { pane: PaneId(1) }).await;
    timeout(WAIT, server)
        .await
        .expect("server stops")
        .expect("join")
        .expect("clean exit");
    assert!(!socket.exists(), "socket removed on exit");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_server_for_the_same_socket_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("dup.sock");
    let config = config(&socket, PaneSpec::shell_command("sleep 5"));
    let first = tokio::spawn(Server::serve(config.clone()));
    let _ = connect(&socket).await;
    let second = Server::serve(config).await;
    assert!(matches!(
        second,
        Err(monarch_server::ServerError::AlreadyRunning { .. })
    ));
    first.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_split_starts_a_second_pane_beside_the_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("split.sock");
    let server = tokio::spawn(Server::serve(config(
        &socket,
        PaneSpec::shell_command("cat"),
    )));
    let (mut rx, mut tx) = connect(&socket).await;
    tx.send(ClientMsg::Resize(ScreenSize::new(81, 10)))
        .await
        .expect("resize");
    tx.send(ClientMsg::Action(monarch_core::Action::Split(
        monarch_core::SplitAxis::Columns,
    )))
    .await
    .expect("split");
    let layout = until(
        &mut rx,
        |m| matches!(m, ServerMsg::Layout(l) if l.panes.len() == 2),
    )
    .await;
    let ServerMsg::Layout(layout) = layout else {
        unreachable!("matched a layout");
    };
    assert_eq!(layout.focus, Some(PaneId(2)), "the new pane has focus");
    assert_eq!(layout.panes[1].x, 41, "right of the divider");
    tx.send(ClientMsg::Input {
        pane: PaneId(2),
        bytes: b"echo split-ok\r".to_vec(),
    })
    .await
    .expect("input");
    until(&mut rx, |m| shows(m, "split-ok")).await;
    server.abort();
}

/// Opens a JSON API connection and returns the answer to one request line.
async fn api_call(socket: &Path, request: &str) -> String {
    let mut stream = UnixStream::connect(socket).await.expect("connect");
    let hello = serde_json::to_string(&Hello::json("test")).expect("json");
    stream
        .write_all(format!("{hello}\n{request}\n").as_bytes())
        .await
        .expect("send");
    let mut lines = tokio::io::BufReader::new(stream).lines();
    let ack = lines.next_line().await.expect("ack").expect("ack line");
    assert!(ack.contains("\"ok\":true"), "{ack}");
    lines
        .next_line()
        .await
        .expect("answer")
        .expect("answer line")
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_reports_reach_attached_clients() {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("api.sock");
    let server = tokio::spawn(Server::serve(config(
        &socket,
        PaneSpec::shell_command("cat"),
    )));
    let (mut rx, mut tx) = connect(&socket).await;
    until(&mut rx, |m| matches!(m, ServerMsg::Layout(_))).await;
    let report = r#"{"id":1,"method":"agent.report","params":{"pane":1,"agent":"claude","state":"blocked","activity":"Allow Bash?"}}"#;
    assert_eq!(api_call(&socket, report).await, r#"{"id":1,"result":{}}"#);
    let status = AgentStatus {
        state: AgentState::Blocked,
        activity: Some("Allow Bash?".into()),
        agent: Some(monarch_core::AgentId::new("claude")),
        subagents: Vec::new(),
        queued: Vec::new(),
    };
    until(&mut rx, |m| {
        matches!(m, ServerMsg::Agent { pane: PaneId(1), status: got, timing: Some(_) } if *got == status)
    })
    .await;
    let ask = ClientMsg::SendWhenReady {
        pane: PaneId(1),
        text: "why?".into(),
    };
    tx.send(ask).await.expect("queue");
    let queued = |m: &ServerMsg| match m {
        ServerMsg::Agent { status, .. } => Some(status.queued.clone()),
        _ => None,
    };
    until(&mut rx, |m| queued(m).is_some_and(|q| q == ["why?"])).await;
    let drop = ClientMsg::DropQueued {
        pane: PaneId(1),
        text: "why?".into(),
    };
    tx.send(drop).await.expect("drop");
    until(&mut rx, |m| queued(m).is_some_and(|q| q.is_empty())).await;
    let missing = r#"{"id":2,"method":"agent.report","params":{"pane":9,"agent":"claude"}}"#;
    assert!(api_call(&socket, missing).await.contains("-32001"));
    server.abort();
}
