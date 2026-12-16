//! Mocked byte streams only. Never probe Windows ports or load vendor libraries here.
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex},
    time::Duration,
};
use suite_engine::transport::{Device, Port, SerialParams, Transport};

#[derive(Default)]
struct State {
    rx: VecDeque<u8>,
    writes: Vec<Vec<u8>>,
    waits: Vec<Duration>,
    timeouts: Vec<u32>,
    closed: usize,
    configured: Option<SerialParams>,
    short_write: bool,
    fail_config: bool,
}
struct Mock(Arc<Mutex<State>>);
impl Drop for Mock {
    fn drop(&mut self) {
        self.0.lock().unwrap().closed += 1;
    }
}
impl Device for Mock {
    fn configure(&mut self, p: SerialParams) -> io::Result<()> {
        let mut s = self.0.lock().unwrap();
        if s.fail_config {
            return Err(io::Error::other("configuration failed"));
        }
        s.configured = Some(p);
        Ok(())
    }
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut s = self.0.lock().unwrap();
        s.writes.push(bytes.to_vec());
        Ok(if s.short_write { 0 } else { bytes.len() })
    }
    fn read(&mut self, buf: &mut [u8], timeout: u32) -> io::Result<usize> {
        let mut s = self.0.lock().unwrap();
        s.timeouts.push(timeout);
        let n = buf.len().min(s.rx.len()).min(2);
        for b in &mut buf[..n] {
            *b = s.rx.pop_front().unwrap();
        }
        Ok(n)
    }
    fn wait(&mut self, time: Duration) {
        self.0.lock().unwrap().waits.push(time);
    }
    fn flush_input(&mut self) -> io::Result<()> {
        self.0.lock().unwrap().rx.clear();
        Ok(())
    }
}
fn mock(bytes: &[u8], echo: bool) -> (Transport, Arc<Mutex<State>>) {
    let state = Arc::new(Mutex::new(State {
        rx: bytes.iter().copied().collect(),
        ..Default::default()
    }));
    let port = Transport::from_device(Mock(state.clone()), SerialParams::DS2, echo).unwrap();
    (port, state)
}

#[test]
fn explicit_names_select_only_the_requested_backend() {
    assert_eq!("com12".parse(), Ok(Port::Com(12)));
    assert_eq!("ftdi:0".parse(), Ok(Port::Ftdi(0)));
    for port in [
        "",
        "COM0",
        "COM-1",
        "COM1/file",
        "FTDI:",
        "FTDI:+1",
        "device.bin",
        r"\\.\COM4",
    ] {
        assert!(port.parse::<Port>().is_err(), "{port}");
    }
}

#[test]
fn only_complete_matching_echo_is_consumed() {
    let (mut t, state) = mock(b"abcdxyz", true);
    t.write(b"abcd").unwrap();
    assert_eq!(t.read(3, 600).unwrap(), b"xyz");
    let s = state.lock().unwrap();
    assert_eq!(s.waits, [Duration::from_millis(5)]);
    assert_eq!(s.timeouts, [5, 5, 600, 600]);
    assert_eq!(s.configured, Some(SerialParams::DS2));
    assert_eq!(s.writes, [b"abcd"]);
    drop(s);
    for reply in [b"abXyz".as_slice(), b"ab", b""] {
        let (mut t, _) = mock(reply, true);
        t.write(b"abcd").unwrap();
        assert_eq!(t.read(reply.len(), 600).unwrap(), reply);
    }
}

#[test]
fn buffering_timeout_and_close_preserve_boundaries() {
    let (mut t, s) = mock(b"response", true);
    t.write(b"ping").unwrap();
    assert_eq!(t.read(2, 900).unwrap(), b"re");
    t.flush_input().unwrap();
    assert_eq!(t.read(1, 700).unwrap_err().kind(), io::ErrorKind::TimedOut);
    t.close();
    t.close();
    assert!(!t.is_open());
    assert!(t.write(b"x").is_err());
    assert_eq!(s.lock().unwrap().closed, 1);
}

#[test]
fn cancellation_short_write_and_setup_failure_release_resources() {
    let (mut t, s) = mock(b"echo", false);
    t.write(b"echo").unwrap();
    assert_eq!(t.read(4, 777).unwrap(), b"echo");
    assert!(s.lock().unwrap().waits.is_empty());
    s.lock().unwrap().short_write = true;
    assert_eq!(t.write(b"x").unwrap_err().kind(), io::ErrorKind::WriteZero);
    let cancel = t.cancellation();
    cancel.cancel();
    assert_eq!(
        t.read(1, 777).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(t.write(b"again").is_err());
    drop(t);
    assert_eq!(s.lock().unwrap().closed, 1);
    s.lock().unwrap().fail_config = true;
    assert!(Transport::from_device(Mock(s.clone()), SerialParams::DS2, true).is_err());
    assert_eq!(s.lock().unwrap().closed, 2);
}
