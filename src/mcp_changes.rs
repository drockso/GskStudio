//! This code runs on the MCP actor, never the operator's UI thread.
use super::*;
use crate::{
    changes::{self, Origin, Review, Status},
    gskrm::data::{Kind, Target},
};
use std::sync::atomic::AtomicU64;
#[derive(Clone)]
pub(crate) struct Scope {
    pub ip: String,
    pub port: String,
    pub files: Arc<AtomicU64>,
    pub file_epoch: u64,
    pub plc_revision: Arc<AtomicU64>,
    pub plc_epoch: u64,
    pub revision: Arc<AtomicU64>,
    pub closed: Arc<AtomicBool>,
    pub epoch: u64,
}
impl Scope {
    pub fn plc_enabled(&self) -> bool {
        self.plc_epoch & 1 != 0
            && !self.closed.load(Ordering::SeqCst)
            && self.plc_epoch == self.plc_revision.load(Ordering::SeqCst)
    }
    fn permits(&self, plc: bool) -> bool {
        if plc { self.plc_enabled() } else { self.enabled() }
    }
    fn version(&self, plc: bool) -> u64 {
        if plc { self.plc_epoch } else { self.epoch }
    }
    pub fn enabled(&self) -> bool {
        self.epoch & 1 != 0
            && !self.closed.load(Ordering::SeqCst)
            && self.epoch == self.revision.load(Ordering::SeqCst)
    }
}
pub(crate) struct PendingData {
    token: String,
    plan: Review,
    epoch: u64,
}
fn address(a: &V) -> Res<Target> {
    let kind: Kind =
        serde_json::from_value(a["function"].clone()).map_err(|_| "Invalid or missing function")?;
    let kind = if kind == Kind::SetParamBitValue && a["action"] == "read" && a.get("bit").is_none()
    {
        Kind::SetParamValue
    } else {
        kind
    };
    let index = u16::try_from(number(a, "index")?).map_err(|_| "Invalid index")?;
    let small = |key: &str| -> Res<Option<u8>> {
        if a.get(key).is_none() {
            return Ok(None);
        }
        Ok(Some(
            u8::try_from(number(a, key)?).map_err(|_| format!("Invalid {key}"))?,
        ))
    };
    let t = Target {
        kind,
        index,
        axis: small("axis")?,
        bit: small("bit")?,
    };
    t.validate().map_err(|e| e.to_string())?;
    Ok(t)
}
impl Studio {
    pub(crate) fn data_tool(&mut self, a: &V, connected: impl Fn() -> bool) -> Res<V> {
        let action = string(a, "action")?;
        let keys = |allowed: &[&str]| -> Res<()> {
            check(
                a.as_object()
                    .unwrap()
                    .keys()
                    .all(|k| k == "action" || allowed.contains(&k.as_str())),
                "Unexpected arguments for this action",
            )
        };
        match action.as_str() {
            "list" => {
                keys(&[])?;
                return Ok(
                    json!({"functions":Kind::ALL,"ttl_seconds":changes::TTL,"data_write_allowed":self.lib.mcp_data_write,"port":6000}),
                );
            }
            "history" => {
                keys(&["offset", "limit", "source"])?;
                let offset = a["offset"].as_u64().unwrap_or(0) as usize;
                let limit = a["limit"].as_u64().unwrap_or(50).min(500) as usize;
                let filter = match a["source"].as_str() {
                    None => None,
                    Some("GUI") => Some(Origin::GUI),
                    Some("MCP") => Some(Origin::MCP),
                    _ => return Err("Expected GUI or MCP".into()),
                };
                let data = changes::history()?
                    .into_iter()
                    .filter(|r| filter.is_none_or(|f| r.source == f))
                    .collect::<Vec<_>>();
                return Ok(
                    json!({"total":data.len(),"rows":data.iter().skip(offset).take(limit).collect::<Vec<_>>() }),
                );
            }
            "read" | "prepare" | "confirm" => (),
            _ => return Err("Invalid cnc_changes action".into()),
        }
        check(
            self.busy.is_none()
                && !self.macros.busy
                && !self.dashboard.busy
                && !self.cnc_panel.busy
                && !self.dashboard.watch
                && !self.cnc_panel.watch,
            "Finish active transfer or monitoring first",
        )?;
        let ip = config(&self.lib.net)?.address;
        let scope = self.mcp.data_scope.as_ref();
        let plc = if action == "confirm" {
            self.mcp.data_plan.as_ref().is_some_and(|p| p.plan.change.target.kind == Kind::SetPlcData)
        } else {
            address(a)?.kind == Kind::SetPlcData
        };
        if action != "read" {
            let allowed = if plc { self.lib.mcp_plc_write } else { self.lib.mcp_data_write };
            check(
                self.headless && allowed
                    && scope.is_some_and(|p| p.permits(plc) && p.ip == self.lib.net[0]),
                if plc { "PLC writes disabled or target differs from operator settings" }
                else { "CNC data writes disabled or target differs from operator settings" },
            )?;
        }
        if action == "confirm" {
            keys(&["token"])?;
            let token = string(a, "token")?;
            let pending = self.mcp.data_plan.take().ok_or("No pending data change")?;
            let scope = scope.unwrap();
            check(
                pending.token == token
                    && pending.epoch == scope.version(plc)
                    && pending.plan.sample.ip == ip,
                "Invalid token or changed connection",
            )?;
            let started = Instant::now();
            let row = changes::commit(pending.plan, self.lib.model, Origin::MCP, || {
                connected() && scope.permits(plc) && started.elapsed() < Duration::from_secs(24)
            })?;
            if row.status != Status::Verified {
                return Err(format!(
                    "CNC write not verified. Check history before retrying. {}",
                    json!(row)
                ));
            }
            return Ok(json!(row));
        }
        if action == "read" {
            keys(&["function", "index", "axis", "bit"])?
        } else {
            self.mcp.data_plan = None;
            keys(&["function", "index", "axis", "bit", "value"])?;
        }
        let target = address(a)?;
        let text = if action == "prepare" && target.kind != Kind::SetMacroEmpty {
            string(a, "value")?
        } else {
            check(a.get("value").is_none(), "Omit value when clearing")?;
            String::new()
        };
        if action == "prepare" {
            target.parse_value(&text).map_err(|e| e.to_string())?;
        }
        let sample = changes::inspect(ip, self.lib.model, target)?;
        if action == "read" {
            let mut result = json!({"target":target,"ip":ip,"model":sample.model,"raw":sample.raw,"current":target.visible(sample.raw)});
            if target.kind.parameter()
                && let crate::gskrm::data::Scalar::Integer(v) = sample.raw
            {
                result["bits_7_to_0"] = json!(format!("{:08b}", v as u8));
            }
            return Ok(result);
        }
        let plan = sample.review(&text)?;
        check(
            scope.is_some_and(|s| s.permits(plc)) && connected(),
            "Permission revoked or client disconnected",
        )?;
        let token = random_key()?;
        let epoch = scope.unwrap().version(plc);
        let result = json!({"ip":ip,"model":sample.model,"port":6000,"change":plan.change,"raw_before":sample.raw,"raw_expected":plan.change.expected(),"token":token,"expires_seconds":changes::TTL});
        self.mcp.data_plan = Some(PendingData { token, plan, epoch });
        Ok(result)
    }
}
