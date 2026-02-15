use async_openai::{Client, config::OpenAIConfig};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    env, fs,
    process::{self, Command},
};

#[derive(Parser)]
#[command(author, version, about)]
struct Args {
    #[arg(short = 'p', long)]
    prompt: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let base_url = env::var("OPENROUTER_BASE_URL")
        .unwrap_or_else(|_| "https://openrouter.ai/api/v1".to_string());

    let api_key = env::var("OPENROUTER_API_KEY").unwrap_or_else(|_| {
        eprintln!("OPENROUTER_API_KEY is not set");
        process::exit(1);
    });

    let config = OpenAIConfig::new()
        .with_api_base(base_url)
        .with_api_key(api_key);

    let client = Client::with_config(config);

    let mut request = json!({
        "messages": [
        {
            "role": "user",
            "content": args.prompt
        }
        ],
        "model": "anthropic/claude-haiku-4.5",
        "tools": [{
            "type": "function",
            "function": {
                "name": "Read",
                "description": "Read and return the contents of a file",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "The path to the file to read"
                        }
                    },
                    "required": ["file_path"]
                }
            }
        },{
            "type": "function",
            "function": {
                "name": "Write",
                "description": "Write content to a file",
                "parameters": {
                    "type": "object",
                    "required": ["file_path", "content"],
                    "properties": {
                        "file_path": {
                            "type": "string",
                            "description": "The path of the file to write to"
                        },
                        "content": {
                            "type": "string",
                            "description": "The content to write to the file"
                        }
                    }
                }
            }
        },{
            "type": "function",
            "function": {
                "name": "Bash",
                "description": "Execute a shell command",
                "parameters": {
                    "type": "object",
                    "required": ["command"],
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "The command to execute"
                        }
                    }
                }
            }
        }],
    });
    let mut response: Value;
    // let mut messages = request["messages"].as_array().expect("messages");
    loop {
        response = client.chat().create_byot(request.clone()).await?;

        if let Some(message) = response
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|arr| arr.get(0))
            .and_then(|choice| choice.get("message"))
        {
            if let Some(messages) = request.get_mut("messages").and_then(Value::as_array_mut) {
                messages.push(message.clone());
            }
        }
        // if let Some(content) = response["choices"][0]["message"]["content"].as_str() {
        //     print!("{}", content);
        // }
        if let Some(tool_calls) = response["choices"][0]["message"]["tool_calls"].as_array() {
            for call in tool_calls {
                let function_name = call["function"]["name"]
                    .as_str()
                    .ok_or("function name error")?;
                match function_name {
                    "Read" => {
                        let id = call["id"].as_str().ok_or("id error")?;
                        let arguments_str = call["function"]["arguments"]
                            .as_str()
                            .ok_or("arguments error")?;
                        let arguments: Value = serde_json::from_str(arguments_str)?;
                        let file_path = arguments["file_path"].as_str().ok_or("file path error")?;

                        let content = fs::read_to_string(file_path)?;
                        if let Some(messages) =
                            request.get_mut("messages").and_then(Value::as_array_mut)
                        {
                            messages.push(json!({
                                "role": "tool",
                                "tool_call_id": id,
                                "content": content,
                            }));
                        }
                    }
                    "Write" => {
                        let id = call["id"].as_str().ok_or("id error")?;
                        let arguments_str = call["function"]["arguments"]
                            .as_str()
                            .ok_or("arguments error")?;
                        let arguments: Value = serde_json::from_str(arguments_str)?;
                        let file_path = arguments["file_path"].as_str().ok_or("file path error")?;
                        let content = arguments["content"].as_str().ok_or("content error")?;
                        match fs::write(file_path, content) {
                            Ok(_) => {
                                eprintln!("content: {:?}", content);
                                if let Some(messages) =
                                    request.get_mut("messages").and_then(Value::as_array_mut)
                                {
                                    messages.push(json!({
                                        "role": "tool",
                                        "tool_call_id": id,
                                        "content": content,
                                    }));
                                }
                            }
                            Err(e) => {
                                eprintln!("{:?}", e);
                            }
                        }
                    }
                    "Bash" => {
                        let id = call["id"].as_str().ok_or("id error")?;
                        let arguments_str = call["function"]["arguments"]
                            .as_str()
                            .ok_or("arguments error")?;
                        let arguments: Value = serde_json::from_str(arguments_str)?;
                        let command = arguments["command"]
                            .as_str()
                            .ok_or("command parsing error")?;
                        eprintln!("command: {:?}", command);

                        match Command::new("sh").arg("-c").arg(command).output() {
                            Ok(output) => {
                                eprintln!("output: {:?}", output);
                                if let Some(messages) =
                                    request.get_mut("messages").and_then(Value::as_array_mut)
                                {
                                    messages.push(json!({
                                        "role": "tool",
                                        "tool_call_id": id,
                                        "content": String::from_utf8_lossy(&output.stdout),
                                    }));
                                }
                            }
                            Err(e) => {
                                eprintln!("{:?}", e);
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else {
            break;
        }
    }
    println!(
        "{}",
        response["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
    );

    Ok(())
}
