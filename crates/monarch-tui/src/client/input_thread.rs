//! Raw terminal input → server, on its own std thread (G1).
//!
//! Bytes go host probe → prefix parser → mouse extractor → per-pane filter
//! (keys) or mouse router (reports) → socket, never through the render
//! loop, so typing latency does not depend on drawing.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use monarch_core::Key;
use monarch_proto::ClientMsg;

mod mouse_log;
mod route_mouse;

use mouse_log::MouseLog;
use route_mouse::{focus_click, route_mouse};

use super::{ClientEvent, DividerGrab, InputKeys, MouseRouter, ServerLink, SharedFocus, TtyFeed};
use crate::{HostInput, HostInputFilter, HostProbe, InputEvent, MouseExtractor, PrefixParser};

/// How long to wait for the host to answer the startup probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(500);
/// How long keys typed before the first layout wait for a focused pane.
const FOCUS_TIMEOUT: Duration = Duration::from_secs(2);

/// What the input thread owns.
pub struct InputParams {
    /// Where pane input goes.
    pub link: ServerLink,
    /// The prefix and the keys handled before the main loop sees them.
    pub keys: InputKeys,
    /// Replacement keys after a config reload, applied before the next
    /// read is parsed.
    pub rekey: Receiver<InputKeys>,
    /// Which pane has focus and its modes.
    pub focus: Arc<SharedFocus>,
    /// Commands, probe results and end of input go to the main loop.
    pub events: Sender<ClientEvent>,
    /// Set when the attach ends: the thread lets go of the terminal so
    /// the next attach's thread reads it.
    pub stop: Arc<AtomicBool>,
}

/// Scrolls to live output: more than any scrollback holds.
const TO_BOTTOM: i32 = -i32::MAX;

/// Per-stream state between the prefix parser and the socket.
#[derive(Default)]
struct Pipeline {
    mice: MouseExtractor,
    filter: HostInputFilter,
    router: MouseRouter,
    pieces: Vec<HostInput>,
    /// A click focused another pane; its drags and release go nowhere.
    focusing: bool,
    /// A press took hold of a divider; drags move it, the release lets go.
    divider: Option<DividerGrab>,
    /// Keys that open a pop-up.
    overlay_keys: Vec<Key>,
    /// The opt-in routing trace.
    log: MouseLog,
}

/// Spawns the input thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct InputThread;

impl InputThread {
    /// Starts reading the terminal.
    pub fn spawn(params: InputParams) {
        let _ = thread::Builder::new()
            .name("monarch-input".into())
            .spawn(move || run(&params, TtyFeed::stdin(Arc::clone(&params.stop))));
    }
}

fn run(p: &InputParams, mut stdin: impl Read) {
    let mut buf = [0u8; 4096];
    let mut probe = HostProbe::new();
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut parser = p.keys.parser();
    let mut pipeline = Pipeline {
        overlay_keys: p.keys.overlay_keys.clone(),
        log: MouseLog::from_env(),
        ..Pipeline::default()
    };
    let (mut input, mut events) = (Vec::new(), Vec::new());
    let mut pending = false;
    while let Ok(n @ 1..) = stdin.read(&mut buf) {
        pipeline.log.raw(&buf[..n]);
        rekey(p, &mut parser, &mut pipeline);
        input.clear();
        let probing = !probe.is_done();
        if probe.feed(&buf[..n], &mut input) && probing {
            let _ = p.events.send(ClientEvent::Host(probe.info()));
        } else if !probe.is_done() && Instant::now() > deadline {
            probe.abandon(&mut input);
        }
        if p.focus.overlay() {
            overlay_input(p, &mut pipeline, &input);
            continue;
        }
        parser.feed(&input, &mut events);
        for event in events.drain(..) {
            dispatch(p, &mut pipeline, event);
        }
        if parser.awaiting_command() != pending {
            pending = parser.awaiting_command();
            let _ = p.events.send(ClientEvent::Prefix(pending));
        }
    }
    let _ = p.events.send(ClientEvent::InputClosed);
}

/// Input while a pop-up has the keys: all of it goes to the main loop,
/// except that over a pop-up pinned to its pane (the file viewer) the
/// mouse still focuses another pane.
fn overlay_input(p: &InputParams, pipe: &mut Pipeline, input: &[u8]) {
    if input.is_empty() {
        return;
    }
    if p.focus.pinned().is_none() {
        pipe.log.overlay(input.len());
        let _ = p.events.send(ClientEvent::OverlayInput(input.to_vec()));
        return;
    }
    pipe.mice.split(input, &mut pipe.pieces);
    for piece in std::mem::take(&mut pipe.pieces) {
        match piece {
            HostInput::Keys(keys) => {
                pipe.log.overlay(keys.len());
                let _ = p.events.send(ClientEvent::OverlayInput(keys));
            }
            HostInput::Mouse(event) => focus_click(p, pipe, &event),
        }
    }
}

/// Applies the latest reloaded keys, if any.
fn rekey(p: &InputParams, parser: &mut PrefixParser, pipeline: &mut Pipeline) {
    if let Some(keys) = p.rekey.try_iter().last() {
        *parser = keys.parser();
        pipeline.overlay_keys = keys.overlay_keys;
    }
}

fn dispatch(p: &InputParams, pipe: &mut Pipeline, event: InputEvent) {
    match event {
        InputEvent::Forward(raw) if p.focus.overlay() => {
            pipe.log.overlay(raw.len());
            let _ = p.events.send(ClientEvent::OverlayInput(raw));
        }
        InputEvent::Forward(raw) => {
            pipe.mice.split(&raw, &mut pipe.pieces);
            for piece in std::mem::take(&mut pipe.pieces) {
                match piece {
                    HostInput::Keys(keys) => {
                        pipe.log.keys(&keys);
                        send_keys(p, &mut pipe.filter, &keys);
                    }
                    HostInput::Mouse(event) => route_mouse(p, pipe, &event),
                }
            }
        }
        InputEvent::Command(key) => {
            if pipe.overlay_keys.contains(&key) {
                p.focus.pin_overlay(None);
                p.focus.set_overlay(true);
            }
            let _ = p.events.send(ClientEvent::Command(key));
        }
    }
}

/// Keys go to the focused pane; typing while scrolled back returns to live
/// output first, as in a bare terminal.
fn send_keys(p: &InputParams, filter: &mut HostInputFilter, raw: &[u8]) {
    let Some(pane) = p.focus.wait_pane(FOCUS_TIMEOUT) else {
        return;
    };
    let mut bytes = Vec::with_capacity(raw.len());
    filter.filter(raw, p.focus.modes(), &mut bytes);
    if bytes.is_empty() {
        return;
    }
    if p.focus.scrolled() {
        p.focus.clear_scrolled();
        let _ = p.link.send(&ClientMsg::Scroll {
            pane,
            lines: TO_BOTTOM,
        });
    }
    let _ = p.link.send(&ClientMsg::Input { pane, bytes });
    let _ = p.events.send(ClientEvent::Typed);
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;

    use bytes::BytesMut;
    use monarch_core::{PaneId, Rect};
    use monarch_proto::{FrameCodec, ModeFlags, ServerMsg};

    use super::*;
    use crate::client::FocusView;

    /// Parameters with prefix Ctrl-b and `:` opening a pop-up.
    fn params(
        ours: UnixStream,
        focus: Arc<SharedFocus>,
        events: Sender<ClientEvent>,
    ) -> InputParams {
        let (_tx, rekey) = mpsc::channel();
        InputParams {
            link: ServerLink::from_stream(ours),
            keys: InputKeys {
                prefix: 0x02,
                overlay_keys: vec![Key::Char(':')],
                ..InputKeys::default()
            },
            rekey,
            focus,
            events,
            stop: Arc::default(),
        }
    }

    /// Runs the thread over `input` and returns everything it sent.
    fn sent(focus: FocusView, input: &[u8]) -> Vec<ClientMsg> {
        sent_with_panes(focus, &[], input)
    }

    /// Like [`sent`], with other panes laid out beside the focused one.
    fn sent_with_panes(focus: FocusView, panes: &[(PaneId, Rect)], input: &[u8]) -> Vec<ClientMsg> {
        let shared = SharedFocus::default();
        shared.set(&focus);
        shared.set_panes(panes.to_vec());
        sent_on(shared, input)
    }

    /// Runs the thread over `input` with `shared` as published by the main
    /// loop, and returns everything it sent.
    fn sent_on(shared: SharedFocus, input: &[u8]) -> Vec<ClientMsg> {
        let (ours, mut theirs) = UnixStream::pair().expect("pair");
        let (events, _rx) = mpsc::channel();
        let params = params(ours, Arc::new(shared), events);
        run(&params, input);
        drop(params);
        let mut wire = Vec::new();
        theirs.read_to_end(&mut wire).expect("read");
        let codec = FrameCodec::<ClientMsg, ServerMsg>::default();
        let mut buf = BytesMut::from(&wire[..]);
        std::iter::from_fn(|| codec.decode_from(&mut buf).expect("frame")).collect()
    }

    #[test]
    fn wheel_scrolls_and_typing_returns_to_live_output() {
        let pane = PaneId(1);
        let focus = FocusView {
            pane: Some(pane),
            cols: 80,
            rows: 23,
            scrolled: true,
            ..FocusView::default()
        };
        let msgs = sent(focus, b"\x1b[?62;22c\x1b[<64;5;5Mx");
        assert_eq!(
            msgs,
            [
                ClientMsg::Scroll { pane, lines: 3 },
                ClientMsg::Scroll {
                    pane,
                    lines: TO_BOTTOM
                },
                ClientMsg::Input {
                    pane,
                    bytes: b"x".to_vec()
                },
            ]
        );
    }

    #[test]
    fn a_click_on_another_pane_focuses_it_and_nothing_else() {
        let focus = FocusView {
            pane: Some(PaneId(1)),
            cols: 10,
            rows: 5,
            modes: ModeFlags::MOUSE_CLICK | ModeFlags::SGR_MOUSE,
            ..FocusView::default()
        };
        let panes = [
            (PaneId(1), Rect::new(0, 0, 10, 5)),
            (PaneId(2), Rect::new(11, 0, 10, 5)),
        ];
        let click = b"\x1b[?62;22c\x1b[<0;13;2M\x1b[<32;3;2M\x1b[<0;3;2m\x1b[<0;2;2M";
        let msgs = sent_with_panes(focus, &panes, click);
        assert_eq!(msgs[0], ClientMsg::Focus(PaneId(2)));
        assert_eq!(
            msgs.len(),
            2,
            "the drag and release are swallowed: {msgs:?}"
        );
        assert!(
            matches!(
                &msgs[1],
                ClientMsg::Input {
                    pane: PaneId(1),
                    ..
                }
            ),
            "the next click goes to the focused pane as usual"
        );
    }

    #[test]
    fn the_wheel_scrolls_the_pane_under_it_without_moving_the_focus() {
        let left = FocusView {
            pane: Some(PaneId(1)),
            cols: 10,
            rows: 5,
            ..FocusView::default()
        };
        let right = |modes| FocusView {
            pane: Some(PaneId(2)),
            x: 11,
            modes,
            ..left
        };
        let wheel = |views: Vec<FocusView>| {
            let shared = SharedFocus::default();
            shared.set(&left);
            shared.set_views(views);
            // Wheel up over the right pane at its cell (2, 1), then over a divider.
            sent_on(shared, b"\x1b[?62;22c\x1b[<64;14;2M\x1b[<64;11;2M")
        };
        let plain = right(ModeFlags::empty());
        assert_eq!(
            wheel(vec![left, plain]),
            [ClientMsg::Scroll {
                pane: PaneId(2),
                lines: 3
            }],
            "history scrolls there; the divider takes nothing"
        );
        let tracking = right(ModeFlags::MOUSE_CLICK | ModeFlags::SGR_MOUSE);
        assert_eq!(
            wheel(vec![left, tracking]),
            [ClientMsg::Input {
                pane: PaneId(2),
                bytes: b"\x1b[<64;3;2M".to_vec()
            }],
            "a tracking pane gets the report in its own coordinates"
        );
        assert_eq!(wheel(vec![left]), [], "no views published yet");
    }

    #[test]
    fn a_press_on_a_divider_drags_it_and_nothing_reaches_the_pane() {
        let focus = FocusView {
            pane: Some(PaneId(1)),
            cols: 10,
            rows: 5,
            modes: ModeFlags::MOUSE_CLICK | ModeFlags::SGR_MOUSE,
            ..FocusView::default()
        };
        let panes = [
            (PaneId(1), Rect::new(0, 0, 10, 5)),
            (PaneId(2), Rect::new(11, 0, 10, 5)),
        ];
        // Press on the divider (column 11, 1-based), drag to 15 and 17, release.
        let drag =
            b"\x1b[?62;22c\x1b[<0;11;3M\x1b[<32;15;3M\x1b[<32;17;4M\x1b[<0;17;4m\x1b[<0;2;2M";
        let msgs = sent_with_panes(focus, &panes, drag);
        let moved = |to| ClientMsg::DragDivider {
            pane: PaneId(1),
            dir: monarch_core::Direction::Right,
            to,
        };
        assert_eq!(msgs[0], moved(14), "host column 15 is cell 14");
        assert_eq!(msgs[1], moved(16));
        assert_eq!(msgs.len(), 3, "press and release send nothing: {msgs:?}");
        assert!(
            matches!(
                &msgs[2],
                ClientMsg::Input {
                    pane: PaneId(1),
                    ..
                }
            ),
            "the next click reaches the pane again"
        );
    }

    #[test]
    fn mouse_reports_never_reach_a_pane_that_did_not_ask() {
        let focus = FocusView {
            pane: Some(PaneId(1)),
            cols: 80,
            rows: 23,
            ..FocusView::default()
        };
        let msgs = sent(focus, b"\x1b[?62;22ca\x1b[<0;5;5M\x1b[<0;5;5mb");
        let typed: Vec<u8> = msgs
            .iter()
            .flat_map(|m| match m {
                ClientMsg::Input { bytes, .. } => bytes.clone(),
                _ => Vec::new(),
            })
            .collect();
        assert_eq!(typed, b"ab");
    }

    #[test]
    fn probe_reply_keys_and_commands_are_routed() {
        let (ours, mut theirs) = UnixStream::pair().expect("pair");
        let (events, rx) = mpsc::channel();
        let focus = Arc::new(SharedFocus::default());
        focus.set(&FocusView {
            pane: Some(PaneId(1)),
            ..FocusView::default()
        });
        let params = params(ours, focus, events);
        run(&params, &b"\x1b[?62;22chi\x02d"[..]);
        drop(params);

        assert!(matches!(rx.recv(), Ok(ClientEvent::Host(_))));
        assert_eq!(rx.recv().ok(), Some(ClientEvent::Typed), "after `hi`");
        assert_eq!(
            rx.recv().ok(),
            Some(ClientEvent::Command(monarch_core::Key::Char('d')))
        );
        assert_eq!(rx.recv().ok(), Some(ClientEvent::InputClosed));
        let mut wire = Vec::new();
        theirs.read_to_end(&mut wire).expect("read");
        let codec = FrameCodec::<ClientMsg, ServerMsg>::default();
        let msg = codec
            .decode_from(&mut BytesMut::from(&wire[..]))
            .expect("frame");
        assert_eq!(
            msg,
            Some(ClientMsg::Input {
                pane: PaneId(1),
                bytes: b"hi".to_vec()
            })
        );
    }

    #[test]
    fn keys_after_a_pop_up_key_go_to_the_main_loop() {
        let (ours, mut theirs) = UnixStream::pair().expect("pair");
        let (events, rx) = mpsc::channel();
        let focus = Arc::new(SharedFocus::default());
        focus.set(&FocusView {
            pane: Some(PaneId(1)),
            ..FocusView::default()
        });
        let params = params(ours, Arc::clone(&focus), events);
        run(&params, &b"\x1b[?62;22c\x02:spl"[..]);
        drop(params);
        let got: Vec<ClientEvent> = rx.try_iter().skip(1).collect();
        assert_eq!(
            got[..2],
            [
                ClientEvent::Command(Key::Char(':')),
                ClientEvent::OverlayInput(b"spl".to_vec())
            ]
        );
        assert!(focus.overlay());
        let mut wire = Vec::new();
        theirs.read_to_end(&mut wire).expect("read");
        assert!(wire.is_empty(), "nothing reached the pane");
    }

    #[test]
    fn reloaded_keys_apply_to_the_next_read() {
        let (ours, _theirs) = UnixStream::pair().expect("pair");
        let (events, rx) = mpsc::channel();
        let (tx, rekey) = mpsc::channel();
        let p = InputParams {
            rekey,
            ..params(ours, Arc::new(SharedFocus::default()), events)
        };
        tx.send(InputKeys {
            prefix: 0x01,
            ..InputKeys::default()
        })
        .expect("send");
        run(&p, &b"\x1b[?62;22c\x01d"[..]);
        let got: Vec<ClientEvent> = rx.try_iter().collect();
        assert!(
            got.contains(&ClientEvent::Command(Key::Char('d'))),
            "{got:?}"
        );
    }

    #[test]
    fn input_without_a_focused_pane_is_dropped() {
        let (ours, mut theirs) = UnixStream::pair().expect("pair");
        let (events, rx) = mpsc::channel();
        let focus = Arc::new(SharedFocus::default());
        let params = params(ours, focus, events);
        run(&params, &b"\x1b[?62;22cx"[..]);
        drop(params);
        assert!(matches!(rx.recv(), Ok(ClientEvent::Host(_))));
        assert_eq!(rx.recv().ok(), Some(ClientEvent::InputClosed));
        let mut wire = Vec::new();
        theirs.read_to_end(&mut wire).expect("read");
        assert!(wire.is_empty());
    }
}
