use crate::{
    document::{infer, normalize, short},
    error, Result,
};
use regex::Regex;
use serde_json::Value;
use std::{io::BufRead, sync::LazyLock};

const MAX_LINE: usize = 4 * 1024 * 1024;

pub(super) fn line(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> Result<Option<(usize, bool)>> {
    buf.clear();
    let mut total = 0;
    loop {
        let part = reader.fill_buf().map_err(error)?;
        if part.is_empty() {
            let valid_tail = total > 0
                && total <= MAX_LINE
                && serde_json::from_slice::<serde::de::IgnoredAny>(
                    buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(buf),
                )
                .is_ok();
            return Ok(valid_tail.then_some((total, false)));
        }
        let end = part.iter().position(|b| *b == b'\n');
        let count = end.map_or(part.len(), |i| i + 1);
        total += count;
        if total <= MAX_LINE {
            buf.extend_from_slice(&part[..count]);
        }
        reader.consume(count);
        if end.is_some() {
            return Ok(Some((total, total > MAX_LINE)));
        }
    }
}

static CREDENTIALS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?:"#,
        r#"\b(?:authorization|cookie|set-cookie)["']?\s*[:：=][^\r\n]*"#,
        r#"|(?:密码|密钥|令牌)\s*(?:是|为|[:：=])\s*"#,
        r#"(?:"[^"\r\n]*"|'[^'\r\n]*'|[^\s,，。;"']+)"#,
        r#"|\b(?:(?:[\w-]*[_-])?(?:api[_-]?key|password|passwd|auth[_-]?token|access[_-]?token|secret|token))\b["']?\s*[:：=]\s*"#,
        r#"(?:"[^"\r\n]*"|'[^'\r\n]*'|[^\s,，。;"']+)"#,
        r#"|\b(?:bearer|api[_-]?key|password|passwd|secret|token|密码|密钥|令牌)\b[ \t]+["']?[a-z0-9._~+/=-]{6,}"#,
        r#"|(?:sk-|gh[pousr]_|github_pat_|xox[bpa]-|AKIA)[a-z0-9_-]{8,})"#,
    )).unwrap()
});

pub(crate) fn redact(value: &str) -> String {
    if value.contains("PRIVATE KEY-----") {
        return "[私钥内容已隐藏]".into();
    }
    CREDENTIALS
        .replace_all(value, "[敏感信息已隐藏]")
        .into_owned()
}

fn str_at<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn usable(text: &str) -> bool {
    !text.is_empty()
        && ![
            "<environment_context>",
            "<system-reminder>",
            "<local-command-",
            "<command-",
            "<user-prompt-submit-hook>",
            "<task-notification>",
            "<turn_aborted>",
            "<instructions>",
            "<permissions instructions>",
            "<subagent_notification>",
            "# agents.md instructions for ",
            "this session is being continued from a previous conversation",
            "<injected_context>",
            "<app-context>",
        ]
        .iter()
        .any(|start| {
            text.get(..start.len())
                .is_some_and(|v| v.eq_ignore_ascii_case(start))
        })
}

pub(super) struct Turn {
    pub role: String,
    pub text: String,
    pub timestamp: String,
    pub category: String,
}

pub(super) fn turn(
    provider: &str,
    v: &Value,
    cwd: &mut String,
    session: &mut String,
) -> Option<Turn> {
    let codex = provider == "codex";
    let event = str_at(v, "type");
    let msg = if codex {
        let p = &v["payload"];
        if event == "session_meta" {
            *cwd = str_at(p, "cwd").to_owned();
            *session = p["session_id"]
                .as_str()
                .or_else(|| p["id"].as_str())
                .unwrap_or("")
                .to_owned();
            return None;
        }
        if event == "turn_context" && p["cwd"].is_string() {
            *cwd = str_at(p, "cwd").into();
        }
        if event != "response_item" || p["type"] != "message" || p["phase"] == "commentary" {
            return None;
        }
        p
    } else {
        if !matches!(event, "user" | "assistant")
            || [
                "isSidechain",
                "isMeta",
                "isCompactSummary",
                "isApiErrorMessage",
                "isSynthetic",
            ]
            .iter()
            .any(|k| v[*k] == true)
        {
            return None;
        }
        *cwd = str_at(v, "cwd").to_string();
        *session = str_at(v, "sessionId").to_string();
        &v["message"]
    };
    let role = str_at(msg, "role");
    if !matches!(role, "user" | "assistant") || (!codex && role != event) || cwd.is_empty() {
        return None;
    }
    let mut strings = Vec::new();
    if let Some(s) = msg["content"].as_str() {
        strings.push(s);
    }
    if let Some(parts) = msg["content"].as_array() {
        for p in parts {
            if matches!(str_at(p, "type"), "text" | "input_text" | "output_text") {
                strings.push(str_at(p, "text"));
            }
        }
    }
    let text = strings
        .into_iter()
        .map(str::trim)
        .map(|s| {
            if role == "user"
                && (s.starts_with("# Files mentioned by the user:")
                    || s.starts_with("# Files pasted by the user:"))
            {
                s.split_once("## My request:")
                    .map_or("", |(_, body)| body.trim())
            } else {
                s
            }
        })
        .filter(|s| usable(s))
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        return None;
    }
    let text = redact(&short(&text, 32000));
    let category = if role == "user"
        && text.chars().count() <= 500
        && !text.contains(['?', '？'])
        && !text.contains("附件")
        && !text.contains("已粘贴的文本")
        && !text.contains("~~~")
        && !text.contains("```")
        && !text.starts_with(['#', '<', '{', '[', '>', '/'])
        && !text.contains("[敏感信息已隐藏]")
        && !text.contains("://")
    {
        infer(&normalize(&text))
    } else {
        "fact"
    };
    Some(Turn {
        role: role.into(),
        text,
        timestamp: short(str_at(v, "timestamp"), 64),
        category: category.into(),
    })
}
