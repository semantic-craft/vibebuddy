use super::{poll_fds, PollInterest};
use std::net::{TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::time::Duration;

/// Each listener has one consumer. Bound missing-client failures, then let
/// blocking stream reads and writes synchronize the protocol exchange.
pub fn accept(listener: &TcpListener) -> TcpStream {
    let incoming = PollInterest {
        fd: listener.as_raw_fd(),
        read: true,
        write: false,
    };
    assert!(
        poll_fds(&[incoming], 3000).unwrap()[0].readable,
        "no loopback client"
    );
    let (stream, _) = listener.accept().unwrap();
    let limit = Some(Duration::from_secs(3));
    stream.set_read_timeout(limit).unwrap();
    stream.set_write_timeout(limit).unwrap();
    stream
}
