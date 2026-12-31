"""Run from the repo root. Only ephemeral localhost endpoints and test data."""
import http.client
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

    url = f"http://127.0.0.1:{port}/mcp"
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

        def request(method, params=None, status=200, token=auth, origin=None, verb="POST"):
            client = http.client.HTTPConnection("127.0.0.1", port, timeout=6)
            data = dict(jsonrpc="2.0", method=method, params=params or {})
            if not method.startswith("notifications/"):
                data["id"] = 1
            headers = {"Content-Type": "application/json", "Authorization": token,
                       "Accept": "application/json, text/event-stream"}
            if origin:
                headers["Origin"] = origin
            client.request(verb, "/mcp", json.dumps(data), headers)
            reply = client.getresponse()
            raw = reply.read()
            client.close()
            assert reply.status == status, (method, reply.status, raw)
            if status == 200:
                return json.loads(raw)["result"]

        def call(name, action=None, fail=False, **kw):
            if action:
                kw["action"] = action
            r = request("tools/call", {"name": name, "arguments": kw})
            assert r["isError"] == fail, (name, action, r)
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
        assert not cnc.errors
        print("MCP OK:",len(tools),"tools, authenticated HTTP, editor, projects, single and batch upload, readback and download")
    finally:
        (tmp / "done").touch()
        assert proc.wait(timeout=8) == 0


if __name__ == "__main__":
    build = subprocess.check_output(["cargo","test","--release","--offline","--locked","--bin","gsk-studio","--no-run","--message-format=json"])
    host = next(o["executable"] for o in map(json.loads,build.splitlines()) if o.get("executable"))
    with tempfile.TemporaryDirectory() as d, Cnc() as fixture:
        run(host, Path(d), fixture)
