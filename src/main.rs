use serde::{Deserialize, Serialize};
use std::io::{self, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::{env, fs, path::PathBuf, thread, time::Duration};

const SYSTEM: &str = r#"You are a coding agent. Always use tools to do work. Tools (XML tags, one per message):
<read>file</read>
<write path="file">content</write>
<ls>dir</ls>
<grep>pattern</grep>
Never output file contents directly — use <write> to create/edit files. When done, reply without tags."#;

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
    Grep(String),
}

// --- Tool parsing ---

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=\"", attr);
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}

fn parse_tag(text: &str, name: &str) -> Option<(Option<String>, String)> {
    let open = format!("<{}", name);
    let close = format!("</{}>", name);
    let tag_start = text.find(&open)?;
    let tag_close = text[tag_start..].find('>')? + tag_start;
    let tag = &text[tag_start..=tag_close];
    let attr = extract_attr(tag, "path")
        .or_else(|| extract_attr(tag, "file"))
        .or_else(|| extract_attr(tag, "dir"));
    let content = match text.find(&close) {
        Some(end) => text[tag_close + 1..end].to_string(),
        None => String::new(),
    };
    if attr.is_none() && content.trim().is_empty() {
        return None;
    }
    Some((attr, content))
}

fn parse_tool(text: &str) -> Option<Tool> {
    if text.contains("<read") {
        let (attr, content) = parse_tag(text, "read")?;
        let path = attr.unwrap_or_else(|| content.trim().into());
        return Some(Tool::Read(path));
    }

    if text.contains("<write") {
        let (attr, content) = parse_tag(text, "write")?;
        let path = attr?;
        return Some(Tool::Write { path, content });
    }

    if text.contains("<ls") {
        if text.contains("<ls/>") || text.contains("<ls />") {
            return Some(Tool::Ls(".".into()));
        }
        let (attr, content) = parse_tag(text, "ls")?;
        let dir = attr.unwrap_or_else(|| content.trim().into());
        return Some(Tool::Ls(if dir.is_empty() { ".".into() } else { dir }));
    }

    if text.contains("<grep") {
        let (_, content) = parse_tag(text, "grep")?;
        return Some(Tool::Grep(content.trim().into()));
    }

    None
}

// --- Tool execution ---

fn safe_path(path: &str) -> Result<PathBuf, String> {
    let cwd = env::current_dir().map_err(|e| format!("Error: {}", e))?;
    let resolved = cwd.join(path).canonicalize().unwrap_or_else(|_| cwd.join(path));
    if !resolved.starts_with(&cwd) {
        return Err(format!("Error: path '{}' is outside working directory", path));
    }
    Ok(resolved)
}

fn exec_tool(tool: &Tool) -> String {
    match tool {
        Tool::Read(path) => match safe_path(path) {
            Err(e) => e,
            Ok(p) => match fs::read_to_string(p) {
                Ok(c) => c,
                Err(e) => format!("Error: {}", e),
            },
        },
        Tool::Write { path, content } => match safe_path(path) {
            Err(e) => e,
            Ok(p) => {
                if let Some(parent) = p.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                match fs::write(&p, content) {
                    Ok(_) => format!("OK: wrote {} bytes to {}", content.len(), path),
                    Err(e) => format!("Error: {}", e),
                }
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
        Tool::Grep(pattern) => {
            let mut out = String::new();
            grep_recursive(".", pattern, &mut out);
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

        let spinning = Arc::new(AtomicBool::new(true));
        let flag = spinning.clone();
        let spinner = thread::spawn(move || {
            let frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
            let mut i = 0;
            while flag.load(Ordering::Relaxed) {
                eprint!("\r{} thinking...", frames[i % frames.len()]);
                io::stderr().flush().unwrap();
                i += 1;
                thread::sleep(Duration::from_millis(80));
            }
            eprint!("\r                \r");
            io::stderr().flush().unwrap();
        });

        let result = call_ollama(url, model, &messages);
        spinning.store(false, Ordering::Relaxed);
        let _ = spinner.join();

        let response = match result {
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
                    Tool::Grep(p) => format!("grep '{}'", p),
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

    // Set up workspace directory
    let workspace = PathBuf::from("workspace");
    if !workspace.exists() {
        fs::create_dir(&workspace).expect("Failed to create workspace/");
    }
    env::set_current_dir(&workspace).expect("Failed to chdir to workspace/");
    eprintln!("[agent] model={} url={}", model, url);
    eprintln!("[agent] workspace: {}", env::current_dir().unwrap().display());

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
