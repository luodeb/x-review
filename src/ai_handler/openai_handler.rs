use crate::ai_handler::AiHandler;
use crate::config::AiConfig;
use crate::error::{Result, XReviewError};
use async_openai::config::OpenAIConfig;
use async_openai::Client;
use async_openai::types::{
    ChatCompletionRequestSystemMessageArgs,
    ChatCompletionRequestUserMessageArgs,
    CreateChatCompletionRequestArgs,
};
use async_trait::async_trait;

pub struct OpenAiHandler {
    client: Client<OpenAIConfig>,
    default_model: String,
    fallback_models: Vec<String>,
    temperature: f32,
    max_tokens: u32,
}

impl OpenAiHandler {
    pub fn new(config: &AiConfig) -> Result<Self> {
        let api_key = config.api_key.as_deref().ok_or_else(|| {
            XReviewError::Config("AI API key not set. Set X_REVIEW_AI_API_KEY in .env".into())
        })?;

        let mut openai_config = OpenAIConfig::new().with_api_key(api_key);
        if let Some(base_url) = &config.base_url {
            openai_config = openai_config.with_api_base(base_url);
        }

        let client = Client::with_config(openai_config);

        Ok(Self {
            client,
            default_model: config.model.clone(),
            fallback_models: config.fallback_models.clone(),
            temperature: config.temperature,
            max_tokens: config.max_tokens,
        })
    }

    async fn do_completion(&self, model: &str, system: &str, user: &str) -> Result<String> {
        let system_msg = ChatCompletionRequestSystemMessageArgs::default()
            .content(system)
            .build()
            .map_err(|e| XReviewError::AiHandler(format!("Build system message: {e}")))?
            .into();

        let user_msg = ChatCompletionRequestUserMessageArgs::default()
            .content(user)
            .build()
            .map_err(|e| XReviewError::AiHandler(format!("Build user message: {e}")))?
            .into();

        let request = CreateChatCompletionRequestArgs::default()
            .model(model)
            .temperature(self.temperature)
            .max_completion_tokens(self.max_tokens)
            .messages(vec![system_msg, user_msg])
            .build()
            .map_err(|e| XReviewError::AiHandler(format!("Build request: {e}")))?;

        let response = self.client.chat().create(request).await.map_err(|e| {
            XReviewError::AiHandler(format!("AI completion failed (model={model}): {e}"))
        })?;

        response
            .choices
            .first()
            .and_then(|c| c.message.content.clone())
            .ok_or_else(|| XReviewError::AiHandler("No response from AI".into()))
    }
}

#[async_trait]
impl AiHandler for OpenAiHandler {
    async fn complete(&self, system: &str, user: &str) -> Result<String> {
        match self.do_completion(&self.default_model, system, user).await {
            Ok(result) => Ok(result),
            Err(e) if !self.fallback_models.is_empty() => {
                tracing::warn!("Primary model failed: {e}, trying fallbacks...");
                for model in &self.fallback_models {
                    match self.do_completion(model, system, user).await {
                        Ok(result) => {
                            tracing::info!("Fallback model '{model}' succeeded");
                            return Ok(result);
                        }
                        Err(fe) => {
                            tracing::warn!("Fallback model '{model}' failed: {fe}");
                        }
                    }
                }
                Err(e)
            }
            Err(e) => Err(e),
        }
    }

    async fn complete_with_model(&self, model: &str, system: &str, user: &str) -> Result<String> {
        self.do_completion(model, system, user).await
    }
}
