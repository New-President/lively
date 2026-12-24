use lively_ipc::{commands, desktop, display, settings, update};
use prost::Message;
use std::{pin::Pin, sync::mpsc::Sender};
use tokio::sync::{mpsc, oneshot};
use tonic::{Request, Response, Status};
pub type Stream<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;
pub struct Call {
    pub method: &'static str,
    pub payload: Vec<u8>,
    pub reply: oneshot::Sender<Result<Vec<u8>, Status>>,
    pub events: Option<mpsc::Sender<Result<Vec<u8>, Status>>>,
}
#[derive(Clone)]
pub struct Bridge {
    pub sender: Sender<Call>,
    pub thread: u32,
}

/// Wake the existing core loop when a client cancels, even if the core is idle.
struct Subscription {
    receiver: Option<mpsc::Receiver<Result<Vec<u8>, Status>>>,
    bridge: Option<Bridge>,
}
impl tokio_stream::Stream for Subscription {
    type Item = Result<Vec<u8>, Status>;

    fn poll_next(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.get_mut().receiver.as_mut().unwrap().poll_recv(cx)
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        // Close before waking the core so it can release this subscription's sender.
        drop(self.receiver.take());
        let Some(bridge) = self.bridge.take() else {
            return;
        };
        let (reply, _) = oneshot::channel();
        let _ = bridge.dispatch(Call {
            method: "__rpc.prune_subscribers",
            payload: vec![],
            reply,
            events: None,
        });
    }
}
impl Bridge {
    pub fn player_event(&self, event: serde_json::Value) {
        // A player has come or gone, or its wallpaper is there (2). Pages report other things
        // every second.
        if event.pointer("/msg/Type").is_none_or(|kind| kind == 2) {
            crate::memory::used();
        }
        let (reply, _) = oneshot::channel();
        if let Ok(payload) = serde_json::to_vec(&event) {
            let _ = self.dispatch(Call {
                method: "__player.event",
                payload,
                reply,
                events: None,
            });
        }
    }
    fn dispatch(&self, call: Call) -> Result<(), Status> {
        self.sender
            .send(call)
            .map_err(|_| Status::unavailable("core stopped"))?;
        // SAFETY: this is a live thread id with an initialized message queue; no pointers cross threads.
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                self.thread,
                windows::Win32::UI::WindowsAndMessaging::WM_APP,
                Default::default(),
                Default::default(),
            )
        }
        .map_err(|e| Status::unavailable(e.to_string()))
    }
    async fn call<A: Message, B: Message + Default>(
        &self,
        method: &'static str,
        payload: A,
    ) -> Result<Response<B>, Status> {
        crate::memory::used();
        let (reply, result) = oneshot::channel();
        self.dispatch(Call {
            method,
            payload: payload.encode_to_vec(),
            reply,
            events: None,
        })?;
        let bytes = result
            .await
            .map_err(|_| Status::unavailable("core stopped"))??;
        Ok(Response::new(
            B::decode(bytes.as_slice()).map_err(|e| Status::internal(e.to_string()))?,
        ))
    }
    async fn subscribe<A: Message, B: Message + Default + Send + 'static>(
        &self,
        method: &'static str,
        payload: A,
    ) -> Result<Response<Stream<B>>, Status> {
        use tokio_stream::StreamExt;
        let (reply, result) = oneshot::channel();
        let (events, receiver) = mpsc::channel(32);
        let receiver = Subscription {
            receiver: Some(receiver),
            // Finite wallpaper enumerations are not registered as subscribers.
            bridge: (method != "desktop.get_wallpapers").then(|| self.clone()),
        };
        self.dispatch(Call {
            method,
            payload: payload.encode_to_vec(),
            reply,
            events: Some(events),
        })?;
        result
            .await
            .map_err(|_| Status::unavailable("core stopped"))??;
        Ok(Response::new(Box::pin(receiver.map(|event| {
            event.and_then(|v| B::decode(v.as_slice()).map_err(|e| Status::internal(e.to_string())))
        }))))
    }
}
#[path = "rpc_generated.rs"]
mod generated;
