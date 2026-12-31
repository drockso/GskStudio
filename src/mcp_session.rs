use super::*;
use iced::futures::{
    StreamExt,
    executor::block_on,
    stream::{self, SelectAll},
};
use iced_runtime::{Action as Effect, task::into_stream};
use std::sync::atomic::AtomicU64;

// Low bit is permission. Every policy change invalidates all older plans,
// even when the operator switches off and back on between two requests.
pub(super) struct Session {
    pub tx: mpsc::UnboundedSender<Arc<Call>>,
    policy: Arc<AtomicU64>,
    data_policy: Arc<AtomicU64>,
    plc_policy: Arc<AtomicU64>,
    closed: Arc<AtomicBool>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        self.tx.close_channel();
    }
}
impl Session {
    pub fn allow(&self, allowed: bool) {
        let old = self.policy.load(Ordering::SeqCst);
        self.policy.store(
            (old & !1).wrapping_add(2) | u64::from(allowed),
            Ordering::SeqCst,
        );
    }
    pub fn allow_data(&self, allowed: bool) {
        let old = self.data_policy.load(Ordering::SeqCst);
        self.data_policy.store(
            (old & !1).wrapping_add(2) | u64::from(allowed),
            Ordering::SeqCst,
        );
    }
    pub fn allow_plc(&self, allowed: bool) {
        let old = self.plc_policy.load(Ordering::SeqCst);
        self.plc_policy.store(
            (old & !1).wrapping_add(2) | u64::from(allowed),
            Ordering::SeqCst,
        );
    }
    pub fn spawn(gui: &Studio) -> std::io::Result<Self> {
        let lib = gui.lib.clone();
        let language = Language::active();
        let panels = gui.panels;
        let external = gui.external.clone();
        let port = gui.mcp.port.clone();
        let policy = Arc::new(AtomicU64::new(u64::from(lib.mcp_cnc_write)));
        let data_policy = Arc::new(AtomicU64::new(u64::from(lib.mcp_data_write)));
        let plc_policy = Arc::new(AtomicU64::new(u64::from(lib.mcp_plc_write)));
        let closed = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::unbounded::<Arc<Call>>();
        let session = Self {
            tx,
            policy: policy.clone(),
            data_policy: data_policy.clone(),
            plc_policy: plc_policy.clone(),
            closed: closed.clone(),
        };
        std::thread::Builder::new()
            .name("mcp-workspace".into())
            .spawn(move || {
                language.activate_local();
                let mut app = Studio {
                    headless: true,
                    nc: nc::Data::new(lib.model),
                    lib,
                    panels,
                    external,
                    width: 1360.,
                    height: 900.,
                    ..Studio::default()
                };
                app.mcp.port = port;
                app.mcp.data_scope = Some(tools::data::Scope {
                    ip: app.lib.net[0].clone(),
                    port: app.lib.net[1].clone(),
                    files: policy.clone(),
                    file_epoch: policy.load(Ordering::SeqCst),
                    plc_revision: plc_policy.clone(),
                    plc_epoch: plc_policy.load(Ordering::SeqCst),
                    revision: data_policy.clone(),
                    closed: closed.clone(),
                    epoch: data_policy.load(Ordering::SeqCst),
                });
                let mut api = tools::v2::Api::default();
                app.rebuild();
                let mut revision = policy.load(Ordering::SeqCst);
                let mut streams = SelectAll::new();
                let calls = rx
                    .map(|call| Msg::Mcp(Event::Invoke(call)))
                    .chain(stream::iter([Msg::Close]));
                let start = Task::batch([
                    Task::stream(calls),
                    Task::stream(monitor::ticks()),
                    app.refresh_meta(),
                    app.pick(0),
                ]);
                streams.push(into_stream(start).unwrap());
                block_on(async {
                    while let Some(action) = streams.next().await {
                        if closed.load(Ordering::SeqCst) {
                            break;
                        }
                        // Never forward widget, window or clipboard effects to the operator.
                        let Effect::Output(msg) = action else {
                            continue;
                        };
                        let task = match msg {
                            Msg::Close => break,
                            Msg::Mcp(Event::Invoke(call)) => {
                                let Some(reply) =
                                    call.reply.lock().ok().and_then(|mut slot| slot.take())
                                else {
                                    continue;
                                };
                                if reply.is_closed() {
                                    continue;
                                }
                                let current = policy.load(Ordering::SeqCst);
                                if revision != current {
                                    app.mcp.invalidate_plan();
                                    revision = current;
                                }
                                app.mcp.data_scope.as_mut().unwrap().file_epoch = current;
                                app.lib.mcp_cnc_write = current & 1 != 0;
                                let plc_epoch = plc_policy.load(Ordering::SeqCst);
                                if app.mcp.data_scope.as_ref().unwrap().plc_epoch != plc_epoch {
                                    app.mcp.data_plan = None;
                                    app.mcp.data_scope.as_mut().unwrap().plc_epoch = plc_epoch;
                                }
                                app.lib.mcp_plc_write = plc_epoch & 1 != 0;
                                let epoch = data_policy.load(Ordering::SeqCst);
                                if app.mcp.data_scope.as_ref().unwrap().epoch != epoch {
                                    app.mcp.data_plan = None;
                                    app.mcp.invalidate_plan();
                                    app.mcp.data_scope.as_mut().unwrap().epoch = epoch;
                                }
                                app.lib.mcp_data_write = epoch & 1 != 0;
                                let mut tasks = Vec::new();
                                let outcome = if !call.legacy {
                                    api.call(&mut app, &call.name, &call.args, &mut tasks, || {
                                        !reply.is_closed()
                                    })
                                } else {
                                    app.dispatch_tool(&call.name, &call.args, &mut tasks, || {
                                        !reply.is_closed()
                                    })
                                };
                                let result = match outcome {
                                    Ok(v) => tool_result(v, false),
                                    Err(err) => tool_result(json!({"error":err}), true),
                                };
                                let _ = reply.send(result);
                                Task::batch(tasks)
                            }
                            Msg::Mcp(_) => continue,
                            other => app.update(other),
                        };
                        if let Some(next) = into_stream(task) {
                            streams.push(next)
                        }
                    }
                });
                app.dashboard.stop();
                app.cnc_panel.stop();
                app.macros.invalidate();
                if let Some((_, flag, _)) = app.busy.take() {
                    flag.store(true, Ordering::Relaxed)
                }
            })?;
        Ok(session)
    }
}
