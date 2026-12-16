use super::*;
use crate::transport::Device;
use std::io;

const XML: &str = r#"<logger><protocol id="DS2">
<ecuparam id="RPM"><ecu id="OLD"><address>F099</address></ecu>
<ecu id="OTHER, DEMO001"><address>F000</address></ecu></ecuparam>
</protocol></logger>"#;
const JSON: &str = r#"{"12040016":"120ba044454d4f3030318b","12070601f000e2":"1205a050e7"}"#;

fn prepare(xml: &str) -> (Replay, Arc<Config>) {
    let logger = Replay::demo(PathBuf::new()).unwrap();
    let mut state = logger.state.lock().unwrap();
    state
        .update(Action::OpenLive {
            port: "SIM".into(),
            xml: xml.into(),
            simulation: Some(JSON.into()),
        })
        .unwrap();
    let Source::Live(live) = &state.source else {
        panic!()
    };
    let config = live.config.clone();
    drop(state);
    (logger, config)
}

#[test]
fn unsupported_protocol_never_opens_an_adapter_and_missing_driver_is_visible() {
    let (mut logger, config) = prepare(&XML.replace("DS2", "CAN"));
    logger
        .spawn_live(config, |_| panic!("no DS2 protocol"))
        .unwrap();
    logger.worker.take().unwrap().1.join().unwrap();
    let v = logger.update(Action::Status).unwrap();
    assert!(!v.connected && !v.connecting && v.error.contains("DS2"));
    let (mut logger, config) = prepare(XML);
    logger
        .spawn_live(config, |_| Err("D2XX driver unavailable".into()))
        .unwrap();
    logger.worker.take().unwrap().1.join().unwrap();
    let v = logger.update(Action::Status).unwrap();
    assert!(!v.connected && !v.connecting && v.error.contains("D2XX driver unavailable"));
    assert_eq!(v.count, 0);
}

struct Delayed {
    replies: Responses,
    hold_next: bool,
    waiting: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
    dropped: mpsc::Sender<()>,
}

impl Device for Delayed {
    fn configure(&mut self, p: SerialParams) -> io::Result<()> {
        assert_eq!(p, SerialParams::DS2);
        Ok(())
    }
    fn flush_input(&mut self) -> io::Result<()> {
        self.replies.flush_input()
    }
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        assert!(matches!(bytes[2], 0 | 6));
        self.hold_next = bytes[2] == 6;
        self.replies.write(bytes)
    }
    fn read(&mut self, buf: &mut [u8], timeout: u32) -> io::Result<usize> {
        if self.hold_next {
            self.hold_next = false;
            self.waiting.send(()).unwrap();
            self.release.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        self.replies.read(buf, timeout)
    }
}

impl Drop for Delayed {
    fn drop(&mut self) {
        let _ = self.dropped.send(());
    }
}

#[test]
fn delayed_reply_cannot_enter_a_reconnected_session() {
    let (mut logger, config) = prepare(XML);
    let (waiting, blocked) = mpsc::channel();
    let (resume, release) = mpsc::channel();
    let (dropped, closed) = mpsc::channel();
    let device = Delayed {
        replies: Responses::parse(JSON).unwrap(),
        hold_next: false,
        waiting,
        release,
        dropped,
    };
    logger
        .spawn_live(config, move |_| {
            Transport::from_device(device, SerialParams::DS2, false).map_err(|e| e.to_string())
        })
        .unwrap();
    blocked.recv_timeout(Duration::from_secs(2)).unwrap();
    let v = logger.update(Action::Status).unwrap();
    assert!(v.connected && v.playing && v.samples.is_empty());
    let token = logger.live_cancel.as_ref().unwrap().clone();
    let unblock = thread::spawn(move || {
        while token.check().is_ok() {
            thread::yield_now();
        }
        resume.send(()).unwrap();
    });
    logger.disconnect().unwrap();
    unblock.join().unwrap();
    closed
        .try_recv()
        .expect("disconnect must release the old device");
    assert_eq!(logger.update(Action::Status).unwrap().count, 0);
    let start = logger.update(Action::Connect).unwrap();
    assert!(start.connecting && start.samples.is_empty());
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let v = logger.update(Action::Status).unwrap();
        if v.count > 0 {
            assert_eq!(v.samples[0].values["RPM"], 80.);
            assert_eq!(v.samples[0].timestamp_ms, 0.);
            break;
        }
        assert!(Instant::now() < deadline, "{}", v.error);
        thread::sleep(Duration::from_millis(5));
    }
}
