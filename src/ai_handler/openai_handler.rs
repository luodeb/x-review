use crate::ai_handler::{AiHandler, ToolDef};
use crate::config::AiConfig;
use crate::error::{Result, XReviewError};
use async_trait::async_trait;
use serde_json::{Value, json};

pub struct OpenAiHandler {
    api_key: String,
    base_url: String,
    default_model: String,
    fallback_models: Vec<String>,
    temperature: f32,
    max_tokens: u32,
    client: reqwest::Client,
}

impl OpenAiHandler {
    pub fn new(config: &AiConfig) -> Result<Self> {
        let api_key = config.api_key.as_deref().ok_or_else(|| {
            XReviewError::Config("AI API key not set. Set X_REVIEW_AI_API_KEY in .env".into())
        })?;

        let base_url = config
            .base_url
            .as_deref()
            .unwrap_or("https://api.openai.com/v1")
            .trim_end_matches('/')
            .to_string();

        Ok(Self {
            api_key: api_key.to_string(),
            base_url,
            default_model: config.model.clone(),
            fallback_models: config.fallback_models.clone(),
            temperature: config.temperature,
            max_tokens: config.max_tokens,
            client: reqwest::Client::new(),
        })
    }

    fn build_initial_messages(system: &str, user: &str) -> Vec<Value> {
        vec![
            json!({"role": "system", "content": system}),
            json!({"role": "user", "content": user}),
        ]
    }

    async fn do_completion_raw(
        &self,
        model: &str,
        messages: Vec<Value>,
        tools_json: Option<&Vec<Value>>,
    ) -> Result<Value> {
        let mut body = json!({
            "model": model,
            "temperature": self.temperature,
            "max_completion_tokens": self.max_tokens,
            "messages": messages,
        });

        if let Some(tools) = tools_json {
            body["tools"] = json!(tools);
            body["tool_choice"] = json!("auto");
        }

        let url = format!("{}/chat/completions", self.base_url);

        let resp = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await
            .map_err(|e| XReviewError::AiHandler(format!("HTTP request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(XReviewError::AiHandler(format!(
                "API error (status={status}): {text}"
            )));
        }

        resp.json::<Value>()
            .await
            .map_err(|e| XReviewError::AiHandler(format!("Parse response: {e}")))
    }

    async fn do_completion_with_tools(
        &self,
        model: &str,
        system: &str,
        user: &str,
        tool_defs: &[ToolDef],
    ) -> Result<String> {
        let mut messages = Self::build_initial_messages(system, user);

        // Build tools JSON for the API
        let tools_json: Vec<Value> = tool_defs
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    }
                })
            })
            .collect();

        let tools_ref = if tools_json.is_empty() {
            None
        } else {
            Some(&tools_json)
        };

        let max_rounds = 100;
        for round in 0..max_rounds {
            // On the last round, tell the AI to stop using tools and summarize
            let current_tools = if round == max_rounds - 1 {
                messages.push(json!({
                    "role": "user",
                    "content": "你已经达到了最大工具调用轮次上限，不需要再查找更多信息了。请直接根据目前已有的信息，总结你的 review 结论。"
                }));
                None
            } else {
                tools_ref
            };

            let response = self
                .do_completion_raw(model, messages.clone(), current_tools)
                .await?;

            let choice = response["choices"][0].as_object().ok_or_else(|| {
                XReviewError::AiHandler("No choices in response".into())
            })?;
            let msg = &choice["message"];

            // Check for tool calls
            let tool_calls = match msg["tool_calls"].as_array() {
                Some(calls) if !calls.is_empty() => calls,
                _ => {
                    // No tool calls — return the text content
                    return msg["content"]
                        .as_str()
                        .ok_or_else(|| XReviewError::AiHandler("AI returned no content".into()))
                        .map(|s| s.to_string());
                }
            };

            eprintln!(
                "  Round {round}: AI called {} tool(s)",
                tool_calls.len()
            );

            // Append the full assistant message (preserving reasoning_content for DeepSeek)
            messages.push(msg.clone());

            // Execute each tool call and append results
            for tc in tool_calls {
                let tool_name = tc["function"]["name"].as_str().unwrap_or("unknown");
                let tool_args = tc["function"]["arguments"].as_str().unwrap_or("{}");

                eprintln!("    -> {tool_name}({tool_args})");

                let result = match tool_defs.iter().find(|t| t.name == tool_name) {
                    Some(def) => (def.execute)(tool_name, tool_args),
                    None => format!("Error: unknown tool '{tool_name}'"),
                };

                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": tc["id"],
                    "content": result,
                }));
            }
        }

        Err(XReviewError::AiHandler(
            "Exceeded maximum tool-call rounds".into(),
        ))
    }
}

#[async_trait]
impl AiHandler for OpenAiHandler {
    async fn complete(&self, system: &str, user: &str) -> Result<String> {
        self.do_completion_with_tools(&self.default_model, system, user, &[])
            .await
    }

    async fn complete_with_tools(
        &self,
        system: &str,
        user: &str,
        tools: Vec<ToolDef>,
    ) -> Result<String> {
        match self
            .do_completion_with_tools(&self.default_model, system, user, &tools)
            .await
        {
            Ok(result) => Ok(result),
            Err(e) if !self.fallback_models.is_empty() => {
                tracing::warn!("Primary model with tools failed: {e}, trying fallbacks...");
                for model in &self.fallback_models {
                    match self
                        .do_completion_with_tools(model, system, user, &tools)
                        .await
                    {
                        Ok(result) => {
                            tracing::info!("Fallback model '{model}' with tools succeeded");
                            return Ok(result);
                        }
                        Err(fe) => {
                            tracing::warn!("Fallback model '{model}' with tools failed: {fe}");
                        }
                    }
                }
                Err(e)
            }
            Err(e) => Err(e),
        }
    }
}
