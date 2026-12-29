use std::io::Write;

fn main() {
    let asked = std::env::current_exe().expect("its own path").with_file_name("asked");
    let pcm = "AAAA".repeat(8000);
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let request: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        let (id, op) = (&request["id"], request["op"].as_str().unwrap_or_default());
        if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(&asked) {
            let _ = writeln!(log, "{op} {}", request["text"].as_str().unwrap_or_default());
        }
        match op {
            "hear" => println!(r#"{{"id":{id},"text":"words of the stand-in"}}"#),
            "say" => println!(r#"{{"id":{id},"pcm":"{pcm}","rate":8000,"mouth":"0303030303"}}"#),
            _ => println!(r#"{{"id":{id}}}"#),
        }
    }
}
