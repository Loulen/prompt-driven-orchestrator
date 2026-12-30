//! The link to the fake Runner end, and the provider that opens it.

use std::sync::Arc;

use pdo_extension_api::{
    Assignment, AssignmentRequest, FrameLink, FrameSink, LinkDown, RunnerFrame, RunnerId,
    RunnerProvider,
};

use super::fake::FakeEnd;
use crate::domain::contract::wire::from_frame;
use crate::domain::contract::{
    FromRunner, RunnerEvent, RunnerRequest, Sequenced, SessionOp, ToRunner,
};

pub(super) struct FakeLink(Arc<FakeEnd>);

impl FrameLink for FakeLink {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        if *self.0.drops.lock().unwrap() {
            return Ok(());
        }
        self.0.stamps.lock().unwrap().push(frame.protocol);
        let limit = *self.0.frame_limit.lock().unwrap();
        if let Some(limit) = limit {
            let len = serde_json::to_vec(&frame).unwrap().len() as u64;
            if len > limit {
                // The frame is lost and the whole link goes down with it.
                *self.0.broken.lock().unwrap() += 1;
                self.0
                    .close_link_because(&format!("Message too long: {len} > {limit}"));
                return Ok(());
            }
        }
        match from_frame::<ToRunner>(frame) {
            Ok(ToRunner::Request { id, request }) => {
                let on_request = self.0.on_request.lock().unwrap().clone();
                if let Some(on_request) = on_request {
                    on_request(&request);
                }
                if matches!(*request, RunnerRequest::Hello(_)) {
                    let probed = self.0.declares_on_hello.lock().unwrap().take();
                    if let Some(harnesses) = probed {
                        self.0.send_from_runner(FromRunner::Event(Sequenced {
                            seq: 1,
                            event: RunnerEvent::HarnessVersions { harnesses },
                        }));
                    }
                }
                if let RunnerRequest::Session {
                    op: SessionOp::Kill | SessionOp::ReapNode { .. },
                    ..
                } = &*request
                {
                    let first = self.0.before_stop_reply.lock().unwrap().take();
                    if let Some(message) = first {
                        self.0.send_from_runner(message);
                    }
                }
                let reply = self.0.answer(&request);
                self.0.requests.lock().unwrap().push(*request);
                self.0.send_from_runner(FromRunner::Reply { id, reply });
            }
            Ok(other) => self.0.others.lock().unwrap().push(other),
            Err(e) => panic!("{e}"),
        }
        Ok(())
    }
}

pub(super) struct FakeProvider(pub(super) Arc<FakeEnd>);

impl RunnerProvider for FakeProvider {
    fn assign(&self, _request: &AssignmentRequest) -> Assignment {
        if *self.0.panics.lock().unwrap() {
            panic!("the provider panics");
        }
        if let Some(answer) = self.0.answer.lock().unwrap().clone() {
            return answer;
        }
        match self.0.assign_to.lock().unwrap().clone() {
            Some(id) => Assignment::Runner(RunnerId::new(id)),
            None => Assignment::Embedded,
        }
    }

    fn open_link(
        &self,
        _runner: &RunnerId,
        inbound: Arc<dyn FrameSink>,
    ) -> Result<Box<dyn FrameLink>, String> {
        if !*self.0.reachable.lock().unwrap() {
            return Err("unreachable".into());
        }
        *self.0.inbound.lock().unwrap() = Some(inbound);
        if *self.0.through_tokio.lock().unwrap() {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RunnerFrame>();
            let writer = FakeLink(self.0.clone());
            tokio::runtime::Handle::current().spawn(async move {
                while let Some(frame) = rx.recv().await {
                    let _ = writer.send(frame);
                }
            });
            return Ok(Box::new(TokioLink(tx)));
        }
        Ok(Box::new(FakeLink(self.0.clone())))
    }

    fn forget(&self, run_id: &str) {
        self.0.forgotten.lock().unwrap().push(run_id.to_string());
    }

    fn runner_drain_lifted(&self, runner: &RunnerId) {
        self.0.lifted.lock().unwrap().push(runner.clone());
    }
}

/// A link whose `send` only wakes the task that writes.
pub(super) struct TokioLink(tokio::sync::mpsc::UnboundedSender<RunnerFrame>);

impl FrameLink for TokioLink {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        self.0.send(frame).map_err(|e| LinkDown(e.to_string()))
    }
}
