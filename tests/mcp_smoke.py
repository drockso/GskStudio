"""Run from the repo root. Only ephemeral localhost endpoints and test data."""
import http.client
import struct
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
from cnc_fixture import Cnc
from changes_fixture import exercise_changes


async def check_sdk(port, auth):
    import httpx
    from mcp import ClientSession
    from mcp.client.streamable_http import streamable_http_client

    url = f"http://127.0.0.1:{port}/mcp/v1"
    async with httpx.AsyncClient(headers={"Authorization": auth}, trust_env=False) as http:
        async with streamable_http_client(url, http_client=http) as (rx, tx, _):
            async with ClientSession(rx, tx) as client:
                hello = await client.initialize()
                assert hello.serverInfo.name == "gsk-studio"
                assert len((await client.list_tools()).tools) == 16
                data = await client.call_tool("studio_state", {})
                assert not data.isError and json.loads(data.content[0].text)["ip"] == "127.0.0.1"
                print("Official MCP SDK handshake/list/call OK", hello.protocolVersion)


def run(host, tmp, cnc):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    (tmp / "mcp-smoke").touch()
    env = dict(os.environ, LOCALAPPDATA=str(tmp), GSK_TEST_HOME=str(tmp),
               GSK_TEST_CNC=str(cnc.port), GSK_TEST_HTTP=str(port))
    proc = subprocess.Popen([host, "--ignored", "mcp_loopback_host", "--nocapture"], env=env)
    try:
        secret = tmp / "GSK Studio" / "mcp.key"
        for _ in range(200):
            if secret.exists():
                break
            assert proc.poll() is None
            time.sleep(.025)
        auth = "Bearer " + secret.read_text()

        endpoint="/mcp/v1"
        def request(method, params=None, status=200, token=auth, origin=None, verb="POST"):
            client = http.client.HTTPConnection("127.0.0.1", port, timeout=6)
            data = dict(jsonrpc="2.0", method=method, params=params or {})
            if not method.startswith("notifications/"):
                data["id"] = 1
            headers = {"Content-Type": "application/json", "Authorization": token,
                       "Accept": "application/json, text/event-stream"}
            if origin:
                headers["Origin"] = origin
            client.request(verb, endpoint, json.dumps(data), headers)
            reply = client.getresponse()
            raw = reply.read()
            client.close()
            assert reply.status == status, (method, reply.status, raw)
            if status == 200:
                return json.loads(raw)["result"]

        def call(tool, action=None, fail=False, **kw):
            if action:
                kw["action"] = action
            r = request("tools/call", {"name": tool, "arguments": kw})
            assert r["isError"] == fail, (tool, action, r)
            return json.loads(r["content"][0]["text"])

        def wait(flag="busy", expected=False):
            for _ in range(150):
                state = call("studio_state")
                if bool(state[flag]) == expected:
                    return state
                time.sleep(.025)
            raise AssertionError(state)

        if os.environ.get("CHECK_MCP_SDK"):
            import asyncio
            asyncio.run(check_sdk(port, auth))
        request("ping", status=401, token="wrong")
        request("ping", status=403, origin="https://invalid.example")
        request("ping", status=405, verb="GET")
        assert request("initialize", {"protocolVersion": "2025-06-18"})["protocolVersion"] == "2025-06-18"
        request("notifications/initialized", status=202)
        tools = request("tools/list")["tools"]
        assert len({x["name"] for x in tools}) == len(tools) >= 16
        panel = next(t for t in tools if t["name"] == "panel")
        assert set(panel["inputSchema"]["properties"]["action"]["enum"]) == {"read", "watch", "stop", "refresh", "layout", "raw", "guide"}
        assert call("studio_state")["ip"] == "127.0.0.1"
        s = call("studio_state")
        assert s["isolated"] and not s["busy"] and not s["editor"] and s["dialog"] == "None"
        call("navigate", "cancel")
        call("settings", "width", text="projects", index=310)
        call("settings", "edit")
        call("dialog", "language", text="en")
        call("dialog", "accept")
        assert call("settings", "read")["language"] == "en"
        assert not (secret.parent / "panels.json").exists()
        assert not (secret.parent / "language.txt").exists()
        exercise_changes(host, env, tmp, call, wait)
        for name in ("panel","dashboard","macros"):
            guide=call(name,"guide")
            assert "0780" in str(guide) and guide["gskrm_port"]==6000
        guides=set()
        for lang in ("ru","de","fr","es","zh-CN","en"):
            call("settings","edit")
            call("dialog","language",text=lang)
            call("dialog","accept")
            assert call("settings","read")["language"]==lang
            guides.add(call("panel","guide")["instructions"][1])
        assert len(guides)==6
        assert not (secret.parent / "language.txt").exists()
        call("projects", "create", id=0, text="Loopback", flag=True)
        project = call("projects", "list")["folders"][0]["id"]
        call("editor", "new")
        call("editor", "set_text", text="O0001\n(TEST)\nM30")
        assert call("editor", "read")["document"]["lines"][0][1] == "O0001"
        path = tmp / "O0001.CNC"
        call("editor", "save_as", path=str(path))
        assert call("editor", "copy_path")["path"] == str(path)
        call("editor", "save_as", path=str(path), fail=True)
        assert not call("studio_state")["cnc_write_allowed"]
        call("editor", "prepare_send", fail=True)
        permission = tmp / "allow-write"
        permission.touch()
        wait("cnc_write_allowed", True)
        call("editor", "prepare_send")
        call("transfer_plan", reload=True, fail=True)
        stale = call("transfer_plan", overwrite=True, reload=True)
        assert stale["plan"]["reload"]
        permission.unlink()
        wait("cnc_write_allowed")
        call("confirm_send", token=stale["token"], fail=True)
        permission.touch()
        wait("cnc_write_allowed", True)
        call("confirm_send", token=stale["token"], fail=True)
        plan = call("transfer_plan", overwrite=True)
        assert not plan["plan"]["reload"]
        assert not cnc.requests
        call("dialog", "accept", fail=True)
        assert not cnc.requests
        call("confirm_send", token=plan["token"])
        state = wait()
        assert state["last_record"]["ok"], state
        assert cnc.files["/user/NCPROG/O0001.CNC"] == path.read_bytes()
        call("confirm_send", token=plan["token"], fail=True)
        call("dialog", "dismiss")
        call("editor", "leave")
        call("projects", "add", id=project, path=str(path))
        second = tmp / "O0002.CNC"
        second.write_bytes(b"O0002\nM30")
        call("projects", "add", id=project, path=str(second))
        call("projects", "prepare_folder", id=project)
        wait("batch_ready", True)
        plan = call("transfer_plan", overwrite=True)
        assert len(plan["plan"]["files"]) == 2, plan
        before = len(cnc.requests)
        second.write_bytes(b"O0002\nM02")
        call("confirm_send", token=plan["token"])
        assert not wait()["last_record"]["ok"]
        assert before == len(cnc.requests)
        call("dialog", "dismiss")
        call("projects", "prepare_folder", id=project)
        wait("batch_ready", True)
        plan = call("transfer_plan", overwrite=True)
        call("confirm_send", token=plan["token"])
        state = wait()
        assert state["last_record"]["ok"], state
        call("dialog", "dismiss")
        call("navigate", "machine")
        call("cnc_files", "refresh")
        wait()
        assert len(call("files", "list")["items"]) == 2
        call("files", "select", index=0)
        dest = tmp / "copy.cnc"
        call("cnc_files", "download", path=str(dest))
        assert wait()["last_record"]["ok"]
        assert dest.read_bytes() in (path.read_bytes(), second.read_bytes())
        call("dialog", "dismiss")
        call("navigate", "machine")
        permission.unlink()
        wait("cnc_write_allowed")
        by_name = tmp / "named.cnc"
        call("cnc_files", "download", path=str(by_name), text="O0002.CNC")
        assert wait()["last_record"]["ok"]
        assert by_name.read_bytes() == second.read_bytes()
        call("dialog", "dismiss")
        call("navigate", "machine")
        call("files","select_all")
        assert call("studio_state")["selection_count"] == 2
        call("cnc_files","prepare_delete",fail=True)
        permission.touch()
        wait("cnc_write_allowed",True)
        plan=call("cnc_files","prepare_delete")
        call("files","select",index=0)
        call("cnc_files","confirm",token=plan["token"],fail=True)
        assert len(cnc.files)==2
        plan=call("cnc_files","prepare_select")
        assert plan["plan"]["target"]=="O0001.CNC"
        from changes_fixture import RM
        import threading
        with RM() as rm:
            th=threading.Thread(target=rm.serve_forever,daemon=True)
            th.start()
            try:
                call("cnc_files","confirm",token=plan["token"])
                assert wait()["last_record"]["ok"] and rm.program==b"O0001.CNC" and not rm.errors
                call("cnc_files","confirm",token=plan["token"],fail=True)
            finally:
                rm.shutdown()
                th.join()
        assert not call("studio_state")["editor"]
        call("files","select_all")
        plan=call("cnc_files","prepare_delete")
        assert len(plan["plan"]["files"])==2
        call("cnc_files","confirm",token=plan["token"])
        assert wait()["last_record"]["ok"] and not cnc.files
        call("dialog","dismiss")
        permission.unlink()
        wait("cnc_write_allowed")
        call("cnc_files", "system")
        system = tmp / "PARAM.PAR"
        system.write_bytes(b"synthetic fixture")
        call("cnc_files", "prepare_upload", path=str(system), fail=True)
        permission.touch()
        wait("cnc_write_allowed", True)
        call("cnc_files", "prepare_upload", path=str(system))
        plan = call("transfer_plan")
        assert plan["plan"]["requires_allow_data"]
        call("confirm_send", token=plan["token"], allow_data=True, fail=True)
        plan = call("transfer_plan")
        before = len(cnc.requests)
        call("confirm_send", token=plan["token"], fail=True)
        assert before == len(cnc.requests)
        call("dialog", "dismiss")
        call("navigate", "parameters")
        assert call("parameters", "guide", limit=1)[0]["model"] == "980MDi"
        call("navigate", "macros")
        assert not call("macros", "read")["busy"]
        call("settings", "edit", value="980MDi")
        assert call("dialog", "read")["settings_draft"]["model"] == "980MDi"
        call("dialog", "dismiss")
        endpoint="/mcp"
        request("ping", status=401, token="wrong")
        schemas = {tool["name"]: tool["inputSchema"]["properties"] for tool in request("tools/list")["tools"]}
        names = set(schemas)
        assert set(schemas["cnc_read"]["bank"]["enum"]) == {"K","D","T","C"}
        assert "plc_parameters" in schemas["cnc_read"]["kind"]["enum"]
        assert "plc_parameters" not in schemas["change_plan"]["kind"]["enum"]
        assert "plc_bit" in schemas["change_plan"]["kind"]["enum"]
        assert {"servo","servo_backups"} <= set(schemas["cnc_read"]["kind"]["enum"])
        assert "servo" not in schemas["change_plan"]["kind"]["enum"]
        assert call("capabilities")["supported_operations"]["servo"]
        call("cnc_read",kind="servo",number=1,fail=True)
        assert {"cnc_read","upload_plan","confirm","history_list"} <= names
        assert not {"navigate","dialog","studio_state","editor","dashboard"} & names
        assert call("capabilities")["api"]==2
        assert call("parameter_lookup",query="0701")["rows"][0]["number"]=="0701"
        result = call("parameter_lookup", query="P0701.3")
        assert result["total"] == 1
        bit = result["rows"][0]
        assert bit["number"] == "0701" and bit["bit"] == 3 and bit["code"] == "MODBUS"
        assert "Modbus TCP" in bit["description"]
        assert call("parameter_lookup", query="P0701.7")["total"] == 0
        assert not call("projects","list")["projects"]
        pid=call("projects","create",name="v2")["projects"][0]["id"]
        call("project_add",project_id=pid,path=str(path))
        assert call("file_list",location="pc",project_id=pid)["total"]==1
        doc=call("file_read",location="pc",path=str(path))
        ref=dict(document_id=doc["document_id"],revision=doc["revision"])
        draft=call("gcode_edit",**ref,edits=[dict(**{"from":2,"to":2},text="(EDITED)")])
        assert draft["revision"]==2
        call("gcode_edit",**ref,text="stale",fail=True)
        assert call("gcode_search",document_id=doc["document_id"],query="edited")["lines"]
        saved=tmp/"O0078.CNC"
        ref["revision"]=2
        call("gcode_save_local",**ref,path=str(saved))
        assert b"EDITED" in saved.read_bytes()
        def job(start,expect="completed"):
            for _ in range(160):
                state=call("job_status",job_id=start["job_id"])
                if state["state"] not in ("running","cancelling"):
                    assert state["state"]==expect,state
                    return state.get("result")
                time.sleep(.025)
            raise AssertionError(state)
        def confirm(plan,expect="completed"):
            return job(call("confirm",token=plan["token"]),expect)
        call("upload_plan",paths=[str(system)],fail=True)
        plan=call("upload_plan",paths=[str(saved)])
        permission.unlink()
        for _ in range(120):
            if not call("capabilities")["permissions"]["files"]:
                break
            time.sleep(.025)
        permission.touch()
        for _ in range(120):
            if call("capabilities")["permissions"]["files"]:
                break
            time.sleep(.025)
        call("confirm",token=plan["token"],fail=True)
        plan=call("upload_plan",paths=[str(saved)])
        saved.write_bytes(b"O0078\n(NEW)\nM30")
        confirm(plan,"failed")
        plan=call("upload_plan",paths=[str(saved)])
        confirm(plan)
        call("confirm",token=plan["token"],fail=True)
        target="/user/NCPROG/O0078.CNC"
        assert cnc.files[target]==saved.read_bytes()
        assert call("file_list",location="cnc",query="0078")["total"]==1
        job(call("file_compare",local=str(saved),remote=target))
        job(call("download",remote=target,local=str(tmp/"copy-v2.CNC")))
        assert (tmp/"copy-v2.CNC").read_bytes()==saved.read_bytes()
        job(call("download",remote=target,local=str(tmp/"copy-v2.CNC")),"failed")
        remote=call("file_read",location="cnc",path=target)
        remote=call("gcode_edit",document_id=remote["document_id"],revision=1,text="O0078\n(V2)\nM30")
        upload=dict(document_id=remote["document_id"],revision=remote["revision"],overwrite=True,expected_hash=remote["source_hash"])
        stale=call("upload_plan",**upload)
        cnc.files[target]=b"O0078\n(OTHER)\nM30"
        confirm(stale,"failed")
        assert b"OTHER" in cnc.files[target]
        cnc.files[target]=saved.read_bytes()
        verified=confirm(call("upload_plan",**upload))
        assert verified["revision"]==3
        assert b"(V2)" in cnc.files[target]
        reread=call("gcode_read",document_id=remote["document_id"])
        assert not reread["dirty"] and reread["source_hash"]==verified["source_hash"]
        call("gcode_close",document_id=remote["document_id"],revision=3)
        confirm(call("files_delete_plan",remote_paths=[target]))
        assert target not in cnc.files
        assert call("history_list",kind="transfer",source="mcp",file="0078")["total"]>0
        with RM() as rm:
            th=threading.Thread(target=rm.serve_forever,daemon=True)
            th.start()
            try:
                macros=job(call("cnc_read",kind="macro",protocol="gskrm",**{"from":500,"to":500}))
                assert macros["values"][0]["number"]==500 and macros["values"][0]["value"]==2.5
                plc = dict(kind="plc_parameters", bank="K")
                active = "/user/LDFILE/RUN.LD2"
                table = bytes([1, 1, 0, 1, 11, 0, 6, 0xcb, 3]) + bytes(v ^ 255 for v in b"ABC") + bytes([4]) + bytes(v ^ 255 for v in b"Test")
                end = 56 + len(table)
                header = struct.pack("<14I", 0xeee1, 0x10004, 56, end, 0, 56, 56, end, 0, 0, 0, 0, 0, 0)
                cnc.files[active] = header + table + bytes(4000)
                cnc.faults["active_ladder"] = active
                before = len(cnc.requests)
                bits = call("cnc_read", **plc)
                reads = [r for r in cnc.requests[before:] if r[3] == 2]
                assert sum(struct.unpack_from("<H", r, 6)[0] for r in reads) == end
                assert bits["active_ladder"] == active
                assert bits["rows"][11]["bits"] == [dict(bit=6, value=1, code="ABC", description="Test")]
                assert not cnc.handles
                assert bits["source"] == "GSKRM" and bits["total"] == 80
                assert bits["rows"][11]["address"] == "K0011" and bits["rows"][11]["bits_7_to_0"] == "01100000"
                assert bits["rows"][-1]["value"] == 0
                del cnc.faults["active_ladder"]
                del cnc.files[active]
                fallback = call("cnc_read", **plc)
                assert fallback["ladder_error"] and "active_ladder" not in fallback
                assert "bits" not in fallback["rows"][11] and fallback["rows"][11]["value"] == 96
                subset = call("cnc_read", **plc, **{"from": 12, "to": 15, "nonzero": True})
                assert subset["total"] == 1 and subset["rows"][0]["value"] == 128
                call("cnc_read", **plc, to=80, fail=True)
                call("cnc_read", kind="plc_parameters", fail=True)
                call("cnc_read", **plc, number=1, fail=True)
                assert call("capabilities")["supported_operations"]["plc_parameters"]
                param=dict(kind="parameter",number=777,axis=2)
                assert call("cnc_read",**param)["bits_7_to_0"]=="00000111"
                assert call("cnc_read",kind="pitch",index=2)["current"]==42
                for i, value in enumerate([102.25, -0.125, 1.5, 0.0625]):
                    rm.tools[bytes([0, 3, 0, i // 2, i % 2])] = struct.pack("<f", value)
                offsets=call("cnc_read",kind="tool_offset",number=3)
                assert "radius_wear" in offsets
                table = call("cnc_read", kind="tool_offset")
                assert table["total"] == 32
                assert [r["number"] for r in table["rows"]] == list(range(1,33))
                for key in ["length", "length_wear", "radius", "radius_wear"]:
                    assert table["rows"][2][key] == offsets[key]
                assert table["rows"][2]["length_wear"] == "-0.125"
                assert table["rows"][2]["radius_wear"] == "0.0625"
                assert table["rows"][-1]["length"] == "0"
                # Real 980MDi reports 33, rejects H33 and accepts H1..32.
                rm.offset_count = 33
                rm.offset_error = bytes([0, 33, 0, 0, 0])
                bounded = call("cnc_read", kind="tool_offset")
                assert bounded["total"] == 32 and bounded["rows"][-1]["number"] == 32
                call("cnc_read", kind="tool_offset", number=33, fail=True)
                rm.offset_error = bytes([0, 2, 0, 0, 0])
                call("cnc_read", kind="tool_offset", fail=True)
                rm.offset_count = 2
                rm.offset_error = bytes([0, 2, 0, 0, 1])
                call("cnc_read", kind="tool_offset", fail=True)
                rm.offset_count, rm.offset_error = 32, None
                life = call("cnc_read", kind="tool_life", group=2)
                assert life["total"] == 3
                assert [row["used"] for row in life["rows"]] == ["11", "22", "33"]
                assert all(row["group"] == 2 for row in life["rows"])
                k = dict(kind="plc_bit", number=11, bit=0, value="1")
                def allow_plc(on):
                    flag = tmp / "allow-plc"
                    flag.touch() if on else flag.unlink()
                    for _ in range(120):
                        if call("capabilities")["permissions"]["plc"] == on:
                            return
                        time.sleep(.025)
                    raise AssertionError("PLC policy not applied")
                assert not call("capabilities")["permissions"]["plc"]
                call("change_plan",**k,fail=True)
                allow_plc(True)
                for bad in [dict(number=9),dict(number=80),dict(value="2"),dict(axis=1)]:
                    call("change_plan",**(k | bad),fail=True)
                stale = call("change_plan",**k)
                allow_plc(False)
                allow_plc(True)
                call("confirm",token=stale["token"],fail=True)
                count = len(rm.writes)
                stale = call("change_plan",**k)
                rm.k11 ^= 2
                call("confirm",token=stale["token"],fail=True)
                rm.k11 = 96
                for reason in ["running", "alarm", "access", "emergency"]:
                    plan = call("change_plan",**k)
                    rm.fault = reason
                    call("confirm",token=plan["token"],fail=True)
                    rm.fault = None
                assert len(rm.writes) == count
                plan = call("change_plan",**k)
                assert (plan["raw_before"], plan["raw_expected"]) == (96,97)
                checked = confirm(plan)
                assert rm.k11 == 97 and checked["raw_observed"] == "97"
                assert checked["source"] == "MCP" and checked["status"] == "verified"
                call("confirm",token=plan["token"],fail=True)
                for reason in ["lost","adjacent"]:
                    rm.k11 = 96
                    plan = call("change_plan",**k)
                    rm.fault = reason
                    err = call("confirm",token=plan["token"],fail=True)
                    assert ("unconfirmed" if reason == "lost" else "mismatch") in str(err), err
                    rm.fault = None
                assert len(rm.writes) == count+3 and not rm.errors
                allow_plc(False)
                call("change_plan",**param,bit=3,value="1",fail=True)
                (tmp/"allow-data").touch()
                for _ in range(120):
                    if call("capabilities")["permissions"]["data"]:
                        break
                    time.sleep(.025)
                call("change_plan",**k,fail=True)
                change=call("change_plan",**param,bit=3,value="1")
                confirm(change)
                assert rm.param==15
                call("confirm",token=change["token"],fail=True)
                assert call("history_list",kind="change",source="mcp",number=777)["total"]>0
            finally:
                rm.shutdown()
                th.join()
        call("projects","unlink",project_id=pid,path=str(path))
        assert path.exists() and not call("file_list",location="pc",project_id=pid)["total"]
        assert not cnc.errors
        print("MCP v2 OK:",len(names),"tools, job tracking, revisions, stale sources, permission epochs, audit")
        print("MCP OK:",len(tools),"tools, authenticated HTTP, editor, projects, single and batch upload, readback and download")
    finally:
        (tmp / "done").touch()
        assert proc.wait(timeout=8) == 0


if __name__ == "__main__":
    build = subprocess.check_output(["cargo","test","--release","--offline","--locked","--bin","gsk-studio","--no-run","--message-format=json"])
    host = next(o["executable"] for o in map(json.loads,build.splitlines()) if o.get("executable"))
    with tempfile.TemporaryDirectory() as d, Cnc() as fixture:
        run(host, Path(d), fixture)
