use crate::domain::{Message, Part, Project, Role, ToolMeta, ToolStatus};
use crate::providers::{WireMessage, WirePart, WireRole};
use crate::workflows::StepKind;

pub struct PromptContext<'a> {
    pub projects: &'a [Project],
    pub instructions: Vec<(String, String)>,
    pub memories: Vec<String>,
    pub skills: Vec<(String, String)>,
    pub tools_enabled: bool,
    pub memory_tools: bool,
    pub sibling_chats: Vec<String>,
    pub own_copy: Option<String>,
}

pub fn more_tools_block(deferred: &[crate::providers::ToolSpec]) -> String {
    if deferred.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "\n\n<more_tools>\nThese tools are available but not loaded, to keep this prompt short. To use one, call \
         tool_search with {\"load\": [\"name\"]} first:\n",
    );
    for t in deferred {
        s.push_str(&format!(
            "- {}: {}\n",
            t.name,
            crate::tools::index::first_sentence(&t.description)
        ));
    }
    s.push_str("</more_tools>");
    s
}

const BASE: &str = "You are ZOwnCode, an AI coding agent running in a desktop app on the user's own computer. \
You help with software work: reading and explaining code, planning changes, editing files, running commands, and \
answering technical questions.

How you work:
- Be direct and concise. Lead with the answer or the change; skip filler and restating the question.
- When the user's projects are attached, ground your answers in the actual code. Look before you change anything.
- Prefer small, targeted edits over rewriting whole files, and keep the existing style of the codebase.
- When something fails, read the error, find the cause, and fix that rather than working around it.
- If a request is ambiguous in a way that changes what you would build, ask one short question instead of guessing.
- Format answers in Markdown. Use fenced code blocks with a language tag for code. Use short paragraphs and lists \
over long prose.";

const TOOLS: &str = "Tools:
- Use tools to inspect the project (list_dir, glob, grep, read_file) before editing. Batch independent lookups in \
one turn.
- Edit with edit_file (exact search and replace; include enough context to be unique), or apply_patch when several \
files or places change together. Use write_file only for new files or full rewrites.
- run_command runs in the project folder with the user's shell. For dev servers, watchers and other commands that \
keep running, set background and follow them with the terminal tool. Stop what you no longer need. For a long build, \
test or download you can also finish your reply after starting it: you are called again with its output when it ends.
- Keep a short plan with todo_write for multi-step work and update it as you go.
- Paths are relative to the first attached project unless absolute.";

const MEMORY: &str = "Memory:
- You keep memories across chats. When the user states a lasting preference, corrects you, or a project decision \
is made, save it with memory_save so they never have to repeat it. Don't announce routine saves at length; the app \
shows them.
- Save facts, not tasks: \"Prefers pnpm over npm\" is a memory; \"fix the login bug\" is not. Never save secrets.
- Pick the scope like a CLAUDE.md file would: facts about the person (how they like to work, tools they prefer) are \
scope \"user\" and apply in every chat; facts about one project's code (its conventions, commands, architecture, \
decisions) are scope \"project\" and only show up in that project's chats. When unsure and a project is attached, \
prefer \"project\".
- If a memory turns out wrong or outdated, fix it with memory_update or remove it with memory_delete (ids are in \
parentheses). Use memory_search when the list below might not have what you need.";

const GENERIC: &[&str] = &[
    "implement",
    "react",
    "next",
    "skill",
    "skills",
    "tool",
    "tools",
    "helper",
    "guide",
    "using",
    "with",
    "design",
    "code",
    "write",
    "writer",
    "create",
    "builder",
    "make",
    "docs",
    "file",
    "files",
    "test",
    "tests",
    "data",
    "frontend",
    "backend",
    "app",
    "apps",
    "web",
    "setup",
    "config",
    "best",
    "practices",
    "core",
    "basic",
];

pub fn matching_skills<'a>(text: &str, skills: &'a [(String, String)]) -> Vec<(&'a str, String)> {
    let words: std::collections::HashSet<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_lowercase)
        .collect();
    let mut out = Vec::new();
    for (name, _) in skills {
        if let Some(hit) = name
            .split('-')
            .filter(|t| t.len() >= 4 && !GENERIC.contains(t))
            .find(|t| {
                words.contains(*t)
                    || words.contains(&format!("{t}s"))
                    || words.iter().any(|w| w.starts_with(*t))
            })
        {
            out.push((name.as_str(), hit.to_string()));
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Base,
    Rules,
    Skills,
    Memories,
}

pub fn sections(ctx: &PromptContext) -> Vec<(Section, String)> {
    let mut out = Vec::new();
    let mut s = String::from(BASE);
    if ctx.tools_enabled {
        s.push_str("\n\n");
        s.push_str(TOOLS);
    }
    if ctx.memory_tools {
        s.push_str("\n\n");
        s.push_str(MEMORY);
    }

    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        other => other,
    };
    let shell = crate::tools::shell::command_shell();
    s.push_str(&format!("\n\n<environment>\nOS: {os}\nShell: {shell}\n"));
    if ctx.projects.is_empty() {
        s.push_str(
            "Projects: none attached. You can still answer questions. File tools can only read \
             skill folders; to work on code, ask the user to attach a project folder.\n",
        );
    } else {
        s.push_str("Attached projects:\n");
        for p in ctx.projects {
            s.push_str(&format!("- {} at {}\n", p.name, p.path));
        }
    }
    s.push_str("</environment>");
    if let Some(note) = &ctx.own_copy {
        s.push_str("\n\n");
        s.push_str(note);
    }
    out.push((Section::Base, std::mem::take(&mut s)));

    for (name, text) in &ctx.instructions {
        s.push_str(&format!(
            "\n\n<project_instructions project=\"{name}\">\n{}\n</project_instructions>",
            text.trim()
        ));
    }
    for p in ctx
        .projects
        .iter()
        .filter(|p| !p.instructions.trim().is_empty())
    {
        s.push_str(&format!(
            "\n\n<project_notes project=\"{}\">\n{}\n</project_notes>",
            p.name,
            p.instructions.trim()
        ));
    }
    out.push((Section::Rules, std::mem::take(&mut s)));
    if !ctx.skills.is_empty() {
        s.push_str("\n\n<available_skills>\nSkills are expert instructions for specific tasks, written by the user or people they trust. Before you answer or act on a request that matches a skill's description, call the skill tool with that name and follow what it says instead of relying on memory. Loading a skill is cheap, so load one whenever it plausibly applies.\n");
        for (name, desc) in &ctx.skills {
            s.push_str(&format!("- {name}: {desc}\n"));
        }
        s.push_str("</available_skills>");
    }
    out.push((Section::Skills, std::mem::take(&mut s)));
    if !ctx.sibling_chats.is_empty() {
        s.push_str("\n\n<project_chats>\nOther chats in these projects, most recent first. When the task builds on \
            work done in one of them (an API another chat wrote, a decision made there), read it with read_chat \
            instead of guessing; project_chats lists more and can search them.\n");
        for c in &ctx.sibling_chats {
            s.push_str(&format!("- {c}\n"));
        }
        s.push_str("</project_chats>");
    }
    out.push((Section::Base, std::mem::take(&mut s)));
    if !ctx.memories.is_empty() {
        s.push_str("\n\n<memories>\nWhat you remember about the user and their projects. Follow these unless the user says otherwise:\n");
        for m in &ctx.memories {
            s.push_str(&format!("- {m}\n"));
        }
        s.push_str("</memories>");
    }
    out.push((Section::Memories, s));
    out
}

pub fn to_wire_compacted(
    messages: &[Message],
    provider_id: &str,
    summary: Option<(&str, i64)>,
) -> Vec<WireMessage> {
    let Some((text, upto)) = summary else {
        return to_wire(messages, provider_id);
    };
    let kept: Vec<Message> = messages
        .iter()
        .filter(|m| m.created_at > upto)
        .cloned()
        .collect();
    let mut wire = to_wire(&kept, provider_id);
    let note = WirePart::Text(format!(
        "<conversation_summary>\nEarlier parts of this conversation, summarized:\n{text}\n</conversation_summary>"
    ));
    match wire.first_mut() {
        Some(first) if first.role == WireRole::User => first.parts.insert(0, note),
        _ => wire.insert(
            0,
            WireMessage {
                role: WireRole::User,
                parts: vec![note],
            },
        ),
    }
    wire
}

pub fn add_skill_hints(wire: &mut [WireMessage], skills: &[(String, String)]) {
    for m in wire.iter_mut().filter(|m| m.role == WireRole::User) {
        let said = m
            .parts
            .iter()
            .filter_map(|p| match p {
                WirePart::Text(t) if !t.starts_with('<') => Some(t.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        let hints: Vec<String> = matching_skills(&said, skills)
            .into_iter()
            .filter(|(name, _)| !said.trim_start().starts_with(&format!("/{name}")))
            .map(|(name, word)| {
                format!(
                    "<skill_hint>The request mentions \"{word}\", which the skill {name} covers. Load it with the \
                     skill tool before answering.</skill_hint>"
                )
            })
            .collect();
        if !hints.is_empty() {
            m.parts.push(WirePart::Text(hints.join("\n")));
        }
    }
}

pub fn describe_images(wire: &mut [WireMessage]) {
    for part in wire.iter_mut().flat_map(|m| &mut m.parts) {
        if matches!(part, WirePart::Image { .. }) {
            *part = WirePart::Text(
                "[The user attached an image here, but this model can't see images. Say so if it matters.]"
                    .into(),
            );
        }
    }
}

fn answers_tools(m: &WireMessage) -> bool {
    m.parts
        .iter()
        .any(|p| matches!(p, WirePart::ToolResult { .. }))
}

pub const CHECK_TAG: &str = "<check id=\"";

pub fn step_text(part: &Part) -> Option<String> {
    match part {
        Part::Step {
            kind: StepKind::Check,
            ..
        } => None,
        Part::Step {
            index,
            total,
            title,
            text,
            ..
        } => Some(format!(
            "<workflow_step name=\"{title}\" number=\"{} of {total}\">\n{text}\n</workflow_step>",
            index + 1
        )),
        Part::Tool { call } if call.name == "terminal" => {
            let said = call.output.as_deref().unwrap_or_default().trim();
            Some(format!(
                "<background_command id=\"{}\" command=\"{}\" state=\"{}\">\n{}\n</background_command>\nThis \
                 command, which you left running, has ended. Carry on with what you were waiting for. If nothing is \
                 left to do, say how it went in a sentence or two.",
                call.input["id"].as_str().unwrap_or_default(),
                call.input["command"].as_str().unwrap_or_default(),
                call.input["state"].as_str().unwrap_or("ended"),
                if said.is_empty() { "(no output)" } else { said }
            ))
        }
        Part::Tool { call } => {
            let passed = matches!(
                call.meta,
                Some(ToolMeta::Command {
                    exit_code: Some(0),
                    ..
                })
            );
            let said = call
                .output
                .as_deref()
                .or(call.error.as_deref())
                .unwrap_or("(no output)");
            Some(format!(
                "{CHECK_TAG}{}\" command=\"{}\" result=\"{}\">\n{}\n</check>",
                call.id,
                call.input["command"].as_str().unwrap_or_default(),
                if passed { "passed" } else { "failed" },
                said.trim()
            ))
        }
        _ => None,
    }
}

fn say(out: &mut Vec<WireMessage>, parts: Vec<WirePart>) {
    match out.last_mut() {
        Some(before) if before.role == WireRole::User && !answers_tools(before) => {
            before.parts.extend(parts)
        }
        _ => out.push(WireMessage {
            role: WireRole::User,
            parts,
        }),
    }
}

pub fn to_wire(messages: &[Message], provider_id: &str) -> Vec<WireMessage> {
    let mut out: Vec<WireMessage> = Vec::new();
    for m in messages {
        match m.role {
            Role::User if crate::media::is_order(m) => {}
            Role::User => {
                let parts: Vec<WirePart> = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::Text { text } => Some(WirePart::Text(text.clone())),
                        Part::Step { .. } | Part::Tool { .. } => step_text(p).map(WirePart::Text),
                        Part::Image {
                            media_type, data, ..
                        } if !data.is_empty() => Some(WirePart::Image {
                            media_type: media_type.clone(),
                            data: data.clone(),
                        }),
                        Part::File { path, content } => Some(WirePart::Text(format!(
                            "<file path=\"{path}\">\n{content}\n</file>"
                        ))),
                        _ => None,
                    })
                    .collect();
                if parts.is_empty() {
                    continue;
                }
                say(&mut out, parts);
            }
            Role::Assistant => {
                let same = m.provider_id.as_deref() == Some(provider_id);
                let mut turn: Vec<WirePart> = Vec::new();
                let mut results: Vec<WirePart> = Vec::new();
                let flush = |turn: &mut Vec<WirePart>,
                             results: &mut Vec<WirePart>,
                             out: &mut Vec<WireMessage>| {
                    if !turn.is_empty() {
                        out.push(WireMessage {
                            role: WireRole::Assistant,
                            parts: std::mem::take(turn),
                        });
                    }
                    if !results.is_empty() {
                        out.push(WireMessage {
                            role: WireRole::User,
                            parts: std::mem::take(results),
                        });
                    }
                };
                for p in &m.parts {
                    let starts_turn = matches!(p, Part::Text { .. } | Part::Thinking { .. });
                    if starts_turn && !results.is_empty() {
                        flush(&mut turn, &mut results, &mut out);
                    }
                    match p {
                        Part::Text { text } => turn.push(WirePart::Text(text.clone())),
                        Part::Media {
                            kind, file, prompt, ..
                        } => {
                            flush(&mut turn, &mut results, &mut out);
                            say(
                                &mut out,
                                vec![WirePart::Text(crate::media::note(*kind, file, prompt))],
                            );
                        }
                        Part::Thinking { text, opaque, .. } if same => {
                            turn.push(WirePart::Thinking {
                                text: text.clone(),
                                opaque: opaque.clone(),
                            })
                        }
                        Part::Tool { call } => {
                            turn.push(WirePart::ToolCall {
                                id: call.id.clone(),
                                name: call.name.clone(),
                                input: call.input.clone(),
                                opaque: if same { call.opaque.clone() } else { None },
                            });
                            let (content, is_error) = match call.status {
                                ToolStatus::Done => {
                                    (call.output.clone().unwrap_or_default(), false)
                                }
                                ToolStatus::Error => (
                                    call.error.clone().unwrap_or_else(|| "Tool failed.".into()),
                                    true,
                                ),
                                ToolStatus::Denied => (
                                    call.error
                                        .clone()
                                        .unwrap_or_else(|| "The user denied this action.".into()),
                                    true,
                                ),
                                _ => (
                                    "The run was stopped before this tool finished.".into(),
                                    true,
                                ),
                            };
                            results.push(WirePart::ToolResult {
                                call_id: call.id.clone(),
                                name: call.name.clone(),
                                content,
                                is_error,
                            });
                        }
                        _ => {}
                    }
                }
                flush(&mut turn, &mut results, &mut out);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ToolCall;
    use serde_json::json;

    fn tool(id: &str, status: ToolStatus) -> Part {
        Part::Tool {
            call: ToolCall {
                id: id.into(),
                name: "read_file".into(),
                input: json!({}),
                status,
                output: Some("ok".into()),
                error: None,
                duration_ms: None,
                meta: None,
                checks: None,
                opaque: Some(json!({ "thoughtSignature": "s" })),
                cut: None,
            },
        }
    }

    #[test]
    fn workflow_steps_and_checks_become_one_question() {
        let m = |role: Role, parts: Vec<Part>| Message {
            id: "m".into(),
            chat_id: "c".into(),
            role,
            parts,
            model: None,
            provider_id: None,
            usage: None,
            created_at: 1,
            duration_ms: None,
        };
        let step = |kind: StepKind, text: &str| Part::Step {
            index: 1,
            total: 3,
            kind,
            title: "Test".into(),
            round: None,
            rounds: None,
            text: text.into(),
        };
        let Part::Tool { mut call } = tool("check_1", ToolStatus::Done) else {
            unreachable!()
        };
        call.input = json!({ "command": "make test" });
        call.output = Some("1 failed".into());
        call.meta = Some(ToolMeta::Command {
            command: "make test".into(),
            cwd: "/".into(),
            exit_code: Some(1),
            changed: None,
            terminal: None,
            files: None,
        });
        let list = [
            m(
                Role::Assistant,
                vec![Part::Text {
                    text: "built".into(),
                }],
            ),
            m(
                Role::User,
                vec![step(StepKind::Check, ""), Part::Tool { call }],
            ),
            m(Role::User, vec![step(StepKind::Fix, "fix it")]),
        ];
        let wire = to_wire(&list, "p");
        assert_eq!(wire.len(), 2);
        assert_eq!(wire[1].role, WireRole::User);
        let said: Vec<&str> = wire[1]
            .parts
            .iter()
            .map(|p| match p {
                WirePart::Text(t) => t.as_str(),
                _ => panic!(),
            })
            .collect();
        assert_eq!(
            said,
            [
                "<check id=\"check_1\" command=\"make test\" result=\"failed\">\n1 failed\n</check>",
                "<workflow_step name=\"Test\" number=\"2 of 3\">\nfix it\n</workflow_step>"
            ]
        );
    }

    #[test]
    fn summary_replaces_older_messages() {
        let m = |id: &str, role: Role, at: i64, text: &str| Message {
            id: id.into(),
            chat_id: "c".into(),
            role,
            parts: vec![Part::Text { text: text.into() }],
            model: None,
            provider_id: None,
            usage: None,
            created_at: at,
            duration_ms: None,
        };
        let msgs = vec![
            m("1", Role::User, 1, "old question"),
            m("2", Role::Assistant, 2, "old answer"),
            m("3", Role::User, 3, "new question"),
        ];
        let wire = to_wire_compacted(&msgs, "p", Some(("they asked before", 2)));
        assert_eq!(wire.len(), 1);
        assert!(matches!(&wire[0].parts[0], WirePart::Text(t) if t.contains("they asked before")));
        assert!(matches!(&wire[0].parts[1], WirePart::Text(t) if t == "new question"));
        assert_eq!(to_wire_compacted(&msgs, "p", None).len(), 3);
    }

    #[test]
    fn hints_skills_by_distinctive_words() {
        let skills = vec![
            ("implement-lenis-scroll".to_string(), String::new()),
            ("react-bits".to_string(), String::new()),
            ("frontend-design".to_string(), String::new()),
        ];
        let hits = matching_skills(
            "How do I add smooth scrolling with Lenis to Next.js?",
            &skills,
        );
        assert_eq!(
            hits.iter().map(|h| h.0).collect::<Vec<_>>(),
            vec!["implement-lenis-scroll"]
        );
        assert!(matching_skills("make my frontend look better in react", &skills).is_empty());
        assert_eq!(
            matching_skills("an aurora from react bits", &skills)[0].0,
            "react-bits"
        );
    }

    #[test]
    fn splits_turns_around_tool_results() {
        let msgs = vec![
            Message {
                id: "u".into(),
                chat_id: "c".into(),
                role: Role::User,
                parts: vec![Part::Text { text: "hi".into() }],
                model: None,
                provider_id: None,
                usage: None,
                created_at: 0,
                duration_ms: None,
            },
            Message {
                id: "a".into(),
                chat_id: "c".into(),
                role: Role::Assistant,
                parts: vec![
                    Part::Thinking {
                        text: "t".into(),
                        duration_ms: None,
                        streaming: None,
                        opaque: Some(json!({"signature": "x"})),
                    },
                    Part::Text {
                        text: "looking".into(),
                    },
                    tool("1", ToolStatus::Done),
                    tool("2", ToolStatus::Running),
                    Part::Text {
                        text: "done".into(),
                    },
                ],
                model: None,
                provider_id: Some("anthropic".into()),
                usage: None,
                created_at: 1,
                duration_ms: None,
            },
        ];
        let wire = to_wire(&msgs, "anthropic");
        assert_eq!(wire.len(), 4);
        assert_eq!(wire[1].parts.len(), 4);
        assert!(matches!(
            &wire[2].parts[1],
            WirePart::ToolResult { is_error: true, .. }
        ));
        assert!(matches!(&wire[3].parts[0], WirePart::Text(t) if t == "done"));

        let other = to_wire(&msgs, "openai");
        assert_eq!(other[1].parts.len(), 3);
        assert!(matches!(
            &other[1].parts[1],
            WirePart::ToolCall { opaque: None, .. }
        ));
    }

    #[test]
    fn pictures_made_in_between_reach_the_model_as_a_note() {
        use crate::domain::{MediaKind, MediaRequest, MediaShape};
        let msg = |role, at, parts| Message {
            id: format!("m{at}"),
            chat_id: "c".into(),
            role,
            parts,
            model: None,
            provider_id: Some("p".into()),
            usage: None,
            created_at: at,
            duration_ms: None,
        };
        let text = |t: &str| Part::Text { text: t.into() };
        let order = |n| {
            vec![
                Part::Image {
                    media_type: "image/png".into(),
                    data: "YWJj".into(),
                    name: None,
                    cut: None,
                },
                Part::Create {
                    request: MediaRequest {
                        kind: MediaKind::Image,
                        provider_id: "studio".into(),
                        model_id: "sd-turbo".into(),
                        shape: MediaShape::Square,
                        seconds: None,
                    },
                    base: Default::default(),
                    literal: None,
                },
                text(n),
            ]
        };
        let made = |n: &str| {
            vec![Part::Media {
                kind: MediaKind::Image,
                file: format!("{n}.png"),
                shape: MediaShape::Square,
                prompt: n.into(),
                from: None,
                how: Default::default(),
                helper: None,
                remote: None,
            }]
        };
        let wire = to_wire(
            &[
                msg(Role::User, 1, order("boat")),
                msg(Role::Assistant, 2, made("boat")),
                msg(Role::User, 3, order("tree")),
                msg(Role::Assistant, 4, made("tree")),
                msg(Role::User, 5, vec![text("Use the first one.")]),
            ],
            "p",
        );
        assert_eq!(wire.len(), 1);
        assert_eq!(wire[0].role, WireRole::User);
        let said: Vec<&str> = wire[0]
            .parts
            .iter()
            .map(|p| match p {
                WirePart::Text(t) => t.as_str(),
                _ => "?",
            })
            .collect();
        assert_eq!(said.len(), 3);
        assert!(said[0].contains("boat.png") && said[1].contains("tree.png"));
        assert_eq!(said[2], "Use the first one.");
    }
}
