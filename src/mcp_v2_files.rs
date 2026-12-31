use super::*;
use std::io::Write;
use tempfile::NamedTempFile;

pub(super) struct Doc {
    file: editor::Document,
    revision: u64,
    remote: Option<String>,
    hash: String,
}
struct SendFile {
    path: PathBuf,
    target: String,
    sha: String,
    baseline: Option<String>,
    // Keeps a private, encoded copy alive while an upload is pending.
    _temp: Option<NamedTempFile>,
}
enum Work {
    Send(Vec<SendFile>, bool, bool),
    Delete(deletion::Plan),
    Select(String),
    Read(Action, String, PathBuf, bool),
}
pub(super) struct Plan {
    token: String,
    at: Instant,
    op: Work,
    dir: MachineDir,
    scope: data::Scope,
    document: Option<(String, u64)>,
}
fn directory(k: &str) -> MachineDir {
    match k {
        "system" => MachineDir::System,
        "ladder" => MachineDir::Ladder,
        _ => MachineDir::Programs,
    }
}
fn remote(path: &str) -> Res<(MachineDir, String)> {
    let (parent, name) = path.rsplit_once('/').ok_or("Expected absolute CNC path")?;
    let dir = MachineDir::ALL
        .into_iter()
        .find(|d| d.path() == parent)
        .ok_or("Unknown CNC directory")?;
    check(
        dir.read_path(name).as_deref() == Some(path),
        "Invalid CNC filename",
    )?;
    Ok((dir, name.to_string()))
}
fn pc(path: &V) -> Res<PathBuf> {
    local(&json!({"path":path}))
}
fn program_path(path: &V) -> Res<PathBuf> {
    let p = pc(path)?;
    check(
        matches!(
            p.extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "cnc" | "nc" | "tap" | "txt" | "mpf" | "ngc" | "gcode"
        ),
        "Expected a G-code file",
    )?;
    Ok(p)
}
fn project(s: &mut Studio, a: &V, op: &str) -> Res<V> {
    let lib = &mut s.lib;
    let id = || number(a, "project_id");
    let title = || -> Res<String> {
        let t = string(a, "name")?;
        check(
            !t.trim().is_empty() && t.trim().chars().count() <= 64,
            "Project name must have 1–64 characters",
        )?;
        Ok(t.trim().to_owned())
    };
    match op {
        "list" => (),
        "import" => {
            let p = local(a)?;
            check(
                p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ncp")),
                "NCP required",
            )?;
            lib.import(&p)?;
        }
        "create" => {
            let parent = a["parent_id"].as_u64().unwrap_or(0) as usize;
            check(
                parent == 0 || lib.folder(parent).is_some(),
                "Unknown parent",
            )?;
            let name = title()?;
            check(
                !lib.folders
                    .iter()
                    .any(|f| f.parent == parent && f.name.to_lowercase() == name.to_lowercase()),
                "Duplicate name",
            )?;
            let n = lib.create(parent, name);
            if let Some(f) = lib.folders.last_mut() {
                f.custom_name = true;
            }
            if parent == 0 && a["ladder"] == true {
                lib.ensure_ladder(n);
            }
        }
        "add" | "remove" | "rename" | "ladder" | "reload" | "unlink" => {
            let n = id()?;
            let f = lib
                .folders
                .iter_mut()
                .find(|f| f.id == n)
                .ok_or("Unknown project")?;
            match op {
                "add" => {
                    let p = local(a)?;
                    check(p.is_file(), "File not found")?;
                    if !f.files.contains(&p) {
                        f.files.push(p)
                    }
                }
                "rename" => {
                    f.name = title()?;
                    f.custom_name = true;
                }
                "unlink" => {
                    let p = local(a)?;
                    check(f.files.contains(&p), "File is not linked to this project")?;
                    f.files.retain(|v| *v != p);
                }
                "remove" => lib.remove(n),
                "reload" => {
                    let source = f.source.clone().ok_or("No NCP source")?;
                    let mut next = lib.clone();
                    next.remove(n);
                    next.import(&source)?;
                    *lib = next;
                }
                _ => {
                    lib.ensure_ladder(n).ok_or("Root project required")?;
                }
            }
        }
        _ => return Err("Unknown project action".into()),
    }
    Ok(json!({"projects":lib.folders}))
}
fn list(s: &Studio, a: &V) -> Res<V> {
    let (off, lim) = page(a);
    let q = a["query"].as_str().unwrap_or("").to_lowercase();
    let mut files = Vec::new();
    if a["location"] == "pc" {
        check(a.get("directory").is_none(), "directory is CNC-only")?;
        let project = a["project_id"].as_u64().map(|n| n as usize);
        check(
            project.is_none_or(|id| s.lib.folder(id).is_some()),
            "Unknown project",
        )?;
        let mut seen = HashSet::new();
        for (p, id) in s
            .lib
            .folders
            .iter()
            .flat_map(|f| f.files.iter().map(move |p| (p, f.id)))
            .chain(s.external.iter().chain(&s.lib.stars).map(|p| (p, 0)))
        {
            if project.is_some_and(|k| !s.lib.ancestors(id).contains(&k))
                || !p.to_string_lossy().to_lowercase().contains(&q)
                || !seen.insert(p)
            {
                continue;
            }
            let star = s.lib.stars.contains(p);
            if a["favorite"] == true && !star {
                continue;
            }
            let meta = Meta::read(p);
            files.push(json!({"path":p,"project_id":id,"favorite":star,"size":meta.bytes,"missing":meta.missing,"modified":meta.date}));
        }
    } else {
        only(a, "location directory query offset limit")?;
        s.lib.model.check_network()?;
        let dir = directory(a["directory"].as_str().unwrap_or("programs"));
        let cfg = config(&s.lib.net)?;
        let _turn = crate::device::enter(cfg.address);
        let mut client = Client::connect(cfg).map_err(transfer::error)?;
        for f in client.list(dir.path()).map_err(transfer::error)? {
            if !f.is_directory()
                && f.name.to_lowercase().contains(&q)
                && let Some(path) = dir.read_path(&f.name)
            {
                files.push(json!({"path":path,"size":f.size}))
            }
        }
    }
    Ok(
        json!({"total":files.len(),"files":files.into_iter().skip(off).take(lim).collect::<Vec<_>>()}),
    )
}
fn edit_text(a: &V, old: &str) -> Res<String> {
    let normalize = |s: String| s.replace("\r\n", "\n").replace('\r', "\n");
    if let Some(t) = a["text"].as_str() {
        return Ok(normalize(t.into()));
    }
    let mut lines: Vec<String> = old.split('\n').map(str::to_string).collect();
    let mut next = lines.len();
    for e in a["edits"].as_array().ok_or("Missing edits")?.iter().rev() {
        let start = number(e, "from")?;
        let end = number(e, "to")?;
        check(
            start > 0 && start <= end && end <= next,
            "Invalid or overlapping line edits",
        )?;
        let t = normalize(string(e, "text")?);
        lines.splice(start - 1..end, t.split('\n').map(str::to_string));
        next = start - 1;
    }
    Ok(lines.join("\n"))
}
impl Api {
    fn document(&mut self, s: &Studio, name: &str, a: &V) -> Res<V> {
        let id = if matches!(name, "file_read" | "gcode_new") {
            check(self.docs.len() < 24, "Close unused documents first")?;
            let mut remote_path = None;
            let file = if name == "gcode_new" {
                let mut d = editor::Document::new();
                if let Some(t) = a["text"].as_str() {
                    check(!t.contains('\0'), "Binary content")?;
                    d.transform(t.replace("\r\n", "\n").replace('\r', "\n"))
                }
                d
            } else if a["location"] == "pc" {
                editor::Document::open(&program_path(&a["path"])?).map_err(err)?
            } else {
                let path = string(a, "path")?;
                check(
                    remote(&path)?.0 == MachineDir::Programs,
                    "Use download for binary files",
                )?;
                s.lib.model.check_network()?;
                let cfg = config(&s.lib.net)?;
                let _turn = crate::device::enter(cfg.address);
                let mut client = Client::connect(cfg).map_err(transfer::error)?;
                check(
                    client.stat(&path).map_err(transfer::error)?.size <= 16 * 1024 * 1024,
                    "G-code exceeds 16 MiB",
                )?;
                let mut f = NamedTempFile::new().map_err(err)?;
                client
                    .receive(&path, f.as_file_mut())
                    .map_err(transfer::error)?;
                let mut d = editor::Document::open(f.path()).map_err(err)?;
                d.path = None;
                remote_path = Some(path);
                d
            };
            let id = random_key()?;
            self.docs.insert(
                id.clone(),
                Doc {
                    hash: file.saved_hash(),
                    file,
                    revision: 1,
                    remote: remote_path,
                },
            );
            id
        } else {
            string(a, "document_id")?
        };
        let doc = self.docs.get_mut(&id).ok_or("Unknown document")?;
        let d = &mut doc.file;
        if matches!(name, "gcode_edit" | "gcode_close" | "gcode_save_local") {
            check(
                number(a, "revision")? as u64 == doc.revision,
                "Stale revision",
            )?;
        }
        match name {
            "gcode_close" => {
                check(!d.dirty || a["discard"] == true, "Unsaved document")?;
                self.docs.remove(&id);
                return Ok(json!({"closed":true}));
            }
            "gcode_edit" => {
                check(
                    ["transform", "text", "edits"]
                        .iter()
                        .filter(|k| a.get(**k).is_some())
                        .count()
                        == 1,
                    "Specify one edit type",
                )?;
                match a["transform"].as_str() {
                    Some("undo" | "redo") => d.history(a["transform"] == "redo"),
                    Some(t) => d.transform(editor::blocks(&d.content.text(), t == "number")?),
                    None => {
                        let text = edit_text(a, &d.content.text())?;
                        check(
                            text.len() <= 16 * 1024 * 1024 && !text.contains('\0'),
                            "Invalid or oversized program",
                        )?;
                        d.transform(text)
                    }
                }
                doc.revision += 1;
            }
            "gcode_save_local" => {
                let path = if a.get("path").is_some() {
                    program_path(&a["path"])?
                } else {
                    d.path.clone().ok_or("Provide PC destination")?
                };
                let new = d.path.as_ref() != Some(&path) && a["overwrite"] != true;
                d.persist_document(&path, new).map_err(err)?;
                doc.remote = None;
                doc.hash = d.saved_hash();
                doc.revision += 1;
            }
            _ => (),
        }
        let text = d.content.text();
        if name == "gcode_explain" {
            let line = text
                .split('\n')
                .nth(number(a, "line")? - 1)
                .ok_or("Unknown line")?;
            return Ok(json!({"line":line,"commands":explain::describe(line,s.lib.model)}));
        }
        let (off, lim) = page(a);
        let q = a["query"].as_str().unwrap_or("").to_lowercase();
        let lines = text
            .split('\n')
            .enumerate()
            .filter(|(_, l)| l.to_lowercase().contains(&q))
            .skip(off)
            .take(lim)
            .map(|(i, l)| json!({"line":i+1,"text":l}))
            .collect::<Vec<_>>();
        Ok(
            json!({"document_id":id,"revision":doc.revision,"path":d.path,"remote":doc.remote,"source_hash":doc.hash,"dirty":d.dirty,"encoding":d.encoding(),"outline":d.outline_items(false).collect::<Vec<_>>(),"lines":lines,"line_count":text.split('\n').count()}),
        )
    }
    pub(super) fn upload_verified(&mut self, id: &str, value: &mut V) {
        if let Some(doc) = self.docs.get_mut(id)
            && doc.remote.is_some()
            && let Some(hash) = value["verified"][0]["sha256"].as_str()
        {
            doc.hash = hash.to_owned();
            doc.file.mark_uploaded();
            doc.revision += 1;
            value["revision"] = json!(doc.revision);
            value["source_hash"] = json!(doc.hash);
        }
    }
    pub(super) fn files(
        &mut self,
        s: &mut Studio,
        name: &str,
        a: &V,
        scope: &data::Scope,
        connected: impl Fn() -> bool,
    ) -> Res<V> {
        match name {
            "projects" => return project(s, a, a["action"].as_str().unwrap()),
            "project_add" => return project(s, a, "add"),
            "file_favorite" => {
                let p = local(a)?;
                if a["favorite"] == true {
                    s.lib.stars.insert(p);
                } else {
                    s.lib.stars.remove(&p);
                }
                return Ok(a.clone());
            }
            "file_list" => return list(s, a),
            "file_read" => return self.document(s, name, a),
            _ if name.starts_with("gcode_") => return self.document(s, name, a),
            _ => (),
        }
        s.lib.model.check_network()?;
        let cfg = config(&s.lib.net)?;
        if matches!(name, "file_compare" | "download") {
            let path = string(a, "remote")?;
            remote(&path)?;
            let action = if name == "download" {
                Action::Receive
            } else {
                Action::Compare
            };
            let work = Work::Read(action, path, pc(&a["local"])?, a["overwrite"] == true);
            return self.spawn(s, work, scope.clone());
        }
        check(
            s.file_permission(),
            "Operator file permission and matching endpoint required",
        )?;
        if name == "confirm" {
            let plan = self.plan.take().ok_or("No active plan")?;
            check(
                plan.token == a["token"]
                    && plan.at.elapsed() < Duration::from_secs(120)
                    && plan.scope.file_epoch == scope.file_epoch
                    && plan.scope.epoch == scope.epoch
                    && connected(),
                "Invalid token, expired plan or permissions changed",
            )?;
            check(
                plan.dir == MachineDir::Programs || a["allow_data"] == true,
                "System and ladder files require explicit allow_data",
            )?;
            check(
                plan.dir != MachineDir::System || scope.enabled(),
                "Data permission required",
            )?;
            if let Some((ref id, v)) = plan.document {
                check(
                    self.docs.get(id).is_some_and(|d| d.revision == v),
                    "Document changed",
                )?
            }
            let start = self.spawn(s, plan.op, plan.scope)?;
            if let Some((id, _)) = plan.document {
                self.running.as_mut().unwrap().args = json!({"document_id":id});
            }
            return Ok(start);
        }
        self.plan = None;
        s.mcp.data_plan = None;
        let mut document = None;
        let mut summary = json!({"operation":name,"ip":s.lib.net[0],"port":s.lib.net[1],"model":s.lib.model.name(),"expires_seconds":120});
        let (op, dir) = match name {
            "program_select_plan" => {
                let program = string(a, "program")?;
                check(
                    program != "O0000.CNC" && gskrm::program_selection::valid(&program),
                    "Invalid program",
                )?;
                let path = wire::program_path(DIR, &program).map_err(err)?;
                let _turn = crate::device::enter(cfg.address);
                Client::connect(cfg)
                    .map_err(transfer::error)?
                    .stat(&path)
                    .map_err(transfer::error)?;
                summary["program"] = json!(program);
                (Work::Select(program), MachineDir::Programs)
            }
            "files_delete_plan" => {
                let paths = a["remote_paths"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| remote(p.as_str().unwrap()))
                    .collect::<Res<Vec<_>>>()?;
                let dir = paths[0].0;
                let mut unique = HashSet::new();
                check(
                    paths
                        .iter()
                        .all(|(d, n)| *d == dir && unique.insert(n.to_ascii_lowercase())),
                    "Use unique paths in one directory",
                )?;
                check(
                    dir != MachineDir::System || scope.enabled(),
                    "Data permission required",
                )?;
                let _turn = crate::device::enter(cfg.address);
                let listing = Client::connect(cfg)
                    .map_err(transfer::error)?
                    .list(dir.path())
                    .map_err(transfer::error)?;
                let mut files = Vec::new();
                for (_, n) in paths {
                    let entry = listing
                        .iter()
                        .find(|f| f.name == n && !f.is_directory())
                        .ok_or("Missing CNC file")?;
                    files.push((n, entry.size as u64));
                }
                summary["files"] = json!(files);
                (
                    Work::Delete(deletion::Plan {
                        net: s.lib.net.clone(),
                        dir,
                        files,
                    }),
                    dir,
                )
            }
            "upload_plan" => {
                let overwrite = a["overwrite"] == true;
                let reload = a["reload"] == true;
                check(
                    ["document_id", "paths", "folder_id"]
                        .iter()
                        .filter(|k| a.get(**k).is_some())
                        .count()
                        == 1,
                    "Choose one upload source",
                )?;
                let mut writes = Vec::new();
                if let Some(id) = a["document_id"].as_str() {
                    let doc = self.docs.get(id).ok_or("Unknown document")?;
                    check(
                        number(a, "revision")? as u64 == doc.revision,
                        "Stale revision",
                    )?;
                    let target = if let Some(source) = &doc.remote {
                        check(
                            a.get("remote").is_none()
                                && a["expected_hash"] == doc.hash
                                && overwrite,
                            "CNC document requires original hash, same target and explicit overwrite",
                        )?;
                        source.clone()
                    } else {
                        string(a, "remote")?
                    };
                    let (dir, n) = remote(&target)?;
                    check(
                        dir == MachineDir::Programs && valid_name(&n),
                        "Invalid program target",
                    )?;
                    let mut tmp = NamedTempFile::new().map_err(err)?;
                    tmp.write_all(&doc.file.export_bytes().map_err(err)?)
                        .map_err(err)?;
                    let sha = transfer::hash_file(tmp.as_file_mut()).map_err(transfer::error)?;
                    writes.push(SendFile {
                        path: tmp.path().to_owned(),
                        sha,
                        target,
                        baseline: a["expected_hash"].as_str().map(str::to_owned),
                        _temp: Some(tmp),
                    });
                    document = Some((id.into(), doc.revision));
                } else {
                    only(a, "paths folder_id remote overwrite reload")?;
                    let paths = if a.get("folder_id").is_some() {
                        let id = number(a, "folder_id")?;
                        check(s.lib.folder(id).is_some(), "Unknown folder")?;
                        s.folder_programs(id)
                            .into_iter()
                            .filter(|p| {
                                p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cnc"))
                            })
                            .map(|p| pc(&json!(p)))
                            .collect::<Res<Vec<_>>>()?
                    } else {
                        a["paths"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(pc)
                            .collect::<Res<Vec<_>>>()?
                    };
                    check(
                        !paths.is_empty() && paths.len() <= 500,
                        "Expected 1..500 files",
                    )?;
                    check(
                        a.get("remote").is_none() || paths.len() == 1,
                        "Remote rename requires a single source",
                    )?;
                    for path in paths {
                        let n = basename(&path);
                        let dir = MachineDir::for_name(&n);
                        let target = if let Some(t) = a["remote"].as_str() {
                            t.to_string()
                        } else {
                            format!(
                                "{}/{}",
                                dir.path(),
                                if dir == MachineDir::Programs {
                                    n.to_ascii_uppercase()
                                } else {
                                    n.clone()
                                }
                            )
                        };
                        let (dest, filename) = remote(&target)?;
                        check(
                            if dest == MachineDir::Programs {
                                valid_name(&filename) && program_path(&json!(path)).is_ok()
                            } else {
                                dir == dest && filename == n
                            },
                            "Invalid file type or target",
                        )?;
                        let sha = transfer::hash_file(&mut fs::File::open(&path).map_err(err)?)
                            .map_err(transfer::error)?;
                        writes.push(SendFile {
                            path,
                            target,
                            sha,
                            baseline: None,
                            _temp: None,
                        })
                    }
                }
                let dir = remote(&writes[0].target)?.0;
                check(
                    dir != MachineDir::System || scope.enabled(),
                    "Data permission required",
                )?;
                check(
                    !reload || dir == MachineDir::Programs && overwrite,
                    "Reload requires program overwrite",
                )?;
                let mut seen = HashSet::new();
                for f in &writes {
                    check(
                        remote(&f.target)?.0 == dir && seen.insert(f.target.to_ascii_lowercase()),
                        "Use distinct targets in one directory",
                    )?;
                }
                summary["overwrite"] = json!(overwrite);
                summary["reload"] = json!(reload);
                summary["files"]=json!(writes.iter().map(|f|json!({"source":if let Some((id,_))=&document{json!(id)}else{json!(f.path)},"target":f.target,"sha256":f.sha,"expected_hash":f.baseline,"program":if dir==MachineDir::Programs{Preview::load(&f.path).program}else{None}})).collect::<Vec<_>>());
                (Work::Send(writes, overwrite, reload), dir)
            }
            _ => return Err("Unknown file operation".into()),
        };
        let token = random_key()?;
        summary["directory"] = json!(dir.path());
        summary["requires_allow_data"] = json!(dir != MachineDir::Programs);
        summary["token"] = json!(token);
        self.plan = Some(Plan {
            op,
            dir,
            scope: scope.clone(),
            token,
            at: Instant::now(),
            document,
        });
        Ok(summary)
    }

    fn spawn(&mut self, s: &Studio, work: Work, scope: data::Scope) -> Res<V> {
        let mut cfg = config(&s.lib.net)?;
        let start = self.start("files", json!({}))?;
        let running = self.running.as_mut().unwrap();
        let progress = running.progress.clone();
        let flag = running.cancel.clone();
        cfg.cancelled = flag.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        running.rx = Some(rx);
        let machine = format!("{} · {}:{}", s.lib.model, s.lib.net[0], s.lib.net[1]);
        crate::i18n::spawn_localized(move || {
            let mut meter = Meter::shared(progress);
            let write = !matches!(work, Work::Read(..));
            let allowed = || {
                !scope.closed.load(Ordering::SeqCst)
                    && !flag.load(Ordering::SeqCst)
                    && (!write
                        || (scope.files.load(Ordering::SeqCst) == scope.file_epoch
                            && scope.file_epoch & 1 != 0
                            && scope.epoch == scope.revision.load(Ordering::SeqCst)))
            };
            let check_active = || check(allowed(), "Cancelled or permission changed");
            let title = match &work {
                Work::Read(Action::Compare, p, ..) => {
                    format!("{} · {p}", tr("Сравнить со станком"))
                }
                Work::Read(_, p, ..) => format!("{} · {p}", tr("Скачивание со станка")),
                Work::Send(files, ..) => format!(
                    "{} · {}",
                    tr("Отправка на станок"),
                    files
                        .iter()
                        .map(|f| f.target.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                Work::Delete(plan) => format!("{} · {:?}", tr("Удалить со станка"), plan.files),
                Work::Select(p) => format!("{} · {p}", tr("Выбрать УП")),
            };
            let _turn = crate::device::enter(cfg.address);
            let run = || -> Res<V> {
                check_active()?;
                match work {
                    Work::Send(items, replace, reload) => {
                        // Check the whole batch before the first write. Each transfer also
                        // re-checks its frozen source before opening the CNC target.
                        for i in &items {
                            let hash =
                                transfer::hash_file(&mut fs::File::open(&i.path).map_err(err)?)
                                    .map_err(transfer::error)?;
                            check(hash == i.sha, "Upload source changed")?;
                        }
                        let mut done = Vec::new();
                        for i in items {
                            check_active()?;
                            let job = Job {
                                config: cfg.clone(),
                                local: i.path,
                                remote: i.target.clone(),
                                replace,
                                action: Action::Send,
                            };
                            if let Outcome::Uploaded(detail, _, sha) = job
                                .execute_guarded(
                                    Some(&i.sha),
                                    &mut meter,
                                    reload,
                                    i.baseline.as_deref(),
                                )
                                .map_err(|e| {
                                    format!(
                                        "{} · {} · {} verified",
                                        i.target,
                                        transfer::error(e),
                                        done.len()
                                    )
                                })?
                            {
                                done.push(json!({"path":i.target,"detail":detail,"sha256":sha}))
                            }
                        }
                        Ok(json!({"verified":done}))
                    }
                    Work::Read(action, remote, local, replace) => {
                        let job = Job {
                            config: cfg,
                            remote,
                            local,
                            replace,
                            action,
                        };
                        match job
                            .execute_with_reload(None, &mut meter, false)
                            .map_err(transfer::error)?
                        {
                            Outcome::Saved(path, size) => Ok(json!({"path":path,"size":size})),
                            Outcome::Info(info) => Ok(json!({"equal":true,"detail":info})),
                            _ => Err("Unexpected transfer result".into()),
                        }
                    }
                    Work::Select(program) => {
                        gskrm::program_selection::select(cfg.address, &program, &flag)
                            .map_err(err)?;
                        Ok(json!({"selected":program}))
                    }
                    Work::Delete(plan) => {
                        let mut c = Client::connect(cfg).map_err(transfer::error)?;
                        let listing = c.list(plan.dir.path()).map_err(transfer::error)?;
                        let detail = plan.execute(&listing, |path| {
                            if allowed() {
                                c.delete_file(path)
                            } else {
                                Err(gsk::Error::Cancelled)
                            }
                        })?;
                        let after = c.list(plan.dir.path()).map_err(transfer::error)?;
                        check(
                            !after
                                .iter()
                                .any(|e| plan.files.iter().any(|(n, _)| n == &e.name)),
                            "Deletion not verified",
                        )?;
                        Ok(json!({"detail":detail}))
                    }
                }
            };
            let result = run();
            workspace::record_background(Record {
                title,
                target: machine,
                date: library::now(),
                transfer: true,
                mcp: true,
                ok: result.is_ok(),
                detail: match &result {
                    Ok(v) => {
                        if let Some(rows) = v["verified"].as_array() {
                            rows.iter()
                                .filter_map(|row| row["detail"].as_str())
                                .collect::<Vec<_>>()
                                .join("\n")
                        } else if let Some(msg) = v["detail"]
                            .as_str()
                            .or(v["path"].as_str())
                            .or(v["selected"].as_str())
                        {
                            msg.to_owned()
                        } else {
                            tr("Успешно").to_string()
                        }
                    }
                    Err(e) => e.clone(),
                },
            });
            let _ = tx.send(result);
        });
        Ok(start)
    }
}
