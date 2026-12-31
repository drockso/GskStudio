//! Serializers shared by the task API and compatibility endpoint.
use super::*;
impl Studio {
    pub(super) fn panel_report(&self) -> Res<V> {
        let p = &self.cnc_panel;
        let frame=p.sample.as_ref().map(|s|{
                            let v=&s.data;
                            let signals=p.mapped().into_iter().map(|key| json!({
                                "name":key.name,
                                "x":key.x.map(|b| b.address('X')), "input":key.x.map(|b|b.on(&v.x)),
                                "y":key.y.map(|b| b.address('Y')), "lamp":key.y.map(|b|b.on(&v.y))
                            })).collect::<Vec<_>>();
                            json!({"at":s.at,"age_ms":s.received.elapsed().as_millis(),"interval_ms":s.interval.map(|t|t.as_millis()),
                                "mode":dashboard::mode_label(v.mode),"state":dashboard::state_label(v.state),
                                "x0_127":&v.x[..],"y0_127":&v.y[..],
                                "x18_29":&v.x[18..30],"y18_29":&v.y[18..30],"signals":signals})
                        });
        Ok(
            json!({"read_only":true,"raw":p.raw,"busy":p.busy,"watch":p.watch,"stale":p.stale(),"error":p.error,
                            "target_ms":dashboard::REFRESH.as_millis(),"layout":p.layout(),"sample":frame,"changes":p.changes}),
        )
    }
    pub(super) fn dashboard_report(&self, off: usize, lim: usize) -> Res<V> {
        let d = &self.dashboard;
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
        Ok(
            json!({"history_loaded":d.log_sample.as_ref().map(|x|x.data.log.len()),"history_at":d.log_sample.as_ref().map(|x|&x.at),"history_progress":d.log_progress,"busy":d.busy,"watch":d.watch,"target_ms":dashboard::REFRESH.as_millis(),"error":d.error,"answer":d.answer,"sample":sample,"trends":d.points,"work_offsets_g54_through_g59":d.work.as_deref()}),
        )
    }
    pub(super) fn macros_report(&self, off: usize, lim: usize) -> Res<V> {
        let m = &self.macros;
        let range = m.range(self.lib.macro_modbus);
        let values = m.result.as_ref().and_then(|v| v.as_ref().ok());
        let rows = values.map(|(_, v)| v).unwrap_or(&m.partial);
        let (lo, hi) = range.unwrap_or((1, 0));
        Ok(
            json!({"busy":m.busy,"protocol":if self.lib.macro_modbus{"modbus"}else{"gskrm"},"range":range,"received":rows.len(),"model":values.map(|v|&v.0),"error":m.result.as_ref().and_then(|r|r.as_ref().err()),
 "values":macros::ids(lo,hi).zip(rows).filter(|(_,r)| !m.hide_empty || !matches!(r,Ok(None))).skip(off).take(lim).map(|(n,r)|json!({"number":n,"value":r.as_ref().ok(),"error":r.as_ref().err()})).collect::<Vec<_>>() }),
        )
    }
    pub(super) fn snapshot_report(&self) -> Res<V> {
        let d = &self.nc;
        let (n, rows) = d.filtered();
        Ok(
            json!({"history":d.history,"selected":d.selected,"file":d.local,"compare":d.compare,"kind":d.kind,"kinds":self.lib.model.files(),"availability":d.availability,"query":d.query,"raw":d.raw,"nonzero":d.nonzero,"labelled":d.labelled,"group":d.group,"groups":nc::GROUPS,"page":d.page,"page_size":nc::PAGE,"total":n,"warning":d.warning,"rows":rows.iter().map(|r|json!({"id":r.id,"description":r.label,"value":r.value,"old":r.old})).collect::<Vec<_>>() }),
        )
    }
}
