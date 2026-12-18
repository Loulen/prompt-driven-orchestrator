use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::*;

/// Both ends of stream 1, joined as a link joins them: each frame of one
/// reaches the other, through a channel. The apps' ends, and both sides'
/// streams.
async fn joined() -> (
    DuplexStream,
    DuplexStream,
    Arc<PortStreams>,
    Arc<PortStreams>,
) {
    let (a_app, a_io) = tokio::io::duplex(1024);
    let (b_app, b_io) = tokio::io::duplex(1024);
    let (to_b, mut at_b) = mpsc::unbounded_channel::<PortFrame>();
    let (to_a, mut at_a) = mpsc::unbounded_channel::<PortFrame>();
    let (a, b) = (
        Arc::new(PortStreams::default()),
        Arc::new(PortStreams::default()),
    );
    a.attach(1, a_io, Arc::new(move |f| to_b.send(f).is_ok()))
        .start();
    b.attach(1, b_io, Arc::new(move |f| to_a.send(f).is_ok()))
        .start();
    let (a2, b2) = (a.clone(), b.clone());
    tokio::spawn(async move {
        while let Some(f) = at_b.recv().await {
            b2.receive(f);
        }
    });
    tokio::spawn(async move {
        while let Some(f) = at_a.recv().await {
            a2.receive(f);
        }
    });
    (a_app, b_app, a, b)
}

/// Until `streams` has no stream open, at most 5 s.
async fn until_empty(streams: &PortStreams) {
    for _ in 0..100 {
        if streams.len() == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{} stream(s) left open", streams.len());
}

#[tokio::test]
async fn several_mib_cross_whole_both_ways_and_both_ends_go_once_closed() {
    let (mut a, mut b, a_streams, b_streams) = joined().await;
    let sent: Vec<u8> = (0..5 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    let expected = sent.clone();
    let writer = tokio::spawn(async move {
        a.write_all(&sent).await.unwrap();
        a
    });
    let mut got = vec![0u8; expected.len()];
    tokio::time::timeout(Duration::from_secs(20), b.read_exact(&mut got))
        .await
        .unwrap()
        .unwrap();
    assert!(got == expected);
    b.write_all(b"back").await.unwrap();
    let mut a = writer.await.unwrap();
    let mut back = [0u8; 4];
    a.read_exact(&mut back).await.unwrap();
    assert_eq!(&back, b"back");

    // One side drops its connection: the other reads its end, and neither
    // keeps the stream.
    drop(a);
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), b.read_to_end(&mut rest))
        .await
        .expect("the far end ends too")
        .unwrap();
    until_empty(&a_streams).await;
    until_empty(&b_streams).await;
}

#[tokio::test]
async fn an_end_aborted_tells_the_far_one_which_ends_its_connection() {
    let (_a, mut b, a_streams, b_streams) = joined().await;
    a_streams.abort(1);
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), b.read_to_end(&mut rest))
        .await
        .expect("told, not left hanging")
        .unwrap();
    until_empty(&b_streams).await;
}

#[tokio::test]
async fn no_chunk_goes_out_without_a_credit_nor_before_the_start() {
    let (mut app, io) = tokio::io::duplex(PORT_CHUNK_BYTES * 16);
    let (tx, mut out) = mpsc::unbounded_channel::<PortFrame>();
    let streams = Arc::new(PortStreams::default());
    let pipe = streams.attach(9, io, Arc::new(move |f| tx.send(f).is_ok()));
    app.write_all(&vec![1u8; PORT_CHUNK_BYTES * 10])
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(out.try_recv().is_err(), "nothing before the start");
    pipe.start();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut chunks = 0;
    while let Ok(frame) = out.try_recv() {
        match frame {
            PortFrame::Data { bytes, .. } => {
                assert!(bytes.len() <= PORT_CHUNK_BYTES);
                chunks += 1;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(chunks, PORT_WINDOW, "the window, no more");
    for _ in 0..3 {
        // Acknowledgements of nothing more give nothing more.
        streams.receive(PortFrame::Ack { stream: 9 });
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut more = 0;
    while let Ok(PortFrame::Data { .. }) = out.try_recv() {
        more += 1;
    }
    assert_eq!(more, 3, "one credit, one chunk");
}

#[tokio::test]
async fn the_link_budget_bounds_every_stream_together() {
    let streams = Arc::new(PortStreams::default());
    let (tx, mut out) = mpsc::unbounded_channel::<PortFrame>();
    let mut apps = Vec::new();
    for stream in 0..(LINK_BUDGET / PORT_WINDOW + 2) as u64 {
        let (mut app, io) = tokio::io::duplex(PORT_CHUNK_BYTES * 8);
        let tx = tx.clone();
        streams
            .attach(stream, io, Arc::new(move |f| tx.send(f).is_ok()))
            .start();
        app.write_all(&vec![0u8; PORT_CHUNK_BYTES * 6])
            .await
            .unwrap();
        apps.push(app);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut chunks = 0;
    while let Ok(PortFrame::Data { .. }) = out.try_recv() {
        chunks += 1;
    }
    assert_eq!(chunks, LINK_BUDGET);
}

#[tokio::test]
async fn a_peer_past_its_credits_breaks_its_stream_and_is_told() {
    let (_app, io) = tokio::io::duplex(16);
    let (tx, mut out) = mpsc::unbounded_channel::<PortFrame>();
    let streams = Arc::new(PortStreams::default());
    streams.attach(3, io, Arc::new(move |f| tx.send(f).is_ok()));
    for _ in 0..(PORT_WINDOW + 8) {
        streams.receive(PortFrame::Data {
            stream: 3,
            bytes: vec![0; 64],
        });
    }
    assert_eq!(streams.len(), 0);
    let mut closed = false;
    while let Ok(frame) = out.try_recv() {
        closed |= matches!(frame, PortFrame::Close { stream: 3 });
    }
    assert!(closed, "the far end is told");
}
