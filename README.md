# GSK Studio

**English** · [Русский](README.ru.md)

GSK Studio is a Windows x64 desktop app for editing G-code, transferring files over Ethernet and monitoring GSK CNC controllers. Open a program from SolidCAM, review it, send it to the controller and verify the copy against the original.

**[Download the Windows x64 installer](https://github.com/drockso/GskStudio/releases/latest)** · [Connect a CNC](#connect-a-cnc) · [Set up SolidCAM](#g-code-editor-and-solidcam) · [Connect an MCP client](#mcp-server) · [Build from source](#build-from-source)

![GSK Studio showing a CNC dashboard with sample data](docs/overview-en.png)

## Quick start

1. Download `GskStudio-…-x64.msi` from the latest release and run it. The installer adds **GSK Studio** to the Start menu for the current Windows user.
2. To work offline, open a local program in the editor or add a project folder. To connect over Ethernet, select your controller model in **Settings** and enter its IP address and port.
3. Open **Files → On CNC** and request the program list. For live data, open **Monitoring → Overview**. Select **Enable GSKRM** to see the connection instructions.

> **Before writing to a CNC**, verify the controller address, the selected program and your backup. Saving a tab marked **CNC** sends the changes to the controller. MCP clients have separate write permissions.

## Compatibility

The GSK980MDi is the primary controller used for hardware testing. Studio includes [parameter guides for seven models](docs/parameter-guides.ru.md) (in Russian). Available operations depend on the controller firmware and enabled network services. The X/Y signal panel supports the 980MDi and 980MDi-H. The GR-L reference describes PA parameters. Studio cannot yet read or write internal drive settings directly.

GSK Studio is an independent project built with Rust and Iced. The interface is available in English, Russian, German, Spanish, French and Chinese.

## Workspaces

| Workspace | What you can do |
| --- | --- |
| Files | Switch between the PC and the CNC while keeping the project tree visible. The star next to **On CNC** toggles **Favorites only**. The counter shows how many matches remain. Turn the filter off to keep your search. |
| Editor | Work with local documents and CNC programs. **Ctrl+S** saves to the original location. **Ctrl+Space** opens the transfer dialog for a saved local file. |
| Monitoring | View status, alarms, diagnostics and PLC registers. On the 980MDi, the CNC panel follows Overview. Switching tabs stops the current poll. |
| Setup | Look up CNC and PLC parameters, inspect servo information, work with macros, tool offsets and pitch compensation, and compare NCDATA snapshots. |
| Journal | Filter by date, controller, text, result or source (GUI or MCP). Clearing routine operations preserves the CNC write audit trail. |

Settings covers the connection and interface and links to the MCP server. A green dot in the lower left indicates that the server is running.

## Connect a CNC

Select the model and enter the CNC address and port in Settings. The 980MDi uses the 980MDc network profile. Before the first transfer, check the address and program contents. **Setup → Snapshots → Take snapshot** reads files from `/user/NCDATA` and stores them locally. Saved values may differ from live readings.

Studio stores settings, logs, program references and snapshots in `%LOCALAPPDATA%\GSK Studio`. Builds running under the same Windows account share this data.

### Files on the CNC

**Refresh directory** or **F5** requests all three directory listings. Click a directory to open it. Search applies to the selected directory. An exclamation mark indicates that the CNC denied access.

| Directory | CNC path | File types |
| --- | --- | --- |
| System files | `/user/NCDATA` | PAR, CMP, WMP, TLL, MCO, SPR |
| Programs | `/user/NCPROG` | CNC |
| Ladder files | `/user/LDFILE` | LD2, LDX |

Select a file to download or compare it. To upload, choose a directory and click **Send**. When sending a single library file, Studio selects the directory by extension. Batch and project transfers accept CNC programs only.

System and ladder files keep their original names and require separate confirmation. Check the full destination path, machine compatibility and backup first. SHA-256 verification checks that the bytes match. It cannot verify the machine configuration. The controller determines file access and write permissions.

### Send programs

- **Ctrl+click** toggles a row. **Shift+click** selects a range. **Ctrl+A** selects all visible rows. **Esc** returns to one selection.
- **Shift+↑/↓** adjusts the range. **Ctrl+↑/↓** adds a row. **Ctrl+Shift+↑/↓** adjusts the range while preserving earlier selections.
- **Ctrl+Space** or **Send to machine** in the context menu opens the transfer dialog. A separate press of **Enter** or **Space** confirms. The GUI enables overwrite by default.
- Right-click a folder or project to send all linked CNC programs, including nested folders. The current search filter does not restrict this action. Studio skips other file types.

Batch transfers require names such as `O1234.CNC`. Studio prepares temporary copies and checks for name conflicts before confirmation. It reads back each uploaded program and verifies its SHA-256 hash. An error stops the queue. Completed transfers remain on the CNC.

During a transfer, **Enter** or **Space** requests cancellation. In a result or warning dialog, either key dismisses the dialog. Deleting or replacing a project requires clicking the corresponding button.

### Replace the selected program

If the CNC returns `0x8018` before writing starts, Studio can temporarily select `O8999.CNC` through GSKRM. You can disable this option in the transfer dialog. If the file is missing (`0x8016`), Studio creates a minimal program with `O8999` and `M30`. Studio reads it back before each switch. If a different program occupies that number, the transfer stops without modifying it. This feature excludes O8999 itself, O0000 (MDI), system files and ladder files.

Studio checks for STOP in any mode, write permission, alarm count and the selected program. On the 980MDi, if the main program query is unavailable, Studio also checks the current block record. It waits for the selection change, retries the write once, verifies the readback hash and then reselects the original program. It sends no cycle-start command.

> The original block position is lost. After an error or cancellation, the temporary program may remain selected. Verify the selected program and its contents on the controller before continuing.

### Edit a program on the CNC

Under **Files → On CNC → Programs**, click to select a row or double-click to open a CNC tab. Right-click for program actions. Deletion requires confirmation for the whole selection. **Select program** changes the selection through GSKRM in STOP without starting a cycle.

**Ctrl+S** checks the source version, writes to the original CNC and verifies the SHA-256 hash. If the source changed, your edits stay in the editor. **Save as…** converts the tab to a local document. Saving a busy program uses the same O8999 procedure as a regular transfer.

## G-code editor and SolidCAM

Double-click a local file, choose **Edit** in the preview or open **G-code editor** from the sidebar. The editor loads text files up to 16 MB. It supports UTF-8 with or without a BOM, Windows-1251 and CRLF, LF or CR line endings. Editing a file with mixed line endings normalizes them to one format.

1. In the Studio editor, select **SolidCAM → Copy path**.
2. In SOLIDWORKS, open **SolidCAM Settings → GCode Generation → GCode Editing**. Set **Editor for GCode files (*.tap)** to the executable path, usually `%LOCALAPPDATA%\Programs\GSK Studio\gsk-studio.exe`. No command-line arguments are required.
3. Enable **Open generated GCode** and **Multi-document editor**, save the settings and run **Generate G-code**. Opening generated code does not initiate a CNC transfer.

Studio checks all open files every two seconds, including background tabs. External changes reload automatically. Unsaved edits move to a separate draft tab. Press **Ctrl+S** there and choose a new filename to keep the draft. **F5** reloads open files. Returning to the library keeps tabs open. Library actions use the files on disk.

| Shortcut or control | Action |
| --- | --- |
| Ctrl+N / Ctrl+O / Ctrl+S | New, open or save |
| Ctrl+Shift+S / Ctrl+W | Save a copy or close the tab |
| Ctrl+F / Ctrl+H | Find or replace with a case-sensitive option |
| F3 / Shift+F3 | Next or previous match |
| Ctrl+G | Go to a line. The outline shows up to 500 program headings, tools and stops. |
| Ctrl+Z / Ctrl+Y | Undo or redo |
| Ctrl+Plus / Ctrl+Minus | Change text size |
| N10 | Add block numbers in steps of ten or remove them. Studio does not update references to block numbers and blocks renumbering for some cycles and jumps. Check all jumps before transferring. |
| Ctrl+Space | Review a local upload. Use Ctrl+S to write back from a CNC tab. |

[GSK network error codes](GSK-ERRORS.md)

## Monitoring

### Overview

Studio reads the 980MDi over GSKRM on TCP port 6000. **Enable GSKRM** displays the 980MDi-H instructions even when offline. Press **Esc** to close them.

Opening Overview starts polling with a target interval of 100 ms. Absolute coordinates, actual feed and spindle speed update each cycle. Studio spreads other readings across ten cycles. Time counters, file and log counts and permissions refresh about every four seconds. Axis properties and table sizes refresh about every 30 seconds. Leaving the tab stops polling.

- **Overview** shows mode, program, block, tool, speeds, coordinates and counters. Hover over G and M codes for explanations. Operating and cutting times appear in hours and minutes.
- **Alarms** shows counters and up to 12 active messages. Pause monitoring and click **Read** to load the full history, 50 entries per page.
- **Diagnostics** shows read duration, actual polling interval, supported functions and error codes. Read a diagnostic value or PLC register by number, or select the unit for raw GSKRM time counters (milliseconds by default).

Monitoring is read-only. Requests run sequentially, so the values can represent different instants. Verify machine state at the CNC panel.

### CNC panel

Select the 980MDi model in Settings. Studio remembers the panel layout, either **980MDi-H** (default) or **980MDi**. The two can report the same GSKRM identifier. Layout affects the START input and conveyor indicators. The 980MDc does not support this view.

Opening the tab starts monitoring with a 100 ms target interval. **Pause monitoring** keeps the last snapshot. Leaving the page stops polling. Studio does not request RemoteMau control or send key presses.

- Green marks an active Y lamp. Purple with a keyboard icon marks an active X input. Hover for the address and bit. Ladder revisions can change signal meanings. A lamp alone cannot confirm motion or equipment readiness.
- **PLC signals** shows X0–X127 and Y0–Y127 in groups of 16 rows and the last 32 changes between snapshots. Timestamps record when the PC received the data. Short pulses can fall between polls. Check the last snapshot time after errors.
- MCP v2 provides `panel_read`. Set `include_raw=true` to include both byte arrays. For v1, use `navigate` with `panel`, then `panel.read`. The layout accepts `980MDi-H` or `980MDi`. Watch, stop and refresh affect only the separate MCP reading session.

## Setup

### CNC parameters

Search by number, bit, code or description without connecting. Bit tooltips also work offline. In MCP, call `parameter_lookup(query="P0701.3")`. PRMV 1/4 labels use the 980MDc reference. Studio can compare unknown binary formats in hex.

The 980MDi reference includes 152 entries from section 3.1 of the 2022 Chinese manual (PDF pages 389–403) and seven notes from V5.61-H controller screens. Values use raw controller units. The manual does not provide a PRMV 1/6 address map. An ≈ marks tentative mappings based on panel photos, field order and snapshot data. Verify these on your controller. Filter by description to hide unlabeled entries.

Studio reads existing custom labels from `labels-prmv-1-6.json` in the machine's snapshot folder. Standalone files use automatic labels only. Labels have no effect on snapshot bytes or CNC transfers.

### Tools and macro variables

In **Setup → Tools**, click **Read** to load all H/D offsets. Select a length, radius or wear cell to edit it. Studio reads it again first. Under **Life**, enter a group number for read-only tool life data. Use `cnc_read(kind="tool_offset")` for the full table or add `number=3` for the four offsets of tool 3. Use `cnc_read(kind="tool_life", group=2)` for a group or add `tool_index` for a single row.

The macro table shows actions for writable numbers. Studio always reads the current value again through GSKRM before editing, regardless of the viewing protocol. Use `cnc_read(kind="macro", from=500, to=524, protocol="gskrm")` for a range or replace the bounds with `range="all"`. System variables require GSKRM.

### PLC parameters

On the 980MDi and 980MDi-H, select a bank under **Setup → PLC parameters** and click **Read** or press **F5**. Each bank has its own timestamp. Search by number or address, such as `K0011`.

| Bank | Source | Display |
| --- | --- | --- |
| K0000–K0079 | GSKRM | Bytes with bits 7 through 0 |
| D0000–D0999, T000–T199, C000–C199 | Modbus TCP, port 502, FC03 | Signed 32-bit integers and hex, low word first |

The mapping of T and C to DT and DC presets is unconfirmed. When reading K, Studio queries `GetRunLdFile`, reads LD2 symbols from `/user/LDFILE` and verifies the active ladder name again. Expand a row or search by dotted address, code or text. Comments retain their original language. K values remain visible if the ladder is unavailable. You do not need GSKLadder.

In MCP, `cnc_read(kind="plc_parameters", bank="K", from=10, to=19, nonzero=true)` returns nonzero bytes in the range. Omit bounds and filters for the whole bank. K results include `active_ladder` and `rows[].bits` with codes, comments and values by bit number. A symbol loading failure returns `ladder_error`.

**PLC writes have only been tested on a simulator.** K0000–K0009, D, T and C are read-only. For K0010–K0079, expand a row and click **Edit** beside a bit. Verify its function, controller address and the entire byte before confirming. Studio checks STOP, alarms and access, then reads the entire byte before and after the write. Concurrent changes from other clients can overwrite each other. If a reply is lost, check the controller and journal before proceeding.

MCP v2 has a separate PLC write permission, off by default. Only at the operator's explicit request, prepare a `change_plan(kind="plc_bit", number=11, bit=0, value="1")`, compare `raw_before` and `raw_expected`, then use `confirm` once. Revoking permission invalidates the plan.

### Servo drive parameters

On the 980MDi and 980MDi-H, open **Setup → Servo drive parameters** and press **F5** or click **Read**. Modbus TCP provides hardware information, load and backlash. A # marks a slot without a confirmed axis assignment. GSKRM uses P1020 names, including configured but inactive axes. MCP v2 exposes this data through `cnc_read(kind="servo")`.

The 980MDi table requests 32 CNC parameters per axis. Click a value to open **CNC parameters** with the correct axis and read it again. Writing requires separate confirmation and controller access.

**GR-L · PA** is a separate reference based on the [January 2024 GSK GR-L manual, section 7.1](https://www.gsk.com.cn/uploadfiles/2024/02/GR-L%E7%B3%BB%E5%88%97%E6%80%BB%E7%BA%BF%E5%BC%8F%E4%BA%A4%E6%B5%81%E4%BC%BA%E6%9C%8D%E9%A9%B1%E5%8A%A8%E5%8D%95%E5%85%83%E4%BD%BF%E7%94%A8%E6%89%8B%E5%86%8C2024%E5%B9%B41%E6%9C%88%E7%AC%AC5%E7%89%880219%E5%AE%9A.pdf). The motor model alone cannot identify the drive. Columns A and B show imported values matched by number, such as PA156 or 156. Check the drive model and revision before comparing.

**Backups and comparison** downloads existing SPR files from `/user/SERVO` without overwriting local files. List them with `cnc_read(kind="servo_backups")`. Studio cannot yet decode binary SPR files. Compare two UTF-8 CSV or TSV tables without quoting, one row per number, such as `0001;122;Motor model`. Studio compares values as text by parameter number.

### Review and write changes

Studio checks the selected model against the GSKRM response on TCP port 6000 for CNC parameter and bit operations. All seven model profiles have passed simulated parameter read and write tests. Actual support depends on firmware. Other operations here target the 980MDi family.

Choose an operation, enter the number and click **Read**. Enter the new value and click **Review**. Check the address and both values. Click **Write** to send the command or press **Esc** to return to editing.

| Function | Address and value |
| --- | --- |
| `SetMacroValue`, `SetMacroEmpty` | Common variables #100–199 or #500–999. Zero and empty are distinct. System variables are read-only. |
| `SetParamValue`, `SetParamBitValue` | Parameter number, axis or spindle 0–5, or 0 for common parameters. Use integer controller units. For bits, use position 0–7 and value 0 or 1. Studio verifies the entire parameter. |
| `SetToolOffsetL`, `SetToolOffsetR`, `SetToolAbrL`, `SetToolAbrR` | Offset number starting at 1 for length H, radius D or wear. Addresses follow the 980MDi read table. H/D writes have only been tested on a simulator. |
| `SetWormOffset` | Zero-based pitch compensation index and an unscaled integer value. |

Studio rechecks the model, GSKRM permissions, original value, alarms and STOP. On the 980MDi it checks EMG when firmware supports the query. On other models, a missing EMG response blocks writing. Macro and offset values use float32 precision. Studio sends once and reads back the result. If the reply is lost, verify the value at the controller before retrying. Cancellation after transmission cannot undo a write.

The journal records attempts through these nine functions. It cannot track manual panel edits, changes made by a running program or wholesale file replacement. File transfers appear separately in **Journal**.

## MCP server

Enable the server in Studio and leave the app running. The `/mcp` endpoint offers 36 v2 tools. Clients that need `studio_state`, `navigate` or `confirm_send` can use [the legacy /mcp/v1 endpoint](docs/mcp-v1.ru.md) (Russian guide). Refresh the client tool list after upgrading.

Each API version has a separate background session. Clients on the same version share documents and jobs. Studio copies the project tree on first use. Tree edits, favorites and language choices stay in that session. Changing the connection, restarting the server or rotating the key resets sessions. MCP calls do not switch operator tabs or open dialogs.

Disk files and the CNC are shared. Local editor tabs follow normal reload rules. Studio queues requests to the same IP address and records the source of CNC changes and transfers.

### Connect on the same PC

1. **Codex** users can click **Codex config** and paste the block into `%USERPROFILE%\.codex\config.toml`. Replace any existing `[mcp_servers.gsk_studio]` section and restart the client.
2. **Other clients** can use Streamable HTTP at `http://127.0.0.1:8765/mcp` by default. Copy the **Access key** into the bearer token field. For clients that accept headers, set `Authorization` to `Bearer <key>`, replacing the placeholder and brackets.
3. Ask the client to call `capabilities` and report the model and permissions without connecting to the CNC. Studio displays the tool name and time. For HTTP 401, update the key. If the port is busy, choose another and copy the configuration again.

The key grants access to reading, editing and settings. Studio stores it in `%LOCALAPPDATA%\GSK Studio\mcp.key`. The copied Codex configuration also contains the key. Use a trusted client and keep that configuration private. To revoke access, click **Rotate key** and update authorized clients.

MCP writes are disabled by default. File transfers and program selection, CNC data changes and PLC bit changes have separate permissions. Disabling a permission invalidates pending confirmations. Manual transfers remain available. Stopping the server blocks new requests and requests cancellation of background work. Data already sent remains on the CNC.

### MCP v2 tools

Use `tools/list` for schemas and accepted arguments. Supply absolute Windows paths with drive letters for PC files and full paths from `file_list` for CNC files.

| Task | Tools |
| --- | --- |
| Help and capabilities | `capabilities`, `connection_help`, `session_settings` |
| Projects and files | `projects`, `project_add`, `file_list`, `file_favorite`, `file_read`, `file_compare`, `download` |
| Programs | `gcode_new`, `gcode_read`, `gcode_search`, `gcode_explain`, `gcode_edit`, `gcode_save_local`, `gcode_close` |
| Monitoring | `status_read`, `alarms_read`, `panel_read`, `diagnostic_read`, `monitor_start` |
| Setup | `parameter_lookup`, `cnc_read`, `snapshot_list`, `snapshot_capture`, `snapshot_read`, `snapshot_compare` |
| Writes and program selection | `upload_plan`, `program_select_plan`, `files_delete_plan`, `change_plan`, `confirm` |
| Jobs and history | `job_status`, `job_cancel`, `history_list` |

### Work with files through MCP

1. Search the controller with `file_list(location="cnc", directory="programs", query="O1006")`. For the PC, use `location="pc"` and a `project_id` from `projects(action="list")`.
2. `file_read` returns a `document_id`, revision and hash. `gcode_edit` accepts a revision and either the full text or an array of line edits. Lines start at 1. Pagination offsets start at 0.
3. Save locally with `gcode_save_local`. To write an open program back to the CNC, pass its document ID, current revision, `expected_hash` from `source_hash` and `overwrite=true` to `upload_plan`. A changed source stops the write.
4. To upload from disk, pass `paths` or `folder_id`. MCP overwrite defaults to off. Temporary O8999 selection requires both `reload=true` and `overwrite=true`. For deletion, pass full paths from one directory to `files_delete_plan`. `program_select_plan` takes one program name.
5. Check the address, destination and plan contents. Call `confirm(token=…)` only when instructed by the operator. System and ladder files also require `allow_data=true`. System files require both file and CNC data permissions. File plans expire after 120 seconds. A new plan replaces the previous one.
6. If the response includes `job_id`, poll `job_status(job_id=…)` until completion. The session keeps the last 12 results. `job_cancel` requests cancellation. After a lost reply, check the journal and the CNC before retrying.

For alarm history, call `alarms_read(scope="history")`. For continuous monitoring, use `monitor_start(stream="status")` and stop it with `job_cancel`.

### Change CNC data through MCP

The operator must enable **Allow AI to change CNC parameters** separately.

1. Find a parameter with `parameter_lookup(query="0701")` and read it with `cnc_read(kind="parameter", number=701, axis=0)`. The response includes all eight bits and the raw value.
2. Pass the data kind, exact address and a decimal string value to `change_plan`. Include `bit` for bit operations. To clear a macro, use `operation="clear"` without `value`. For offsets, specify `field` from the schema.
3. Review the proposed change. On the operator's instruction, call `confirm` within 90 seconds. Query the audit trail with `history_list(kind="change", source="mcp")`.

## Build from source

Install stable Rust with the MSVC target, Visual Studio Build Tools with C++ support and the Windows SDK with `rc.exe`.

```powershell
cargo build --release --locked
.\target\release\gsk-studio.exe
```

Cargo downloads dependencies on the first build. The GSK client source is included in [vendor/gsk](vendor/gsk). GSKComm is not required.

To build an MSI, run `.\installer\build.ps1` in PowerShell. The script verifies the WiX checksum and writes the installer to `target/installer`.

## Tests

```powershell
cargo test --release --locked
python -X utf8 test_gui.py
python -B tests/mcp_smoke.py
```

The GUI suite uses Python 3 and three UDP simulators on `127.0.0.1`. The MCP smoke test starts a temporary library, an HTTP server and a simulated CNC on loopback. Write tests require local TCP port 6000 to be free. Set `CHECK_MCP_SDK=1` to also check the installed Python MCP SDK. No physical machine is required.

The simulator is adapted from gsk-rust. See [tests/LICENSE.gsk-rust](tests/LICENSE.gsk-rust).
