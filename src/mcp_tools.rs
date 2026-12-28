use super::*;
use crate::{dashboard::Event as Dash, editor::Event as Ed, macros::Event as Mac, nc::Event as Nc};
use serde_json::Value as V;
use std::time::Instant;
#[path = "mcp_changes.rs"]
pub(crate) mod data;
#[path = "mcp_files.rs"]
mod files;
type Res<T> = Result<T, String>;

const SPECS: &[(&str, &str, &str, &str)] = &[
    (
        "studio_state",
        "",
        "",
        "Isolated MCP session, private dialogs, transfer progress, last result and background reads. Poll after commands. A started action is NOT a successful transfer.",
    ),
    (
        "navigate",
        "all favorites folder machine parameters changes macros status panel history editor mcp help dismiss cancel",
        "id",
        "Change the MCP session page only (folder requires id). Status and panel open one live read each. Dismiss closes a dialog. Cancel aborts the active operation. Leave the editor before navigating.",
    ),
    (
        "projects",
        "list create rename remove reload ladder expand add link prepare_folder",
        "id text path flag offset limit",
        "Private project tree copied on first use, reset when server stops. create: parent id (0=root), text=name, flag=include ladder. rename: id,text. add: folder id, absolute file path. link: selected file to id. remove/reload stage a dialog. prepare_folder stages a batch for transfer_plan.",
    ),
    (
        "files",
        "list open select select_all favorite preview edit unlink query sort filter refresh reveal copy_path copy_code prepare_send",
        "path index text ctrl shift offset limit",
        "reveal/copy_path/copy_code return data without opening Explorer or changing the clipboard. Current file list, indices are zero-based. open local CNC or NCP project via path. select uses index and optional ctrl/shift. favorite uses index. query text; sort text=name|size|date|project; filter text=all|cnc|changed|missing. prepare_send uses selection. For transfers review transfer_plan.",
    ),
    (
        "cnc_files",
        "refresh programs system ladder stat compare download prepare_upload prepare_delete prepare_select confirm",
        "text path overwrite token allow_data",
        "Machine page. prepare_select stages selection of one program without starting it. prepare_delete stages deletion of selected files. Neither changes Studio tabs. Review targets, then use confirm with token within 120s only on explicit operator request. Requires file permission, allow_data=true for system/ladder deletion, additional data permission for NCDATA. Poll studio_state. refresh reads all directories. Choose directory then use files.list/select. stat/compare/download selected CNC file; path for compare/download. download can also take text=O1234.CNC without loading directory. For local selection on files page stat/compare use optional text as CNC name. prepare_upload uses local path matching directory.",
    ),
    (
        "transfer_plan",
        "",
        "text overwrite reload",
        "After prepare_send, prepare_upload or prepare_folder (wait for batch_ready), review sources, target, optional text=remote name, overwrite default false. Optional reload=true explicitly permits temporary program switch via O8999 and restoration on busy program replacement. Returns a short-lived single-use token. No write.",
    ),
    (
        "confirm_send",
        "",
        "token allow_data",
        "Requires studio_state.cnc_write_allowed. Separate confirmation of the reviewed plan. Only with explicit operator authorization. token required; allow_data=true also required for system/ladder. System files additionally require data_write_allowed. Poll studio_state and history.",
    ),
    (
        "editor",
        "read open new tab close discard cancel leave save save_as set_text insert undo redo go find next previous replace replace_all number unnumber outline comments zoom check explain cam copy_path prepare_send",
        "index path text value flag overwrite offset limit",
        "Open local file via path. read returns indexed lines and outline. tab/close/go require zero-based index. set_text replaces buffer; insert at cursor; find text; replace text with value. save_as takes path, overwrite=true to replace. comments flag; zoom flag=in. explain text=G-code. prepare_send requires saved file.",
    ),
    (
        "dashboard",
        "read refresh watch stop alarms overview details history inspect units interval guide offsets",
        "index value text flag offset limit",
        "Status page. history loads the entire alarm log. read pages history via offset and limit (default 100). read returns latest measurements. history/inspect when paused. inspect: text=parameter|diagnostic|plc|length|length_wear|radius|radius_wear|pitch|life|used|tool_state, index=number, use index alone for H/D geometry and wear. For other probes value=axis, PLC type or tool index as decimal string. units flag=true for raw seconds. interval index=100 or 1000 ms, fast mode prioritizes absolute coordinates, actual feed and spindle.",
    ),
    (
        "panel",
        "read refresh watch stop interval layout raw guide",
        "index text flag",
        "Read-only 980MDi panel. guide returns connection instructions, raw flag toggles signal view. navigate.panel first. read returns latest sample, X inputs, Y lamps, changes and age. interval index=100 or 1000 ms, layout text=980MDi-H or 980MDi. No control commands.",
    ),
    (
        "macros",
        "read range all system hide guide stop",
        "index end flag text offset limit",
        "Macros page. range requires index and end inclusive; range/all/system start asynchronous read. Optional text=gskrm|modbus. read polls rows, hide flag filters empty.",
    ),
    (
        "cnc_changes",
        "list read prepare confirm history",
        "function index axis bit value token source offset limit",
        "GSKRM, operator-configured IP. list shows allowed functions. read/prepare: function, index (#100-199 or #500-999, parameter, H/D from 1, pitch from 0). Only parameters require axis 0-5. Parameter reads include bits_7_to_0. Only SetParamBitValue prepare requires bit 0-7. prepare: value as a decimal string (raw int32 for parameter and pitch, 0/1 for bit, omit for SetMacroEmpty). Requires data_write_allowed and explicit operator request. Review target and before/after, then confirm separately with token only within 90s. H/D writes are unverified on hardware. No automatic retries. history: optional source GUI or MCP, offset and limit.",
    ),
    (
        "parameters",
        "read capture open folder select compare kind query nonzero labelled raw group page guide",
        "index text flag path offset limit",
        "Parameters page. capture downloads snapshot. open via path. select/compare text=snapshot (empty clears comparison). kind/group/page index. query text; nonzero/labelled/raw flag. guide: text=search, flag=true for MDi, false MDc.",
    ),
    (
        "history",
        "list clear",
        "offset limit",
        "Operation journal. clear stages a confirmation dialog.",
    ),
    (
        "settings",
        "read edit width",
        "text value index",
        "Session only. edit stages connection settings: text=IPv4, index=port, value=model. width text=projects|preview|outline and optional index=pixels, omit for reset.",
    ),
    (
        "dialog",
        "read accept dismiss language",
        "text",
        "Review or submit pending project/settings/history dialogs. language text=ru|en|de|es|fr|zh-CN while editing settings. Cannot submit transfers.",
    ),
];
pub(super) fn catalog() -> Vec<V> {
    SPECS.iter().map(|(name,actions,keys,desc)|{
 let mut props=json!({});let mut required=vec![];
 if !actions.is_empty(){props["action"]=json!({"type":"string","enum":actions.split_whitespace().collect::<Vec<_>>()});required.push("action")}
 if *name=="confirm_send"{required.push("token")}
 for key in keys.split_whitespace(){
 props[key]=match key{
 "function"=>json!({"type":"string","enum":crate::gskrm::data::Kind::ALL}),
 "axis"=>json!({"type":"integer","minimum":0,"maximum":5}),
 "bit"=>json!({"type":"integer","minimum":0,"maximum":7}),
 "source"=>json!({"type":"string","enum":["GUI","MCP"]}),
 "id"|"index"|"end"|"offset"=>json!({"type":"integer","minimum":0,"maximum":100000000}),
 "limit"=>json!({"type":"integer","minimum":1,"maximum":500}),
 "reload"|"flag"|"ctrl"|"shift"|"overwrite"|"allow_data"=>json!({"type":"boolean"}),
 _=>json!({"type":"string"})
 };
 }
 json!({"name":name,"description":desc,"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}})
 }).collect()
}
pub(super) fn validate(name: &str, args: &V) -> Res<()> {
    let spec = catalog()
        .into_iter()
        .find(|v| v["name"] == name)
        .ok_or("Unknown tool")?;
    let schema = &spec["inputSchema"];
    for key in schema["required"].as_array().unwrap() {
        if args.get(key.as_str().unwrap()).is_none() {
            return Err(format!("Missing {key}"));
        }
    }
    for (key, v) in args.as_object().ok_or("Expected arguments object")? {
        let field = &schema["properties"][key];
        if !match field["type"].as_str() {
            Some("string") => {
                v.is_string() && field["enum"].as_array().is_none_or(|a| a.contains(v))
            }
            Some("integer") => v.as_u64().is_some_and(|x| {
                x >= field["minimum"].as_u64().unwrap() && x <= field["maximum"].as_u64().unwrap()
            }),
            Some("boolean") => v.is_boolean(),
            _ => false,
        } {
            return Err(format!("Invalid {key}"));
        }
    }
    Ok(())
}

pub(super) struct Pending {
    token: String,
    at: Instant,
    plan: V,
}
fn local(v: &V) -> Res<PathBuf> {
    let s = v["path"].as_str().ok_or("path required")?;
    let p = PathBuf::from(s);
    let ext = p
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !p.is_absolute()
        || !matches!(p.components().next(),Some(std::path::Component::Prefix(x)) if matches!(x.kind(),std::path::Prefix::Disk(_)))
        || s[2..].contains(':')
        || !matches!(
            ext.as_str(),
            "cnc"
                | "nc"
                | "tap"
                | "txt"
                | "mpf"
                | "ngc"
                | "gcode"
                | "ncp"
                | "par"
                | "cmp"
                | "wmp"
                | "mco"
                | "tll"
                | "spr"
                | "ld2"
                | "ldx"
                | "ld"
                | "lad"
                | "tmpl"
        )
    {
        return Err("Use an absolute local CNC, project or parameter file path".into());
    }
    Ok(p)
}
fn number(v: &V, k: &str) -> Res<usize> {
    v[k].as_u64()
        .map(|n| n as usize)
        .ok_or_else(|| format!("{k} required"))
}
fn string(v: &V, k: &str) -> Res<String> {
    v[k].as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{k} required"))
}
fn check(ok: bool, why: &str) -> Res<()> {
    if ok { Ok(()) } else { Err(why.into()) }
}
impl Studio {
    fn tool_state(&self) -> V {
        let d = &self.dashboard;
        json!({"isolated":self.headless,"data_write_allowed":self.lib.mcp_data_write,"cnc_write_allowed":self.lib.mcp_cnc_write,"page":format!("{:?}",self.page),"editor":self.editor.active,"editor_message":self.editor.message,"closing":self.editor.closing,
 "result":match &self.modal { Dialog::Result(ok,title,message)=>Some(json!({"ok":ok,"title":title,"message":message})),_=>None },
 "dialog":format!("{:?}",self.modal),"draft":self.draft,"error":self.error,"notice":self.notice,
 "settings_draft":(self.modal==Dialog::Settings).then(||json!({"model":self.model,"ip":self.net[0],"port":self.net[1],"language":self.language.code()})),
 "selected_file":self.selected().map(|f|&f.name),"overwrite":self.replace,
 "model":self.lib.model,"ip":self.lib.net[0],"port":self.lib.net[1],"selected":self.picked,"selection_count":self.selection.paths.len(),
 "directory":self.machine_dir.path(),"batch_ready":self.batch.is_some(),"busy":self.busy.as_ref().map(|x|&x.2),
 "progress":self.progress.map(|x|json!({"phase":x.label(),"fraction":x.fraction(),"bytes":x.done,"size":x.size})),
 "panel_busy":self.cnc_panel.busy,"panel_watch":self.cnc_panel.watch,"macros_busy":self.macros.busy,"dashboard_busy":d.busy,"watch":d.watch,"dashboard_error":d.error,
 "last_record":self.lib.history.first()})
    }
    fn send_plan(&self) -> Res<V> {
        let mut plan = json!({"ip":self.lib.net[0],"port":self.lib.net[1],"model":self.lib.model,"overwrite":self.replace});
        match self.modal {
            Dialog::Batch(id) => {
                let b = self
                    .batch
                    .as_ref()
                    .ok_or("Preparing batch. Poll studio_state until batch_ready")?;
                plan["batch"] = json!(id);
                plan["directory"] = json!(DIR);
                plan["skipped"] = json!(b.skipped);
                plan["files"]=json!(b.files.iter().map(|f|json!({"source":f.source,"name":f.name,"mismatch":f.mismatch,"sha256":f.hash})).collect::<Vec<_>>());
            }
            Dialog::Transfer(Action::Send) => {
                let p = self
                    .upload
                    .as_ref()
                    .or_else(|| self.selected().map(|x| &x.path))
                    .ok_or("No file")?;
                let name = self.machine_name();
                let target = self.machine_path(&name).ok_or("Invalid CNC name")?;
                let hash =
                    transfer::hash_file(&mut std::fs::File::open(p).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                if self.editor.active {
                    check(
                        self.editor.sendable(p)
                            && self
                                .editor
                                .current()
                                .is_some_and(|d| d.saved_hash() == hash),
                        "Save the current document first",
                    )?
                }
                if self.transfer_dir() == MachineDir::Programs {
                    let program = Preview::load(p).program;
                    plan["number_mismatch"] =
                        json!(program.as_ref().is_some_and(|s| format!("{s}.CNC") != name));
                    plan["program"] = json!(program);
                }
                plan["source"] = json!(p);
                plan["target"] = json!(target);
                plan["sha256"] = json!(hash);
                plan["requires_allow_data"] = json!(self.transfer_dir() != MachineDir::Programs);
            }
            _ => return Err("Prepare a transfer first".into()),
        }
        Ok(plan)
    }
    #[cfg(test)]
    pub(super) fn run_tool(&mut self, name: &str, a: &V, tasks: &mut Vec<Task<Msg>>) -> Res<V> {
        self.dispatch_tool(name, a, tasks, || true)
    }
    pub(super) fn dispatch_tool(&mut self, name: &str, a: &V, tasks: &mut Vec<Task<Msg>>, connected: impl Fn() -> bool) -> Res<V> {
        let op = a["action"].as_str().unwrap_or("");
        if name == "cnc_changes" {
            return self.data_tool(a, connected);
        }
        // Permission belongs to the local operator. Check at dispatch time, including
        // confirmations queued before revocation. No MCP tool can change it.
        if !self.lib.mcp_cnc_write
            && (matches!(name, "transfer_plan" | "confirm_send")
                || matches!(op, "prepare_send" | "prepare_upload" | "prepare_folder"))
        {
            return Err(
                "CNC file writes disabled by the operator in GSK Studio MCP settings".into(),
            );
        }
        let idx = || number(a, "index");
        let text = || string(a, "text");
        let flag = || a["flag"].as_bool().ok_or("flag required");
        let off = a["offset"].as_u64().unwrap_or(0) as usize;
        let lim = a["limit"].as_u64().unwrap_or(100) as usize;
        let id = || number(a, "id");
        let yes = |k: &str| a[k].as_bool().unwrap_or(false);
        macro_rules! act {
            ($e:expr) => {{
                let event = $e;
                tasks.push(self.update(event));
            }};
        }
        macro_rules! modal {
            ($e:expr) => {
                act!(Msg::Modal($e))
            };
        }
        let state = matches!((name, op), ("studio_state", _) | ("dialog", "read"));
        if state {
            return Ok(self.tool_state());
        }
        if op=="guide" && matches!(name,"panel"|"dashboard"|"macros") {
            let mut lines=vec![tr("Параметры состояния · 980MDi-H"),tr("На остановленном станке сверьте подсказку бита на экране. Если назначение отличается, ничего не меняйте."),tr("0780 · BIT4 (GLINK) — удалённый мониторинг. Пятый справа.")];
            if name=="macros" {
                lines.extend(["Modbus TCP · 502",tr("0701 · BIT3 (MODBUS) — связь Modbus. Четвёртый справа."),tr("Для выбранного протокола установите только его бит в 1. Остальные биты сохраните. Используйте доверенную сеть.")]);
            } else {
                lines.extend([tr("Установите GLINK в 1, сохранив остальные биты. Для GSKRM включать Modbus не требуется."),tr("Проверьте IP стойки в настройках Studio. Для GSKRM используется TCP 6000. Нажмите F5 для разового чтения."),tr("Используйте доверенную сеть. Показания обновляются с задержкой. Состояние станка проверяйте на панели ЧПУ.")]);
            }
            return Ok(json!({"gskrm_port":6000,"instructions":lines}));
        }
        if name == "history" && op == "list" {
            return Ok(json!(
                self.lib
                    .history
                    .iter()
                    .skip(off)
                    .take(lim)
                    .collect::<Vec<_>>()
            ));
        }
        if name == "navigate" && op == "cancel" {
            if self.busy.is_some() {
                act!(Msg::Cancel)
            } else if self.macros.busy {
                act!(Msg::Macro(Mac::Cancel))
            } else if self.page == Page::Panel {
                act!(Msg::Panel(cnc_panel::Event::Stop))
            } else {
                act!(Msg::Dashboard(Dash::Stop))
            }
            return Ok(self.tool_state());
        }
        check(self.busy.is_none(), "Operation running; poll studio_state")?;
        if name=="cnc_files" && matches!(op,"prepare_delete"|"prepare_select"|"confirm") {
            return self.cnc_action(op,a,tasks,connected);
        }
        if name == "confirm_send" {
            let token = string(a, "token")?;
            let pending = self.mcp.pending.take().ok_or("No transfer plan")?;
            check(
                pending.token == token && pending.at.elapsed() < Duration::from_secs(120),
                "Invalid or expired token",
            )?;
            let mut now = self.send_plan()?;
            check(connected(),"Client disconnected")?;
            let reload=pending.plan["reload"]==true;
            if reload || now["target"].as_str().is_some_and(|p|p.starts_with("/user/NCDATA/")) {check(self.file_permission(),"Operator endpoint required")?;}
            now["reload"]=json!(reload);
            check(now == pending.plan, "Transfer changed; review a new plan")?;
            if now["requires_allow_data"] == true {
                if self.transfer_dir() == MachineDir::System {
                    check(self.file_permission() && self.lib.mcp_data_write && self.mcp.data_scope.as_ref().is_some_and(|s|s.enabled()), "NCDATA requires CNC data write permission on the operator target")?;
                }
                check(
                    yes("allow_data"),
                    "System/ladder requires explicit allow_data",
                )?;
                self.confirm_data = true
            }
            self.mcp.reload_confirmed=reload;
            if now["batch"].is_number() {
                tasks.push(self.start_batch_checked(true))
            } else {
                tasks.push(self.network_with(Action::Send, None, Some(string(&now, "sha256")?)));
            }
            self.mcp.reload_confirmed=false;
            check(
                self.busy.is_some(),
                "Transfer not started; check studio_state",
            )?;
            return Ok(self.tool_state());
        }
        if name == "transfer_plan" {
            check(
                matches!(
                    self.modal,
                    Dialog::Transfer(Action::Send) | Dialog::Batch(_)
                ),
                "Prepare a transfer first",
            )?;
            if let Some(t) = a["text"].as_str() {
                check(
                    matches!(self.modal, Dialog::Transfer(Action::Send)),
                    "Cannot rename batch",
                )?;
                self.draft = t.into()
            }
            self.replace = yes("overwrite");
            let mut plan = self.send_plan()?;
            let reload=yes("reload");
            if reload {check(self.file_permission() && self.replace && plan["requires_allow_data"]!=true,"Reload requires program overwrite on the operator target")?;}
            plan["reload"]=json!(reload);
            let token = random_key()?;
            self.mcp.pending = Some(Pending {
                token: token.clone(),
                plan: plan.clone(),
                at: Instant::now(),
            });
            return Ok(json!({"plan":plan,"token":token,"expires_seconds":120}));
        }
        if matches!((name, op), ("navigate" | "dialog", "dismiss")) {
            check(self.modal != Dialog::None, "No dialog")?;
            act!(Msg::Back);
            return Ok(self.tool_state());
        }
        if name == "dialog" {
            match op {
                "accept" => {
                    check(
                        matches!(
                            self.modal,
                            Dialog::Settings
                                | Dialog::Remove(_)
                                | Dialog::Reload(_)
                                | Dialog::Unlink
                                | Dialog::ClearLog
                                | Dialog::New(_)
                                | Dialog::Rename(_)
                        ),
                        "Dialog cannot be submitted by this tool",
                    )?;
                    act!(Msg::Accept)
                }
                "language" => {
                    check(self.modal == Dialog::Settings, "Open settings.edit first")?;
                    let t = text()?;
                    let l = Language::ALL
                        .into_iter()
                        .find(|l| l.code() == t)
                        .ok_or("Unknown language")?;
                    act!(Msg::ChooseLanguage(l))
                }
                _ => return Err("Invalid dialog action".into()),
            }
            return Ok(self.tool_state());
        }
        check(self.modal == Dialog::None, "Resolve open dialog first")?;
        check(
            !self.editor.active || name == "editor",
            "Use editor.leave first",
        )?;
        match name {
            "navigate" => match op {
                "editor" => act!(Msg::Ed(Ed::Show)),
                "help" => modal!(Dialog::Help),
                _ => {
                    let page = match op {
                        "all" => Page::All,
                        "favorites" => Page::Stars,
                        "folder" => {
                            let i = id()?;
                            check(self.lib.folder(i).is_some(), "Unknown folder")?;
                            Page::Folder(i)
                        }
                        "status" => Page::Status,
                        "panel" => Page::Panel,
                        "machine" => Page::Machine,
                        "parameters" => Page::Data,
                        "macros" => Page::Macros,
                        "changes" => Page::Changes,
                        "history" => Page::History,
                        "mcp" => Page::Mcp,
                        _ => return Err("Unknown page".into()),
                    };
                    act!(Msg::Page(page))
                }
            },
            "history" => modal!(Dialog::ClearLog),
            "projects" => {
                if op == "list" {
                    return Ok(
                        json!({"count":self.lib.folders.len(),"folders":self.lib.folders.iter().skip(off).take(lim).map(|f|json!({"id":f.id,"parent":f.parent,"name":self.label(f.id),"source":f.source,"ladder":f.is_ladder(),"expanded":self.expanded.contains(&f.id),"files":f.files.len()})).collect::<Vec<_>>()}),
                    );
                }
                let i = id()?;
                check(
                    (i == 0 && op == "create") || self.lib.folder(i).is_some(),
                    "Unknown folder",
                )?;
                match op {
                    "create" | "rename" => {
                        let t = text()?;
                        modal!(if op == "create" {
                            Dialog::New(i)
                        } else {
                            Dialog::Rename(i)
                        });
                        act!(Msg::Input(t));
                        act!(Msg::WithLadder(yes("flag")));
                        act!(Msg::Accept)
                    }
                    "remove" => modal!(Dialog::Remove(i)),
                    "reload" => {
                        check(
                            self.lib.folder(i).unwrap().source.is_some(),
                            "No NCP source",
                        )?;
                        modal!(Dialog::Reload(i))
                    }
                    "expand" => act!(Msg::Expand(i)),
                    "ladder" => {
                        check(
                            self.lib.folder(i).unwrap().parent == 0,
                            "Select project root",
                        )?;
                        act!(Msg::Ladder(i))
                    }
                    "add" => {
                        let p = local(a)?;
                        check(p.is_file(), "File not found")?;
                        tasks.push(self.add_paths(i, vec![p]))
                    }
                    "link" => {
                        check(
                            self.page != Page::Machine && self.selected().is_some(),
                            "Select local file",
                        )?;
                        act!(Msg::Link(i))
                    }
                    "prepare_folder" => {
                        modal!(Dialog::Folder(i));
                        act!(Msg::SendFolder(i))
                    }
                    _ => return Err("Unknown project action".into()),
                }
            }
            "files" => {
                if op == "open" {
                    let p = local(a)?;
                    check(p.is_file(), "File not found")?;
                    act!(Msg::Drop(p))
                } else {
                    check(
                        matches!(
                            self.page,
                            Page::All | Page::Stars | Page::Folder(_) | Page::Machine
                        ),
                        "Navigate to a file list first",
                    )?;
                    let selection = || {
                        check(
                            self.selected().is_some() && self.page != Page::Machine,
                            "Select local file first",
                        )
                    };
                    match op {
                        "list" => {
                            return Ok(
                                json!({"total":self.items.len(),"query":self.query,"sort":format!("{:?}",self.sort),"descending":self.desc,
 "directory_error":self.remote.as_ref().and_then(|c|c.get(&self.machine_dir)).and_then(|v|v.as_ref().err()),
 "items":self.items.iter().enumerate().skip(off).take(lim).map(|(i,f)|json!({"index":i,"name":f.name,"path":f.path,"folder":f.folder,"location":f.location,"favorite":f.favorite,"selected":self.selection.paths.contains(&f.path),"meta":f.meta.as_ref().map(|m|json!({"bytes":m.bytes,"modified":m.date,"changed":m.changed,"missing":m.missing}))})).collect::<Vec<_>>()}),
                            );
                        }
                        "select" | "favorite" => {
                            let i = idx()?;
                            check(i < self.items.len(), "Unknown index")?;
                            if op == "favorite" {
                                check(self.page != Page::Machine, "Local files only")?;
                                act!(Msg::Star(i))
                            } else {
                                act!(Msg::Extend(i, yes("ctrl"), yes("shift")))
                            }
                        }
                        "select_all" => {
                            act!(Msg::SelectAll)
                        }
                        "preview" => {
                            selection()?;
                            let p = self.preview.as_ref().ok_or("Preview loading")?;
                            return Ok(
                                json!({"total_lines":p.lines.len(),"program":p.program,"error":p.error,"encoding":p.encoding,"truncated":p.truncated,"lines":p.lines.iter().skip(off).take(lim).collect::<Vec<_>>()}),
                            );
                        }
                        "refresh" => act!(Msg::Refresh),
                        "query" => act!(Msg::Query(text()?)),
                        "filter" => act!(Msg::Filter(match text()?.as_str() {
                            "all" => Filter::All,
                            "cnc" => Filter::Cnc,
                            "missing" => Filter::Missing,
                            "changed" => Filter::Changed,
                            _ => return Err("Invalid filter".into()),
                        })),
                        "sort" => act!(Msg::Sort(match text()?.as_str() {
                            "name" => Sort::Name,
                            "size" => Sort::Size,
                            "date" => Sort::Date,
                            "project" => Sort::Project,
                            _ => return Err("Invalid sort".into()),
                        })),
                        _ => {
                            selection()?;
                            act!(match op {
                                "edit" => Msg::Ed(Ed::Selected),
                                "unlink" => Msg::Modal(Dialog::Unlink),
                                "prepare_send" => Msg::SendSelected,
                                "reveal" | "copy_path" =>
                                    return Ok(json!({"path":self.selected().unwrap().path})),
                                "copy_code" => {
                                    let p = self.preview.as_ref().ok_or("Preview loading")?;
                                    return Ok(json!({"code":p.code,"truncated":p.truncated}));
                                }
                                _ => return Err("Unknown file action".into()),
                            })
                        }
                    }
                }
            }
            "cnc_files" => {
                let remote = self.page == Page::Machine;
                check(
                    remote || matches!(op, "stat" | "compare"),
                    "Navigate to machine first",
                )?;
                match op {
                    "refresh" => act!(Msg::Refresh),
                    "programs" | "system" | "ladder" => act!(Msg::MachineDir(match op {
                        "programs" => MachineDir::Programs,
                        "system" => MachineDir::System,
                        _ => MachineDir::Ladder,
                    })),
                    "prepare_upload" => {
                        let p = local(a)?;
                        check(p.is_file(), "File not found")?;
                        tasks.push(self.upload_path(p))
                    }
                    _ => {
                        let by_name = remote && op == "download" && a["text"].is_string();
                        if by_name {
                            check(
                                self.machine_dir == MachineDir::Programs
                                    && valid_name(&text()?.to_ascii_uppercase()),
                                "Expected O1234.CNC in programs",
                            )?;
                        } else {
                            check(self.selected().is_some(), "Select file first")?;
                        }
                        let action = match op {
                            "download" => Action::Receive,
                            "compare" => Action::Compare,
                            "stat" => Action::Stat,
                            _ => return Err("Invalid action".into()),
                        };
                        let path = if remote && action != Action::Stat {
                            let path = local(a)?;
                            if action == Action::Receive {
                                check(
                                    path.extension().is_some_and(|x| {
                                        Path::new(if by_name {
                                            a["text"].as_str().unwrap()
                                        } else {
                                            &self.selected().unwrap().name
                                        })
                                        .extension()
                                        .is_some_and(|y| x.eq_ignore_ascii_case(y))
                                    }),
                                    "Download extension must match CNC file",
                                )?;
                                check(
                                    !path.exists() || yes("overwrite"),
                                    "Destination exists; specify overwrite explicitly",
                                )?;
                            } else {
                                check(path.is_file(), "File not found")?
                            }
                            Some((path, yes("overwrite")))
                        } else {
                            None
                        };
                        modal!(Dialog::Transfer(action));
                        if (!remote || by_name)
                            && let Some(s) = a["text"].as_str()
                        {
                            self.draft = s.into()
                        }
                        tasks.push(self.network_with(action, path, None))
                    }
                }
            }

            "editor" => {
                let w = &self.editor;
                if op == "read" {
                    let current=w.current().map(|d|{
 let pos=d.content.cursor().position;
 json!({"selection":d.content.selection(),"path":d.path,"dirty":d.dirty,"conflict":d.conflict,"encoding":d.encoding(),"line":pos.line,"column":pos.column,
 "total_lines":d.content.line_count(),"lines": (off..d.content.line_count()).take(lim).filter_map(|i|d.content.line(i).map(|l|(i,l.text.into_owned()))).collect::<Vec<_>>(),
 "outline":d.outline_items(self.panels.hide_comments).skip(off).take(lim).collect::<Vec<_>>()})
 });
                    return Ok(
                        json!({"active":w.active,"zoom":w.zoom,"show_outline":!w.hide_outline,"show_comments":!self.panels.hide_comments,"index":w.index,"tabs":w.docs.iter().map(|d|(d.name(),d.dirty)).collect::<Vec<_>>(),"document":current,"closing":w.closing,"message":w.message,"exe":std::env::current_exe().ok()}),
                    );
                }
                if op == "explain" {
                    return Ok(json!(explain::describe(&text()?, self.lib.model)));
                }
                check(
                    !w.closing || matches!(op, "save" | "save_as" | "cancel" | "discard"),
                    "Resolve pending tab close",
                )?;
                check(
                    w.active || matches!(op, "open" | "new"),
                    "Navigate to editor",
                )?;
                if op == "open" {
                    let p = local(a)?;
                    check(p.is_file(), "File not found")?;
                    tasks.push(self.incoming(vec![p]))
                } else if op == "set_text" {
                    let t = text()?;
                    check(!t.contains('\0'), "Binary content")?;
                    let i = w.index;
                    self.editor
                        .docs
                        .get_mut(i)
                        .ok_or("No document")?
                        .transform(t.replace("\r\n", "\n").replace('\r', "\n"));
                } else if op == "save_as" {
                    let p = local(a)?;
                    check(
                        p.extension().is_some_and(|x| {
                            ["cnc", "nc", "ngc", "tap", "txt", "mpf", "gcode"]
                                .iter()
                                .any(|e| x.eq_ignore_ascii_case(e))
                        }),
                        "Use a G-code extension",
                    )?;
                    let closing = w.closing;
                    self.editor
                        .save_to(&p, yes("overwrite"))
                        .map_err(|e| e.to_string())?;
                    if closing {
                        act!(Msg::Ed(Ed::Discard))
                    }
                    tasks.push(self.refresh_meta());
                } else if matches!(op, "replace" | "replace_all" | "find") {
                    let t = text()?;
                    check(!t.is_empty(), "Search text required")?;
                    let replacement = if op == "find" {
                        String::new()
                    } else {
                        string(a, "value")?
                    };
                    if op == "replace_all" {
                        let doc = w.current().ok_or("No document")?;
                        let n = doc.content.text().matches(&t).count();
                        check(
                            n.saturating_mul(replacement.len()) <= 16 * 1024 * 1024,
                            "Replacement too large",
                        )?;
                    }
                    act!(Msg::Ed(Ed::Tool(editor::Tool::Replace)));
                    act!(Msg::Ed(Ed::Query(t)));
                    if op != "replace_all" {
                        act!(Msg::Ed(Ed::Next(false)))
                    }
                    if op != "find" {
                        act!(Msg::Ed(Ed::Replacement(replacement)));
                        act!(Msg::Ed(Ed::Replace(op == "replace_all")))
                    }
                } else {
                    let e = match op {
                        "new" => Ed::New,
                        "leave" => Ed::Leave,
                        "cancel" => Ed::Cancel,
                        "tab" | "close" => {
                            let i = idx()?;
                            check(i < w.docs.len(), "Invalid tab")?;
                            if op == "tab" {
                                Ed::Tab(i)
                            } else {
                                Ed::CloseTab(i)
                            }
                        }
                        "discard" => {
                            check(w.closing, "Close tab first")?;
                            Ed::Discard
                        }
                        "go" => {
                            let i = idx()?;
                            check(
                                w.current().is_some_and(|d| i < d.content.line_count()),
                                "Unknown line",
                            )?;
                            Ed::Go(i)
                        }
                        "insert" => Ed::Edit(nc_text::Action::Edit(nc_text::Edit::Paste(
                            Arc::new(text()?),
                        ))),
                        "save" => {
                            let p = w
                                .current()
                                .and_then(|d| d.path.as_ref())
                                .ok_or("Use save_as for new document")?;
                            local(&json!({"path":p}))?;
                            Ed::Save(false)
                        }
                        "check" => Ed::Check,
                        "next" | "previous" => Ed::Next(op == "previous"),
                        "undo" | "redo" => Ed::History(op == "redo"),
                        "number" | "unnumber" => Ed::Number(op == "number"),
                        "outline" => Ed::ToggleOutline,
                        "comments" => Ed::ShowComments(flag()?),
                        "zoom" => Ed::Zoom(if flag()? { 1 } else { -1 }),
                        "cam" => Ed::Tool(editor::Tool::Cam),
                        "copy_path" => {
                            return Ok(json!({"path":w.current().and_then(|d|d.path.as_ref())}));
                        }
                        "prepare_send" => Ed::Send,
                        _ => return Err("Unknown editor action".into()),
                    };
                    act!(Msg::Ed(e))
                }
            }
            "panel" => {
                use cnc_panel::Event as P;
                check(self.page == Page::Panel, "Navigate to panel first")?;
                let p = &self.cnc_panel;
                let event = match op {
                    "read" => {
                        let frame=p.sample.as_ref().map(|s|{
                            let v=&s.data;
                            let signals=p.mapped().into_iter().map(|key| json!({
                                "name":key.name,
                                "x":key.x.map(|b| b.address('X')), "input":key.x.map(|b|b.on(&v.x)),
                                "y":key.y.map(|b| b.address('Y')), "lamp":key.y.map(|b|b.on(&v.y))
                            })).collect::<Vec<_>>();
                            json!({"at":s.at,"age_ms":s.received.elapsed().as_millis(),"interval_ms":s.interval.map(|t|t.as_millis()),
                                "mode":dashboard::mode_label(v.mode),"state":dashboard::state_label(v.state),
                                "x18_29":v.x,"y18_29":v.y,"signals":signals})
                        });
                        return Ok(
                            json!({"read_only":true,"raw":p.raw,"busy":p.busy,"watch":p.watch,"stale":p.stale(),"error":p.error,
                            "target_ms":if p.fast.load(Ordering::Relaxed){100}else{1000},"layout":p.layout(),"sample":frame,"changes":p.changes}),
                        );
                    }
                    "raw" => P::Raw(flag()?),
                    "stop" => P::Stop,
                    "layout" => P::Standard(match text()?.as_str() {
                        "980MDi-H" => false,
                        "980MDi" => true,
                        _ => return Err("Expected 980MDi or 980MDi-H".into()),
                    }),
                    "interval" => P::Fast(match idx()? {
                        100 => true,
                        1000 => false,
                        _ => return Err("Expected 100 or 1000 ms".into()),
                    }),
                    "watch" | "refresh" => {
                        check(
                            !p.busy && !p.watch && !self.macros.busy,
                            "Stop monitoring or wait for current request",
                        )?;
                        if op == "watch" { P::Watch } else { P::Read }
                    }
                    _ => return Err("Unknown panel action".into()),
                };
                act!(Msg::Panel(event))
            }
            "dashboard" => {
                check(self.page == Page::Status, "Navigate to status")?;
                let d = &self.dashboard;
                if op == "read" {
                    let history = d
                        .log_sample
                        .as_ref()
                        .map(|x| x.data.log.iter().skip(off).take(lim).collect::<Vec<_>>())
                        .unwrap_or_default();
                    let sample=d.sample.as_ref().map(|x|{
 let s=&x.data;
 let axes=s.axes.iter().enumerate().filter(|(_,c)|c.is_ascii_alphabetic()).map(|(i,c)|json!({"axis":*c as char,"absolute":s.coord[0].get(i),"relative":s.coord[1].get(i),"machine":s.coord[2].get(i),"remaining":s.coord[3].get(i),"unit":s.units.get(i)})).collect::<Vec<_>>();
 json!({"at":x.at,"age_ms":x.received.elapsed().as_millis(),"elapsed_ms":x.elapsed.as_millis(),"interval_ms":x.interval.map(|t|t.as_millis()),
 "mode":s.mode,"mode_name":s.mode.and_then(dashboard::mode_label),"state":s.state,"state_name":s.state.and_then(dashboard::state_label),"emergency":s.emergency,"model":s.model,"program":s.program,"main":s.main,"line":s.line,"block":s.block,"tool":s.tool,"axes":axes,"precision":s.precision,
 "feed":&s.rates[..3],"spindle":&s.rates[3..6],"rate_order":["command","actual","override"],"rapid":s.rates[6],"jog":s.rates[7],"handwheel":s.rates[8],
 "g":s.g,"m":s.m,"parts":s.parts,"runtime":s.runtime,"cutting":s.cutting,"time_unit":if d.raw_seconds{"s"}else{"ms"},
 "offsets":s.offsets,"group":s.group,"groups":s.groups,"access":s.access,"files":s.files,"pitch_count":s.pitch_count,
 "alarms":s.alarms,"messages":s.messages,"log_count":s.log_count,"history":history,"unavailable":s.unavailable.iter().map(|(f,e)|(format!("{f:?}"),e)).collect::<Vec<_>>()})
 });
                    return Ok(
                        json!({"history_loaded":d.log_sample.as_ref().map(|x|x.data.log.len()),"history_at":d.log_sample.as_ref().map(|x|&x.at),"history_progress":d.log_progress,"busy":d.busy,"watch":d.watch,"target_ms":if d.fast.load(Ordering::Relaxed){100}else{1000},"error":d.error,"answer":d.answer,"sample":sample,"trends":d.points,"work_offsets_g54_through_g59":d.work.as_deref()}),
                    );
                }
                let e = match op {
                    "watch" | "history" | "refresh" | "inspect" => {
                        check(
                            !d.busy && !d.watch && !self.macros.busy,
                            "Stop monitoring or wait for current request",
                        )?;
                        match op {
                            "watch" => Dash::Watch,
                            "history" => Dash::History,
                            "refresh" => Dash::Read,
                            _ => {
                                let i = idx()?;
                                let probe = match text()?.as_str() {
                                    "parameter" => 0,
                                    "diagnostic" => 1,
                                    "plc" => 2,
                                    "length" => 3,
                                    "length_wear" => 4,
                                    "radius" => 5,
                                    "radius_wear" => 6,
                                    "pitch" => 7,
                                    "life" => 8,
                                    "used" => 9,
                                    "tool_state" => 10,
                                    _ => return Err("Unknown probe".into()),
                                };
                                act!(Msg::Dashboard(Dash::Select(dashboard::Probe::ALL[probe])));
                                act!(Msg::Dashboard(Dash::Index(i.to_string())));
                                if let Some(v) = a["value"].as_str() {
                                    act!(Msg::Dashboard(Dash::Extra(v.to_owned())))
                                }
                                check(
                                    self.dashboard.field().is_some(),
                                    "Invalid probe number or extra value",
                                )?;
                                Dash::Inspect
                            }
                        }
                    }
                    "stop" => Dash::Stop,
                    "interval" => Dash::Fast(match idx()? {
                        100 => true,
                        1000 => false,
                        _ => return Err("Expected 100 or 1000 ms".into()),
                    }),
                    "offsets" => Dash::ReloadWork,
                    "units" => Dash::Scale(flag()?),
                    "alarms" => Dash::Section(dashboard::Section::Alarms),
                    "overview" => Dash::Section(dashboard::Section::Overview),
                    "details" => Dash::Section(dashboard::Section::Details),
                    _ => return Err("Unknown dashboard action".into()),
                };
                act!(Msg::Dashboard(e))
            }
            "macros" => {
                check(self.page == Page::Macros, "Navigate to macros")?;
                let m = &self.macros;
                if op == "read" {
                    let range = m.range(self.lib.macro_modbus);
                    let values = m.result.as_ref().and_then(|v| v.as_ref().ok());
                    let rows = values.map(|(_, v)| v).unwrap_or(&m.partial);
                    let (lo, hi) = range.unwrap_or((1, 0));
                    return Ok(
                        json!({"busy":m.busy,"protocol":if self.lib.macro_modbus{"modbus"}else{"gskrm"},"range":range,"received":rows.len(),"model":values.map(|v|&v.0),"error":m.result.as_ref().and_then(|r|r.as_ref().err()),
 "values":macros::ids(lo,hi).zip(rows).filter(|(_,r)| !m.hide_empty || !matches!(r,Ok(None))).skip(off).take(lim).map(|(n,r)|json!({"number":n,"value":r.as_ref().ok(),"error":r.as_ref().err()})).collect::<Vec<_>>() }),
                    );
                }
                match op {
                    "hide" => act!(Msg::Macro(Mac::Hide(flag()?))),
                    "stop" => act!(Msg::Macro(Mac::Cancel)),
                    _ => {
                        check(!m.busy, "Already reading")?;
                        let mb = match a["text"].as_str() {
                            None => self.lib.macro_modbus,
                            Some("modbus") => true,
                            Some("gskrm") => false,
                            _ => return Err("Unknown protocol".into()),
                        };
                        check(!(op == "system" && mb), "System variables require GSKRM")?;
                        let mode = match op {
                            "all" => macros::Mode::All,
                            "system" => macros::Mode::System,
                            _ => macros::Mode::Range,
                        };
                        let range = if op == "range" {
                            Some((idx()?, number(a, "end")?))
                        } else {
                            None
                        };
                        act!(Msg::Macro(Mac::Protocol(mb)));
                        act!(Msg::Macro(Mac::Scope(mode)));
                        if let Some((lo, hi)) = range {
                            act!(Msg::Macro(Mac::From(lo.to_string())));
                            act!(Msg::Macro(Mac::To(hi.to_string())))
                        }
                        check(self.macros.range(mb).is_some(), "Unsupported range")?;
                        act!(Msg::Macro(Mac::Read))
                    }
                }
            }
            "parameters" => {
                check(self.page == Page::Data, "Navigate to parameters")?;
                let d = &self.nc;
                if op == "read" {
                    let (n, rows) = d.filtered();
                    return Ok(
                        json!({"history":d.history,"selected":d.selected,"file":d.local,"compare":d.compare,"kind":d.kind,"kinds":self.lib.model.files(),"availability":d.availability,"query":d.query,"raw":d.raw,"nonzero":d.nonzero,"labelled":d.labelled,"group":d.group,"groups":nc::GROUPS,"page":d.page,"page_size":nc::PAGE,"total":n,"warning":d.warning,"rows":rows.iter().map(|r|json!({"id":r.id,"description":r.label,"value":r.value,"old":r.old})).collect::<Vec<_>>() }),
                    );
                }
                if op == "guide" {
                    let mdi = a["flag"].as_bool().unwrap_or_else(|| d.mdi());
                    let q = a["text"].as_str().unwrap_or("").to_lowercase();
                    let notes = if mdi {
                        Box::new(nc::mdi_notes()) as Box<dyn Iterator<Item = nc::Note>>
                    } else {
                        Box::new(nc::notes())
                    };
                    return Ok(json!(notes.filter(|n|format!("{} {} {} {}",n.address,n.number,n.code,n.text).to_lowercase().contains(&q)).skip(off).take(lim).map(|n|json!({"number":n.number,"address":n.address,"code":n.code,"bit":n.bit,"description":n.text})).collect::<Vec<_>>()));
                }
                let e = match op {
                    "folder" => {
                        let mut dir = nc::root(&self.lib.net, self.lib.model.profile())?;
                        if let Some(name) = &d.selected {
                            dir.push(name)
                        }
                        return Ok(json!({"path":dir}));
                    }
                    "capture" => Nc::Capture,
                    "open" => Nc::OpenPath(local(a)?),
                    "select" | "compare" => {
                        let t = text()?;
                        if op == "compare" && !t.is_empty() {
                            check(d.kind < self.lib.model.files().len(), "Unavailable table")?;
                        }
                        check(
                            d.history.contains(&t) || op == "compare" && t.is_empty(),
                            "Invalid snapshot",
                        )?;
                        if op == "select" {
                            Nc::Select(t)
                        } else {
                            Nc::Compare((!t.is_empty()).then_some(t))
                        }
                    }
                    "kind" => {
                        let i = idx()?;
                        check(
                            i < self.lib.model.files().len() && d.local.is_none(),
                            "Invalid kind",
                        )?;
                        Nc::Kind(i)
                    }
                    "query" => Nc::Query(text()?),
                    "nonzero" => Nc::Nonzero(flag()?),
                    "labelled" => Nc::Labelled(flag()?),
                    "raw" => Nc::Raw(flag()?),
                    "group" => {
                        let i = idx()?;
                        check(i < nc::GROUPS.len(), "Invalid group")?;
                        Nc::Group(i)
                    }
                    "page" => {
                        let i = idx()?;
                        check(i == 0 || i * nc::PAGE < d.filtered().0, "Invalid page")?;
                        Nc::Page(i)
                    }
                    _ => return Err("Unknown parameters action".into()),
                };
                act!(Msg::Nc(e))
            }
            "settings" => match op {
                "read" => {
                    return Ok(
                        json!({"ip":self.lib.net[0],"port":self.lib.net[1],"model":self.lib.model,"models":Model::ALL,"language":Language::active().code(),"panels":self.panels,"data_write_allowed":self.lib.mcp_data_write,"cnc_write_allowed":self.lib.mcp_cnc_write,"mcp_active":self.headless||self.mcp.active(),"mcp_url":self.mcp.url()}),
                    );
                }
                "edit" => {
                    let model = if let Some(s) = a["value"].as_str() {
                        Some(
                            Model::ALL
                                .into_iter()
                                .find(|m| m.name() == s)
                                .ok_or("Unknown CNC model")?,
                        )
                    } else {
                        None
                    };
                    modal!(Dialog::Settings);
                    if let Some(ip) = a["text"].as_str() {
                        act!(Msg::Setting(0, ip.into()))
                    }
                    if let Some(port) = a["index"].as_u64() {
                        act!(Msg::Setting(1, port.to_string()))
                    }
                    if let Some(m) = model {
                        act!(Msg::ChooseModel(m))
                    }
                }
                "width" => {
                    let side = match text()?.as_str() {
                        "projects" => panels::Side::Projects,
                        "preview" => panels::Side::Preview,
                        "outline" => panels::Side::Outline,
                        _ => return Err("Unknown panel".into()),
                    };
                    act!(Msg::PanelWidth(
                        side,
                        a["index"].as_u64().map(|n| n as f32),
                        true
                    ))
                }
                _ => return Err("Unknown settings action".into()),
            },
            _ => return Err("Unknown tool".into()),
        }
        Ok(self.tool_state())
    }
}
