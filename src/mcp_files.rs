use super::*;
impl Studio {
    pub(super) fn file_permission(&self) -> bool {
        self.headless
            && self.lib.mcp_cnc_write
            && self.mcp.data_scope.as_ref().is_some_and(|s| {
                s.ip == self.lib.net[0]
                    && s.port == self.lib.net[1]
                    && !s.closed.load(Ordering::SeqCst)
                    && s.files.load(Ordering::SeqCst) == s.file_epoch
                    && s.file_epoch & 1 != 0
            })
    }
    fn cnc_plan(&self, op: &str) -> Res<V> {
        check(
            self.file_permission(),
            "File permission and operator endpoint required",
        )?;
        check(
            self.modal == Dialog::None
                && !self.editor.active
                && self.page == Page::Machine
                && self.remote.is_some(),
            "Select files on the machine",
        )?;
        let mut plan = json!({"operation":op,"ip":self.lib.net[0],"port":self.lib.net[1],"model":self.lib.model,"directory":self.machine_dir.path()});
        let selection = self.deletion_plan().ok_or("Select files first")?;
        plan["files"] = json!(selection.files);
        match op {
            "prepare_select" => {
                let f = self.selected().ok_or("Select a program")?;
                check(
                    self.machine_dir == MachineDir::Programs
                        && selection.files.len() == 1
                        && selection.files[0].0 == f.name
                        && f.name != "O0000.CNC"
                        && gskrm::program_selection::valid(&f.name),
                    "Select one valid program",
                )?;
                plan["target"] = json!(f.name);
            }
            "prepare_delete" => {
                if selection.dir == MachineDir::System {
                    check(
                        self.lib.mcp_data_write
                            && self.mcp.data_scope.as_ref().is_some_and(|s| s.enabled()),
                        "NCDATA requires CNC data write permission",
                    )?;
                }
                plan["requires_allow_data"] = json!(selection.dir != MachineDir::Programs);
            }
            _ => return Err("Invalid operation".into()),
        }
        Ok(plan)
    }
    pub(super) fn cnc_action(
        &mut self,
        op: &str,
        a: &V,
        tasks: &mut Vec<Task<Msg>>,
        connected: impl Fn() -> bool,
    ) -> Res<V> {
        if op != "confirm" {
            self.mcp.pending = None;
            let plan = self.cnc_plan(op)?;
            let token = random_key()?;
            self.mcp.pending = Some(Pending {
                token: token.clone(),
                plan: plan.clone(),
                at: Instant::now(),
            });
            return Ok(json!({"plan":plan,"token":token,"expires_seconds":120}));
        }
        let pending = self.mcp.pending.take().ok_or("No pending action")?;
        check(
            connected()
                && pending.token == string(a, "token")?
                && pending.at.elapsed() < Duration::from_secs(120),
            "Invalid or expired confirmation",
        )?;
        let operation = string(&pending.plan, "operation")?;
        check(
            self.cnc_plan(&operation)? == pending.plan,
            "Selection changed",
        )?;
        match operation.as_str() {
            "prepare_select" => tasks.push(self.program_action(true)),
            "prepare_delete" => {
                check(
                    pending.plan["requires_allow_data"] != true || a["allow_data"] == true,
                    "Explicit allow_data required",
                )?;
                let _ = self.ask_delete(None);
                self.confirm_data = a["allow_data"] == true;
                tasks.push(self.delete_confirmed());
            }
            _ => return Err("Invalid operation".into()),
        }
        check(
            self.busy.is_some(),
            "Action did not start. Check studio_state",
        )?;
        Ok(self.tool_state())
    }
}
