use gpui::{
    AnyElement, App, Application, Bounds, Context, Entity, Keystroke, SharedString, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
#[cfg(target_os = "windows")]
use std::collections::HashMap;
use std::{
    collections::HashSet,
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_RENDER_ROWS: usize = 800;
const REFRESH_INTERVAL_SECONDS: u64 = 1;
const COL_PROTOCOL_WIDTH: f32 = 70.0;
const COL_ADDRESS_WIDTH: f32 = 210.0;
const COL_PORT_WIDTH: f32 = 80.0;
const COL_PID_WIDTH: f32 = 80.0;
const COL_PROCESS_MIN_WIDTH: f32 = 160.0;
const COL_STATE_WIDTH: f32 = 100.0;
const COL_ACTION_WIDTH: f32 = 110.0;

#[derive(Clone, Debug)]
struct PortRecord {
    protocol: String,
    address: String,
    port: String,
    pid: Option<u32>,
    process_name: String,
    state: String,
}

#[cfg(unix)]
#[derive(Default)]
struct LsofSocketRecord {
    protocol: Option<String>,
    endpoint: Option<String>,
    state: Option<String>,
}

struct PortManager {
    entries: Vec<PortRecord>,
    search_query: String,
    refresh_count: u64,
    last_refresh_epoch: Option<u64>,
    last_error: Option<String>,
    action_message: String,
}

impl PortManager {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            search_query: String::new(),
            refresh_count: 0,
            last_refresh_epoch: None,
            last_error: None,
            action_message: "应用已启动，正在读取端口占用信息...".to_string(),
        }
    }

    fn filtered_entries(&self) -> Vec<PortRecord> {
        let query = self.search_query.trim().to_lowercase();
        if query.is_empty() {
            return self.entries.clone();
        }

        self.entries
            .iter()
            .filter(|record| {
                let pid_text = record.pid.map(|pid| pid.to_string()).unwrap_or_default();
                let searchable = format!(
                    "{} {} {} {} {} {}",
                    record.protocol,
                    record.address,
                    record.port,
                    pid_text,
                    record.process_name,
                    record.state
                )
                .to_lowercase();
                searchable.contains(&query)
            })
            .cloned()
            .collect()
    }

    fn handle_search_keystroke(&mut self, keystroke: &Keystroke) -> bool {
        if keystroke.modifiers.control
            || keystroke.modifiers.alt
            || keystroke.modifiers.platform
            || keystroke.modifiers.function
        {
            return false;
        }

        match keystroke.key.as_str() {
            "backspace" | "delete" => {
                if self.search_query.pop().is_some() {
                    return true;
                }
            }
            "escape" => {
                if !self.search_query.is_empty() {
                    self.search_query.clear();
                    return true;
                }
            }
            _ => {}
        }

        if let Some(input) = keystroke.key_char.as_ref() {
            if !input.is_empty() {
                self.search_query.push_str(input);
                return true;
            }
        }

        false
    }

    fn apply_scan_result(&mut self, scan_result: Result<Vec<PortRecord>, String>) {
        self.refresh_count += 1;
        self.last_refresh_epoch = Some(current_unix_epoch());

        match scan_result {
            Ok(entries) => {
                self.entries = entries;
                self.last_error = None;
            }
            Err(error) => {
                self.last_error = Some(error);
            }
        }
    }
}

impl Render for PortManager {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity();
        let filtered_entries = self.filtered_entries();
        let filtered_total = filtered_entries.len();
        let rows_len = filtered_total.min(MAX_RENDER_ROWS);
        let mut rows: Vec<AnyElement> = Vec::with_capacity(rows_len);

        for (index, entry) in filtered_entries
            .into_iter()
            .take(MAX_RENDER_ROWS)
            .enumerate()
        {
            let row_bg = if index.is_multiple_of(2) {
                rgb(0xffffff)
            } else {
                rgb(0xf8fafc)
            };

            let pid_text = entry
                .pid
                .map(|pid| pid.to_string())
                .unwrap_or_else(|| "-".to_string());

            let action_cell = if let Some(pid) = entry.pid {
                let owner = owner.clone();
                action_button(
                    format!("kill-btn-{}", index),
                    "结束进程",
                    true,
                    move |window, app| {
                        spawn_kill_and_refresh(window, app, owner.clone(), pid);
                    },
                )
            } else {
                action_button(
                    format!("kill-btn-disabled-{}", index),
                    "不可结束",
                    false,
                    |_window, _app| {},
                )
            };

            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .bg(row_bg)
                    .border_b_1()
                    .border_color(rgb(0xe2e8f0))
                    .child(
                        div()
                            .w(px(COL_PROTOCOL_WIDTH))
                            .flex_shrink_0()
                            .text_sm()
                            .whitespace_nowrap()
                            .child(entry.protocol),
                    )
                    .child(
                        div()
                            .w(px(COL_ADDRESS_WIDTH))
                            .text_sm()
                            .truncate()
                            .child(entry.address),
                    )
                    .child(
                        div()
                            .w(px(COL_PORT_WIDTH))
                            .flex_shrink_0()
                            .text_sm()
                            .whitespace_nowrap()
                            .child(entry.port),
                    )
                    .child(
                        div()
                            .w(px(COL_PID_WIDTH))
                            .flex_shrink_0()
                            .text_sm()
                            .whitespace_nowrap()
                            .child(pid_text),
                    )
                    .child(
                        div()
                            .min_w(px(COL_PROCESS_MIN_WIDTH))
                            .flex_1()
                            .text_sm()
                            .truncate()
                            .child(entry.process_name),
                    )
                    .child(
                        div()
                            .w(px(COL_STATE_WIDTH))
                            .flex_shrink_0()
                            .text_sm()
                            .truncate()
                            .child(entry.state),
                    )
                    .child(
                        div()
                            .w(px(COL_ACTION_WIDTH))
                            .flex_shrink_0()
                            .child(action_cell),
                    )
                    .into_any_element(),
            );
        }

        let refresh_owner = owner.clone();
        let refresh_button =
            action_button("refresh-btn", "立即刷新", true, move |window, app| {
                spawn_manual_refresh(window, app, refresh_owner.clone());
            });
        let clear_owner = owner.clone();
        let clear_search_button = action_button(
            "clear-search-btn",
            "清空搜索",
            !self.search_query.is_empty(),
            move |_window, app| {
                let _ = clear_owner.update(app, |state, cx| {
                    state.search_query.clear();
                    cx.notify();
                });
            },
        );

        let refresh_text = self
            .last_refresh_epoch
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string());
        let summary = format!(
            "总记录: {} | 命中: {} | 渲染上限: {} | 刷新次数: {} | 最近刷新(UNIX秒): {}",
            self.entries.len(),
            filtered_total,
            MAX_RENDER_ROWS,
            self.refresh_count,
            refresh_text
        );
        let status_text = self
            .last_error
            .clone()
            .unwrap_or_else(|| self.action_message.clone());
        let status_color = if self.last_error.is_some() {
            rgb(0xdc2626)
        } else {
            rgb(0x334155)
        };

        div()
            .size_full()
            .bg(rgb(0xf1f5f9))
            .text_color(rgb(0x0f172a))
            .p_4()
            .gap_3()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(div().text_xl().child("端口管理器"))
                    .child(refresh_button),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_sm().child("搜索:"))
                            .child(
                                div()
                                    .flex_1()
                                    .px_2()
                                    .py_1()
                                    .bg(rgb(0xffffff))
                                    .border_1()
                                    .border_color(rgb(0xcbd5e1))
                                    .rounded_sm()
                                    .text_sm()
                                    .child(if self.search_query.is_empty() {
                                        "键盘直接输入过滤（端口/PID/进程/协议/地址），Backspace 删除，Esc 清空"
                                            .to_string()
                                    } else {
                                        self.search_query.clone()
                                    }),
                            )
                            .child(clear_search_button),
                    )
                    .child(div().text_sm().child(summary))
                    .child(div().text_sm().text_color(status_color).child(status_text)),
            )
            .child(
                div()
                    .flex_1()
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgb(0xcbd5e1))
                    .rounded_md()
                    .overflow_hidden()
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .bg(rgb(0xe2e8f0))
                                    .text_color(rgb(0x334155))
                                    .text_xs()
                                    .border_b_1()
                                    .border_color(rgb(0xcbd5e1))
                                    .child(
                                        div()
                                            .w(px(COL_PROTOCOL_WIDTH))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child("协议"),
                                    )
                                    .child(
                                        div()
                                            .w(px(COL_ADDRESS_WIDTH))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child("地址"),
                                    )
                                    .child(
                                        div()
                                            .w(px(COL_PORT_WIDTH))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child("端口"),
                                    )
                                    .child(
                                        div()
                                            .w(px(COL_PID_WIDTH))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child("PID"),
                                    )
                                    .child(
                                        div()
                                            .min_w(px(COL_PROCESS_MIN_WIDTH))
                                            .flex_1()
                                            .whitespace_nowrap()
                                            .child("进程"),
                                    )
                                    .child(
                                        div()
                                            .w(px(COL_STATE_WIDTH))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child("状态"),
                                    )
                                    .child(
                                        div()
                                            .w(px(COL_ACTION_WIDTH))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child("操作"),
                                    ),
                            )
                            .child(
                                div()
                                    .id("table-rows-scroll")
                                    .flex_1()
                                    .overflow_y_scroll()
                                    .child(div().flex().flex_col().children(rows)),
                            ),
                    ),
            )
    }
}

fn action_button(
    id: impl Into<SharedString>,
    label: &str,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let id = id.into();
    let label = label.to_string();
    if enabled {
        div()
            .id(id)
            .px_2()
            .py_1()
            .text_xs()
            .bg(rgb(0x2563eb))
            .text_color(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0x1d4ed8))
            .rounded_sm()
            .cursor_pointer()
            .hover(|this| this.bg(rgb(0x1d4ed8)))
            .child(label.clone())
            .on_click(move |_, window, cx| on_click(window, cx))
            .into_any_element()
    } else {
        div()
            .id(id)
            .px_2()
            .py_1()
            .text_xs()
            .bg(rgb(0xe2e8f0))
            .text_color(rgb(0x64748b))
            .border_1()
            .border_color(rgb(0xcbd5e1))
            .rounded_sm()
            .child(label)
            .into_any_element()
    }
}

fn spawn_auto_refresh_loop(window: &mut Window, cx: &mut App, owner: Entity<PortManager>) {
    window
        .spawn(cx, async move |cx| {
            loop {
                let scan_result = cx
                    .background_executor()
                    .spawn(async move { scan_ports() })
                    .await;

                let updated = cx.update(|_, app| {
                    let _ = owner.update(app, |state, cx| {
                        state.apply_scan_result(scan_result);
                        cx.notify();
                    });
                });
                if updated.is_err() {
                    break;
                }

                cx.background_executor()
                    .timer(Duration::from_secs(REFRESH_INTERVAL_SECONDS))
                    .await;
            }
        })
        .detach();
}

fn spawn_manual_refresh(window: &mut Window, cx: &mut App, owner: Entity<PortManager>) {
    window
        .spawn(cx, async move |cx| {
            let scan_result = cx
                .background_executor()
                .spawn(async move { scan_ports() })
                .await;

            let _ = cx.update(|_, app| {
                let _ = owner.update(app, |state, cx| {
                    state.action_message = "手动刷新完成".to_string();
                    state.apply_scan_result(scan_result);
                    cx.notify();
                });
            });
        })
        .detach();
}

fn spawn_kill_and_refresh(window: &mut Window, cx: &mut App, owner: Entity<PortManager>, pid: u32) {
    window
        .spawn(cx, async move |cx| {
            let (kill_message, scan_result) = cx
                .background_executor()
                .spawn(async move {
                    let kill_message = match terminate_process(pid) {
                        Ok(()) => format!("已发送结束信号到 PID {}", pid),
                        Err(error) => format!("结束 PID {} 失败: {}", pid, error),
                    };
                    let scan_result = scan_ports();
                    (kill_message, scan_result)
                })
                .await;

            let _ = cx.update(|_, app| {
                let _ = owner.update(app, |state, cx| {
                    state.action_message = kill_message;
                    state.apply_scan_result(scan_result);
                    cx.notify();
                });
            });
        })
        .detach();
}

fn current_unix_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn run_command(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("执行 `{}` 失败: {}", program, error))?;

    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let detail = if !stderr.is_empty() { stderr } else { stdout };

    if detail.is_empty() {
        Err(format!("`{}` 退出状态异常: {}", program, output.status))
    } else {
        Err(format!("`{}` 执行失败: {}", program, detail))
    }
}

fn split_endpoint(endpoint: &str) -> (String, String) {
    let local = endpoint.split("->").next().unwrap_or(endpoint).trim();
    let trimmed = local.trim_matches(|char| char == '[' || char == ']');

    if let Some((address, port)) = trimmed.rsplit_once(':') {
        let address = address.trim_matches(|char| char == '[' || char == ']');
        let normalized = if address.is_empty() { "*" } else { address };
        return (normalized.to_string(), port.to_string());
    }

    (trimmed.to_string(), String::new())
}

fn dedup_and_sort(records: &mut Vec<PortRecord>) {
    let mut seen = HashSet::new();
    records.retain(|record| {
        seen.insert((
            record.protocol.clone(),
            record.address.clone(),
            record.port.clone(),
            record.pid.unwrap_or(0),
            record.process_name.clone(),
        ))
    });

    records.sort_by(|left, right| {
        let left_port = left.port.parse::<u32>().unwrap_or(u32::MAX);
        let right_port = right.port.parse::<u32>().unwrap_or(u32::MAX);
        left_port
            .cmp(&right_port)
            .then_with(|| left.port.cmp(&right.port))
            .then_with(|| left.protocol.cmp(&right.protocol))
            .then_with(|| left.pid.cmp(&right.pid))
            .then_with(|| left.process_name.cmp(&right.process_name))
    });
}

#[cfg(unix)]
fn push_lsof_socket(
    records: &mut Vec<PortRecord>,
    pid: Option<u32>,
    process_name: &str,
    socket_record: &LsofSocketRecord,
) {
    let protocol = match socket_record.protocol.as_deref() {
        Some("TCP") => "TCP".to_string(),
        Some("UDP") => "UDP".to_string(),
        _ => return,
    };

    let endpoint = match socket_record.endpoint.as_ref() {
        Some(value) => value,
        None => return,
    };

    let (address, port) = split_endpoint(endpoint);
    if port.is_empty() || port == "*" {
        return;
    }

    let state = socket_record.state.clone().unwrap_or_else(|| {
        if protocol == "TCP" {
            "LISTEN".to_string()
        } else {
            "BOUND".to_string()
        }
    });

    records.push(PortRecord {
        protocol,
        address,
        port,
        pid,
        process_name: if process_name.is_empty() {
            "<unknown>".to_string()
        } else {
            process_name.to_string()
        },
        state,
    });
}

#[cfg(target_os = "windows")]
fn scan_ports() -> Result<Vec<PortRecord>, String> {
    let process_map = windows_process_map();
    let mut records = Vec::new();
    records.extend(scan_windows_netstat("tcp", "TCP", &process_map)?);
    records.extend(scan_windows_netstat("udp", "UDP", &process_map)?);
    dedup_and_sort(&mut records);
    Ok(records)
}

#[cfg(target_os = "macos")]
fn scan_ports() -> Result<Vec<PortRecord>, String> {
    scan_ports_lsof()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn scan_ports() -> Result<Vec<PortRecord>, String> {
    match scan_ports_ss() {
        Ok(mut records) => {
            dedup_and_sort(&mut records);
            Ok(records)
        }
        Err(ss_error) => {
            let mut records = scan_ports_lsof().map_err(|lsof_error| {
                format!("`ss` 和 `lsof` 均失败: {}; {}", ss_error, lsof_error)
            })?;
            dedup_and_sort(&mut records);
            Ok(records)
        }
    }
}

#[cfg(not(any(unix, target_os = "windows")))]
fn scan_ports() -> Result<Vec<PortRecord>, String> {
    Err("当前平台暂不支持端口扫描".to_string())
}

#[cfg(unix)]
fn scan_ports_lsof() -> Result<Vec<PortRecord>, String> {
    let output = run_command(
        "lsof",
        &["-nP", "-iTCP", "-sTCP:LISTEN", "-iUDP", "-FpcnPT"],
    )?;

    let mut records = Vec::new();
    let mut pid: Option<u32> = None;
    let mut process_name = String::new();
    let mut socket_record = LsofSocketRecord::default();

    for line in output.lines() {
        if line.is_empty() {
            continue;
        }

        let (tag, value) = line.split_at(1);
        match tag {
            "p" => {
                push_lsof_socket(&mut records, pid, &process_name, &socket_record);
                socket_record = LsofSocketRecord::default();
                pid = value.parse::<u32>().ok();
            }
            "c" => {
                process_name = value.to_string();
            }
            "f" => {
                push_lsof_socket(&mut records, pid, &process_name, &socket_record);
                socket_record = LsofSocketRecord::default();
            }
            "P" => {
                socket_record.protocol = Some(value.to_string());
            }
            "n" => {
                socket_record.endpoint = Some(value.to_string());
            }
            "T" => {
                if let Some(state) = value.strip_prefix("ST=") {
                    socket_record.state = Some(state.to_string());
                }
            }
            _ => {}
        }
    }

    push_lsof_socket(&mut records, pid, &process_name, &socket_record);
    dedup_and_sort(&mut records);
    Ok(records)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn scan_ports_ss() -> Result<Vec<PortRecord>, String> {
    let output = run_command("ss", &["-H", "-ltnup"])?;
    let mut records = Vec::new();

    for line in output.lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if columns.len() < 6 {
            continue;
        }

        let protocol = columns[0].to_uppercase();
        if protocol != "TCP" && protocol != "UDP" {
            continue;
        }

        let state = columns[1].to_string();
        let local_endpoint = columns[4];
        let (address, port) = split_endpoint(local_endpoint);
        if port.is_empty() || port == "*" {
            continue;
        }

        let process_blob = if columns.len() > 6 {
            columns[6..].join(" ")
        } else {
            String::new()
        };
        let pid = extract_pid(&process_blob);
        let process_name =
            extract_process_name(&process_blob).unwrap_or_else(|| "<unknown>".to_string());

        records.push(PortRecord {
            protocol,
            address,
            port,
            pid,
            process_name,
            state,
        });
    }

    Ok(records)
}

#[cfg(target_os = "windows")]
fn windows_process_map() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let output = match run_command("tasklist", &["/FO", "CSV", "/NH"]) {
        Ok(value) => value,
        Err(_) => return map,
    };

    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }

        let fields = parse_csv_line(line);
        if fields.len() < 2 {
            continue;
        }

        if let Ok(pid) = fields[1].trim().parse::<u32>() {
            map.insert(pid, fields[0].clone());
        }
    }

    map
}

#[cfg(target_os = "windows")]
fn scan_windows_netstat(
    protocol_argument: &str,
    protocol_name: &str,
    process_map: &HashMap<u32, String>,
) -> Result<Vec<PortRecord>, String> {
    let output = run_command("netstat", &["-ano", "-p", protocol_argument])?;
    let mut records = Vec::new();

    for line in output.lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if columns.is_empty() {
            continue;
        }

        if protocol_name == "TCP" {
            if columns.len() < 5 || columns[0] != "TCP" {
                continue;
            }

            let (address, port) = split_endpoint(columns[1]);
            if port.is_empty() || port == "*" || port == "0" {
                continue;
            }

            let pid = columns[4].parse::<u32>().ok();
            let process_name = pid
                .and_then(|pid| process_map.get(&pid).cloned())
                .unwrap_or_else(|| "<unknown>".to_string());

            records.push(PortRecord {
                protocol: "TCP".to_string(),
                address,
                port,
                pid,
                process_name,
                state: columns[3].to_string(),
            });
        } else {
            if columns.len() < 4 || columns[0] != "UDP" {
                continue;
            }

            let (address, port) = split_endpoint(columns[1]);
            if port.is_empty() || port == "*" || port == "0" {
                continue;
            }

            let pid = columns[3].parse::<u32>().ok();
            let process_name = pid
                .and_then(|pid| process_map.get(&pid).cloned())
                .unwrap_or_else(|| "<unknown>".to_string());

            records.push(PortRecord {
                protocol: "UDP".to_string(),
                address,
                port,
                pid,
                process_name,
                state: "BOUND".to_string(),
            });
        }
    }

    Ok(records)
}

#[cfg(target_os = "windows")]
fn parse_csv_line(input: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut value = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(char) = chars.next() {
        match char {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    value.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                fields.push(value.clone());
                value.clear();
            }
            _ => value.push(char),
        }
    }

    fields.push(value);
    fields
}

#[cfg(all(unix, not(target_os = "macos")))]
fn extract_pid(process_blob: &str) -> Option<u32> {
    let start = process_blob.find("pid=")? + 4;
    let digits: String = process_blob[start..]
        .chars()
        .take_while(|char| char.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn extract_process_name(process_blob: &str) -> Option<String> {
    let start = process_blob.find('"')? + 1;
    let rest = &process_blob[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn terminate_process(pid: u32) -> Result<(), String> {
    if pid == std::process::id() {
        return Err("拒绝结束当前端口管理器自身进程".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        let pid_string = pid.to_string();
        run_command("taskkill", &["/PID", &pid_string, "/F"])?;
        return Ok(());
    }

    #[cfg(unix)]
    {
        let pid_string = pid.to_string();
        if let Err(term_error) = run_command("kill", &["-TERM", &pid_string]) {
            run_command("kill", &["-KILL", &pid_string]).map_err(|kill_error| {
                format!("TERM失败({}); KILL失败({})", term_error, kill_error)
            })?;
        }
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err("当前平台不支持结束进程".to_string())
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(900.0), px(620.0)), cx);

        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let window = cx
            .open_window(
                WindowOptions {
                    focus: true,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |window, cx| {
                    let root = cx.new(|_| PortManager::new());
                    spawn_auto_refresh_loop(window, cx, root.clone());
                    root
                },
            )
            .unwrap();
        let root = window.update(cx, |_, _, cx| cx.entity()).unwrap();
        cx.observe_keystrokes(move |event, _, cx| {
            let _ = root.update(cx, |state, cx| {
                if state.handle_search_keystroke(&event.keystroke) {
                    cx.notify();
                }
            });
        })
        .detach();

        cx.activate(true);
    });
}
