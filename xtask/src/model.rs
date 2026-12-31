use fos_json::{json, Value};
use std::{path::PathBuf, time::{Duration, Instant}};

// WHY: of 12 cheap ones in December 2026, none was as good and faster. With less thought it's as good at
// everyday requests, but the screens that it designs look plainer.
pub const DEFAULT: &str = "meta/muse-ember-1.1@low";
const TIMEOUT: Duration = Duration::from_secs(55);
const _: () = assert!(TIMEOUT.as_millis() < fos_net::GIVE_UP_AFTER_SILENCE_MS as u128, "the machine wouldn't hear why a call failed");

pub struct Model {
    pub name_and_effort: String,
    pub instructions: String,
    key: String,
    agent: ureq::Agent,
}

#[derive(Debug, Default)]
pub struct Answer {
    pub text: String,
    pub secs: f64,
    pub tokens_in: u64,
    pub tokens_in_kept_from_earlier_calls: u64,
    pub tokens_out: u64,
    pub dollars: Option<f64>,
}

impl Answer {
    pub fn with_its_cost_as_the_last_line(&self) -> String {
        format!("{}\ncost {}", self.text, self.dollars.map_or("unknown".into(), |c| c.to_string()))
    }
}

impl Model {
    pub fn choose(name: Option<&str>) -> Result<Option<Model>, String> {
        const SIMULATED: Option<Model> = None;
        if name == Some("simulated") {
            return Ok(SIMULATED);
        }
        match (Self::open(name.unwrap_or(DEFAULT)), name) {
            (Ok(m), _) => Ok(Some(m)),
            (Err(_), None) => Ok(SIMULATED),
            (Err(why), Some(_)) => Err(why),
        }
    }

    pub fn open(name: &str) -> Result<Model, String> {
        let path = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/frde-os/openrouter-key");
        let key = std::fs::read_to_string(&path).map_err(|e| format!("No OpenRouter key in {}: {e}", path.display()))?;
        let config = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build();
        Ok(Model { name_and_effort: name.into(), instructions: fos_harness::INSTRUCTIONS.into(), key: key.trim().into(), agent: config.into() })
    }

    pub fn ask(&self, request: &Value) -> Result<Answer, String> {
        let (name, effort) = self.name_and_effort.split_once('@').unwrap_or((&self.name_and_effort, ""));
        let body = question(name, effort, &self.instructions, request);
        let start = Instant::now();
        let sent = self
            .agent
            .post("https://openrouter.ai/api/v1/chat/completions")
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(body.to_string());
        let mut r = sent.map_err(|e| format!("OpenRouter can't be reached: {e}"))?;
        let status = r.status().as_u16();
        let text = r.body_mut().read_to_string().map_err(|e| format!("OpenRouter's answer was cut off: {e}"))?;
        let v: Value = fos_json::from_str(&text).unwrap_or_default();
        let choice = &v["choices"][0];
        // WHY: OpenRouter also puts a failure inside a successful answer.
        if let Some(why) = [&v["error"], &choice["error"]].iter().find_map(|e| e["message"].as_str()) {
            return Err(match status {
                401 => "OpenRouter refused the key".into(),
                402 => "the OpenRouter account is out of credit".into(),
                429 => "the model is busy".into(),
                _ => format!("OpenRouter: {why}"),
            });
        }
        let answer = choice["message"]["content"].as_str().unwrap_or("").trim();
        if answer.is_empty() {
            return Err(format!("the model sent an empty answer (status {status})"));
        }
        let usage = &v["usage"];
        Ok(Answer {
            text: answer.into(),
            secs: start.elapsed().as_secs_f64(),
            tokens_in: usage["prompt_tokens"].as_u64().unwrap_or(0),
            tokens_in_kept_from_earlier_calls: usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
            tokens_out: usage["completion_tokens"].as_u64().unwrap_or(0),
            dollars: usage["cost"].as_f64(),
        })
    }
}

fn question(name: &str, effort: &str, instructions: &str, request: &Value) -> Value {
    let mut body = json!({
        "model": name,
        "messages": [
            {"role": "system", "content": [{"type": "text", "text": instructions, "cache_control": {"type": "ephemeral"}}]},
            {"role": "user", "content": request.to_string()},
        ],
        "session_id": "instructions",
        "response_format": {"type": "json_object"},
        "provider": {"require_parameters": true, "data_collection": "deny", "zdr": true},
        "max_tokens": 8000,
    });
    if !effort.is_empty() {
        body["reasoning"] = json!({"effort": effort});
    }
    body
}

#[cfg(test)]
#[test]
fn what_it_cost_is_always_the_last_line() {
    let told = |text: &str, dollars| Answer { text: text.into(), dollars, ..Default::default() }.with_its_cost_as_the_last_line();
    assert_eq!((told("{}", Some(0.0012)), told("{}", None)), ("{}\ncost 0.0012".into(), "{}\ncost unknown".into()));
    assert_eq!(told("{}\ncost 0", None), "{}\ncost 0\ncost unknown", "a model says itself what it cost");
}

#[cfg(test)]
#[test]
fn nobody_keeps_what_the_model_is_asked() {
    let asked = question("a/b", "", "", &json!({}));
    assert_eq!((&asked["provider"]["zdr"], &asked["provider"]["data_collection"]), (&json!(true), &json!("deny")), "it can hold someone's mail");
}

#[cfg(test)]
#[test]
fn only_services_that_heed_every_option_are_asked() {
    assert_eq!(question("a/b", "low", "", &json!({}))["provider"]["require_parameters"], json!(true), "others may ignore that it has to be JSON, or how hard to think");
}

#[cfg(test)]
#[test]
fn only_the_instructions_are_marked_to_be_kept_ready() {
    let asked = |step: u64| question("a/b", "low", "Be kind.", &json!({"step": step}));
    let (one, two) = (asked(1), asked(2));
    let instructions = json!({"role": "system", "content": [{"type": "text", "text": "Be kind.", "cache_control": {"type": "ephemeral"}}]});
    assert_eq!((&one["messages"][0], &two["messages"][0]), (&instructions, &instructions));
    assert_eq!(one["messages"][1], json!({"role": "user", "content": "{\"step\":1}"}));
    let goes_to_the_service_that_has_them = one["session_id"].is_string() && one["session_id"] == two["session_id"];
    assert!(goes_to_the_service_that_has_them);
}
