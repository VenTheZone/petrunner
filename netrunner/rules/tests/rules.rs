use nr_rules::{Her, aloud, is_answer, is_stop, speakable};
use serde_json::Value;
use std::time::{Duration, Instant};

fn strings(v: &Value) -> Vec<&str> {
    v.as_array().map(|a| a.iter().map(|s| s.as_str().unwrap()).collect()).unwrap_or_default()
}

fn parts(value: &str) -> Vec<String> {
    let c: Vec<char> = value.chars().collect();
    c.windows(c.len().min(4)).map(|w| w.iter().collect()).collect()
}

#[test]
fn every_case_of_the_data_file() {
    let tests: Value = serde_json::from_str(include_str!("speak-cases.json")).unwrap();
    let (mut ran, mut skipped, mut wrong) = (0, 0, vec![]);
    for test in tests.as_array().unwrap() {
        let name = test["test"].as_str().unwrap();
        if test["skip"].is_string() {
            skipped += 1;
            continue;
        }
        for case in test["cases"].as_array().unwrap() {
            ran += 1;
            let text = |key: &str| case[key].as_str();
            if let Some(reply) = text("aloud") {
                let said = aloud(reply, &strings(&case["secrets"])).unwrap();
                for part in strings(&case["never"]).iter().flat_map(|v| parts(v)) {
                    assert!(!said.join("\n").contains(&part), "{name}: {part:?} is heard of {reply:?}: {said:?}");
                }
                if said != strings(&case["lines"]) {
                    wrong.push(format!("{name}: aloud({reply:?})\n  want {}\n  got  {said:?}", case["lines"]));
                }
            } else if let Some(markdown) = text("speakable") {
                let said = speakable(markdown);
                if said != text("out").unwrap() {
                    wrong.push(format!("{name}: speakable({markdown:?})\n  want {}\n  got  {said:?}", case["out"]));
                }
            } else if let Some(heard) = text("stop").or(text("answer")) {
                let her = Her { name: text("name").unwrap(), default: text("default").unwrap() };
                let got = if case["stop"].is_string() { is_stop(heard, &her) } else { is_answer(heard, &her) };
                if got != case["want"].as_bool().unwrap() {
                    wrong.push(format!("{name}: {case} gave {got}"));
                }
            } else {
                for c in strings(&case["long"]) {
                    let run = c.repeat(case["count"].as_u64().unwrap() as usize);
                    for reply in [format!("Before {run} after."), format!("Before.\n\n{run} after.")] {
                        for read in [|r: &str| drop(speakable(r)), |r: &str| drop(aloud(r, &[]))] {
                            let start = Instant::now();
                            read(&reply);
                            assert!(start.elapsed() < Duration::from_secs(2), "{name}: {c:?} took {:?}", start.elapsed());
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {ran} cases:\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!((tests.as_array().unwrap().len(), skipped, ran), (68, 40, 526), "a case went missing");
}

#[test]
fn an_answer_past_the_limit_is_refused_and_not_cut() {
    assert!(aloud(&"a ".repeat(32_769), &[]).is_err());
    assert!(aloud(&"a ".repeat(32_768), &[]).is_ok());
    assert!(aloud(&format!("{}\n- b", "a".repeat(65_532)), &[]).is_err());
}

#[test]
fn an_empty_or_broken_name_stops_nothing_by_itself() {
    let her = Her { name: "", default: "" };
    assert!(is_stop("stop", &her) && !is_stop("netrunner", &her) && !is_stop("", &her));
    assert!(is_stop("stop", &Her { name: "...", default: "Netrunner" }));
}
