use serde_json::Value;

use crate::domain::{DiffKind, DiffLine, FileDiff, Message, Part, ToolCall, ToolMeta, ToolStatus};

const OUTPUT: usize = 400;
const INPUT: usize = 600;
const COMMAND: usize = 1200;
const LINES: usize = 24;
const LEAD: usize = 2;
const PICTURE: usize = 40_000;

const WHOLE: [&str; 6] = [
    "submit_plan",
    "native_plan",
    "ask_user",
    "todo_write",
    "create_image",
    "agent",
];

fn cut(text: &mut String, most: usize) -> bool {
    if text.len() <= most {
        return false;
    }
    let mut short = text[..text.floor_char_boundary(most)].to_string();
    short.push('…');
    *text = short;
    true
}

fn cut_lines(lines: &mut Vec<DiffLine>) -> bool {
    if lines.len() <= LINES {
        return false;
    }
    let first = lines
        .iter()
        .position(|l| matches!(l.kind, DiffKind::Add | DiffKind::Del))
        .unwrap_or(0);
    let start = first.saturating_sub(LEAD);
    *lines = lines.drain(start..).take(LINES).collect();
    true
}

fn cut_files(files: &mut [FileDiff]) -> bool {
    let mut any = false;
    for f in files {
        any |= cut_lines(&mut f.lines);
    }
    any
}

fn cut_meta(meta: &mut ToolMeta) -> bool {
    match meta {
        ToolMeta::Diff { lines, .. } => cut_lines(lines),
        ToolMeta::Patch { files } => cut_files(files),
        ToolMeta::Command { command, files, .. } => {
            let long = cut(command, COMMAND);
            files.as_deref_mut().is_some_and(cut_files) || long
        }
        _ => false,
    }
}

pub fn call(call: &mut ToolCall) {
    if matches!(
        call.status,
        ToolStatus::PendingApproval | ToolStatus::Streaming
    ) {
        return;
    }
    let mut any = false;
    if call.status != ToolStatus::Running
        && let Some(output) = &mut call.output
    {
        any |= cut(output, OUTPUT);
    }
    if let Some(error) = &mut call.error {
        any |= cut(error, COMMAND);
    }
    if !WHOLE.contains(&call.name.as_str())
        && let Value::Object(input) = &mut call.input
    {
        for (key, value) in input {
            let most = if key == "command" { COMMAND } else { INPUT };
            match value {
                Value::String(text) => any |= cut(text, most),
                Value::Array(_) | Value::Object(_) if value.to_string().len() > INPUT * 4 => {
                    *value = Value::Null;
                    any = true;
                }
                _ => {}
            }
        }
    }
    if let Some(meta) = &mut call.meta {
        any |= cut_meta(meta);
    }
    if any {
        call.cut = Some(true);
    }
}

pub fn message(m: &mut Message) {
    for part in &mut m.parts {
        match part {
            Part::Tool { call: c } => call(c),
            Part::Image { data, cut, .. } if data.len() > PICTURE => {
                data.clear();
                *cut = Some(true);
            }
            _ => {}
        }
    }
}
