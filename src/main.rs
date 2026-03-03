use serde::{Deserialize, Serialize};
use std::io::{self, Write as _};
use std::{env, fs, path::Path};

const SYSTEM: &str = r#"You are a coding agent with 4 tools. Use XML tags to call them:

<read>src/main.rs</read>
<write path="test.txt">hello world</write>
<ls>.</ls>
<grep dir=".">fn main</grep>

Rules: Use ONE tool per message. After seeing the result, decide next step. When the task is complete, reply normally without any XML tags."#;

const MAX_TURNS: usize = 20;
const MAX_RESULT_CHARS: usize = 3000;
const MAX_CONTEXT_CHARS: usize = 24000; // ~6000 tokens, leaves room in 8k context

#[derive(Serialize, Deserialize, Clone)]
struct Message {
    role: String,
    content: String,
}

enum Tool {
    Read(String),
    Write { path: String, content: String },
    Ls(String),
    Grep { dir: String, pattern: String },
}

// --- Tool parsing ---

fn extract_between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(text[start..end].to_string())
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=\"", attr);
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}

fn parse_tool(text: &str) -> Option<Tool> {
    if text.contains("<read>") {
        return extract_between(text, "<read>", "</read>").map(|p| Tool::Read(p.trim().into()));
    }

    if text.contains("<write") {
        let tag_start = text.find("<write")?;
        let tag_close = text[tag_start..].find('>')? + tag_start;
        let tag = &text[tag_start..=tag_close];
        let path = extract_attr(tag, "path")?;
        let content_end = text.find("</write>")?;
        let content = text[tag_close + 1..content_end].to_string();
        return Some(Tool::Write { path, content });
    }

    if text.contains("<ls>") {
        return extract_between(text, "<ls>", "</ls>").map(|d| Tool::Ls(d.trim().into()));
    }
    if text.contains("<ls/>") || text.contains("<ls />") {
        return Some(Tool::Ls(".".into()));
    }

    if text.contains("<grep") {
        let tag_start = text.find("<grep")?;
        let tag_close = text[tag_start..].find('>')? + tag_start;
        let tag = &text[tag_start..=tag_close];
        let dir = extract_attr(tag, "dir").unwrap_or_else(|| ".".into());
        let content_end = text.find("</grep>")?;
        let pattern = text[tag_close + 1..content_end].trim().to_string();
        return Some(Tool::Grep { dir, pattern });
    }

    None
}

// --- Tool execution ---

fn exec_tool(tool: &Tool) -> String {
    match tool {
        Tool::Read(path) => match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => format!("Error: {}", e),
        },
        Tool::Write { path, content } => {
            if let Some(parent) = Path::new(path).parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = fs::create_dir_all(parent);
                }
            }
            match fs::write(path, content) {
                Ok(_) => format!("OK: wrote {} bytes to {}", content.len(), path),
                Err(e) => format!("Error: {}", e),
            }
        }
        Tool::Ls(dir) => {
            let mut out = String::new();
            match fs::read_dir(dir) {
                Ok(entries) => {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let name = p.file_name().unwrap_or_default().to_string_lossy();
                        if name.starts_with('.') {
                            continue;
                        }
                        let kind = if p.is_dir() { "d" } else { "f" };
                        out.push_str(&format!("{} {}\n", kind, name));
                    }
                }
                Err(e) => out = format!("Error: {}", e),
            }
            out
        }
        Tool::Grep { dir, pattern } => {
            let mut out = String::new();
            grep_recursive(dir, pattern, &mut out);
            if out.is_empty() {
                "No matches found.".into()
            } else {
                out
            }
        }
    }
}

fn grep_recursive(dir: &str, pattern: &str, out: &mut String) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(name) = path.file_name() {
            let n = name.to_string_lossy();
            if n.starts_with('.') || n == "target" {
                continue;
            }
        }
        if path.is_dir() {
            grep_recursive(&path.to_string_lossy(), pattern, out);
        } else if let Ok(content) = fs::read_to_string(&path) {
            for (i, line) in content.lines().enumerate() {
                if line.contains(pattern) {
                    out.push_str(&format!("{}:{}: {}\n", path.display(), i + 1, line));
                    if out.len() > MAX_RESULT_CHARS {
                        return;
                    }
                }
            }
        }
    }
}

// --- Ollama API ---

fn list_models(url: &str) -> Result<Vec<String>, String> {
    let resp = ureq::get(&format!("{}/api/tags", url))
        .call()
        .map_err(|e| format!("Ollama error: {}", e))?;
    let json: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("JSON parse error: {}", e))?;
    let models = json["models"]
        .as_array()
        .ok_or("No models found")?
        .iter()
        .filter_map(|m| m["name"].as_str().map(|s| s.to_string()))
        .collect();
    Ok(models)
}

fn call_ollama(url: &str, model: &str, messages: &[Message]) -> Result<String, String> {
    let body = serde_json::json!({
        "model": model,
        "messages": messages,
        "stream": false,
    });

    let resp = ureq::post(&format!("{}/api/chat", url))
        .send_json(&body)
        .map_err(|e| format!("Ollama error: {}", e))?;

    let json: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("JSON parse error: {}", e))?;

    json["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("Unexpected response: {}", json))
}

// --- Context management ---

fn total_chars(messages: &[Message]) -> usize {
    messages.iter().map(|m| m.content.len()).sum()
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}...\n[truncated, {} chars total]", &s[..max], s.len())
    }
}

fn trim_context(messages: &mut Vec<Message>) {
    // Keep: [0]=system, [1]=original task, then newest turns
    while messages.len() > 4 && total_chars(messages) > MAX_CONTEXT_CHARS {
        // Remove oldest assistant+user pair (indices 2,3)
        messages.remove(2);
        if messages.len() > 2 {
            messages.remove(2);
        }
    }
}

// --- Agent loop for a single task ---

fn run_task(task: &str, model: &str, url: &str) {
    let mut messages = vec![
        Message {
            role: "system".into(),
            content: SYSTEM.into(),
        },
        Message {
            role: "user".into(),
            content: task.to_string(),
        },
    ];

    for turn in 0..MAX_TURNS {
        trim_context(&mut messages);

        let response = match call_ollama(url, model, &messages) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[agent] error: {}", e);
                break;
            }
        };

        match parse_tool(&response) {
            Some(tool) => {
                let tool_name = match &tool {
                    Tool::Read(p) => format!("read {}", p),
                    Tool::Write { path, .. } => format!("write {}", path),
                    Tool::Ls(d) => format!("ls {}", d),
                    Tool::Grep { dir, pattern } => format!("grep '{}' in {}", pattern, dir),
                };
                eprintln!("[turn {}/{}] tool: {}", turn + 1, MAX_TURNS, tool_name);

                let result = exec_tool(&tool);
                let result = truncate(&result, MAX_RESULT_CHARS);

                messages.push(Message {
                    role: "assistant".into(),
                    content: response,
                });
                messages.push(Message {
                    role: "user".into(),
                    content: format!("[tool result]\n{}", result),
                });
            }
            None => {
                eprintln!("[turn {}/{}] done\n", turn + 1, MAX_TURNS);
                println!("{}", response);
                return;
            }
        }

        if turn == MAX_TURNS - 1 {
            eprintln!("[agent] max turns reached");
        }
    }
}

// --- Main ---

fn main() {
    let args: Vec<String> = env::args().collect();

    // Parse flags: --model, --url, --help
    let mut model = env::var("OLLAMA_MODEL").unwrap_or_else(|_| "qwen3.5:4b".into());
    let mut url = env::var("OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434".into());
    let mut task_parts = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                eprintln!("Usage: mini-agent [--model MODEL] [--url URL] [task]");
                eprintln!("  No task = interactive mode (REPL)");
                eprintln!("  With task = single run");
                eprintln!("\nEnv: OLLAMA_MODEL, OLLAMA_URL");
                std::process::exit(0);
            }
            "--model" if i + 1 < args.len() => {
                model = args[i + 1].clone();
                i += 2;
            }
            "--url" if i + 1 < args.len() => {
                url = args[i + 1].clone();
                i += 2;
            }
            _ => {
                task_parts.push(args[i].clone());
                i += 1;
            }
        }
    }

    eprintln!("[agent] model={} url={}", model, url);

    let task = task_parts.join(" ");
    if !task.is_empty() {
        // Single-shot mode
        eprintln!("[agent] task: {}\n", task);
        run_task(&task, &model, &url);
        return;
    }

    // Interactive REPL mode
    eprintln!("[agent] interactive mode");
    eprintln!("  Kontext sa maže po každej úlohe.");
    eprintln!("  /model — zmeniť model  |  /quit — ukončiť\n");
    loop {
        eprint!("> ");
        io::stderr().flush().unwrap();

        let mut input = String::new();
        if io::stdin().read_line(&mut input).unwrap() == 0 {
            break; // EOF
        }
        let input = input.trim();
        if input.is_empty() {
            continue;
        }
        if input == "/quit" {
            break;
        }
        if input == "/model" {
            match list_models(&url) {
                Ok(models) => {
                    eprintln!("\nDostupné modely:");
                    for (i, m) in models.iter().enumerate() {
                        let marker = if *m == model { " <-" } else { "" };
                        eprintln!("  {}. {}{}", i + 1, m, marker);
                    }
                    eprint!("\nVyber číslo: ");
                    io::stderr().flush().unwrap();
                    let mut choice = String::new();
                    if io::stdin().read_line(&mut choice).unwrap() == 0 {
                        break;
                    }
                    if let Ok(n) = choice.trim().parse::<usize>() {
                        if n >= 1 && n <= models.len() {
                            model = models[n - 1].clone();
                            eprintln!("[agent] model={}\n", model);
                        } else {
                            eprintln!("Neplatná voľba.\n");
                        }
                    } else {
                        eprintln!("Zrušené.\n");
                    }
                }
                Err(e) => eprintln!("Chyba: {}\n", e),
            }
            continue;
        }

        eprintln!();
        run_task(input, &model, &url);
        eprintln!();
    }
}
