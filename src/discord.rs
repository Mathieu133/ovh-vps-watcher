use anyhow::{Context, Result};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Message {
    content: String,
    embeds: Vec<Embed>,
    allowed_mentions: AllowedMentions,
}

impl Message {
    /// A message whose mentions never ping anyone.
    pub fn new(content: String, embeds: Vec<Embed>) -> Self {
        Self {
            content,
            embeds,
            allowed_mentions: AllowedMentions { parse: Vec::new() },
        }
    }

    /// A message allowed to ping `@everyone`.
    pub fn pinging_everyone(content: String) -> Self {
        Self {
            content,
            embeds: Vec::new(),
            allowed_mentions: AllowedMentions {
                parse: vec!["everyone"],
            },
        }
    }
}

#[derive(Serialize)]
struct AllowedMentions {
    parse: Vec<&'static str>,
}

#[derive(Serialize)]
pub struct Embed {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub color: u32,
    pub fields: Vec<EmbedField>,
}

#[derive(Serialize)]
pub struct EmbedField {
    pub name: String,
    pub value: String,
    pub inline: bool,
}

#[derive(Deserialize)]
struct SentMessage {
    id: String,
}

pub struct DiscordWebhook {
    http: reqwest::Client,
    url: Url,
}

impl DiscordWebhook {
    pub fn new(http: reqwest::Client, url: &str) -> Result<Self> {
        let url = Url::parse(url).context("DISCORD_WEBHOOK_URL is not a valid URL")?;
        Ok(Self { http, url })
    }

    /// Sends a message and returns its id.
    pub async fn send(&self, message: &Message) -> Result<String> {
        let mut url = self.url.clone();
        url.query_pairs_mut().append_pair("wait", "true");

        let sent = self
            .http
            .post(url)
            .json(message)
            .send()
            .await?
            .error_for_status()?
            .json::<SentMessage>()
            .await?;

        Ok(sent.id)
    }

    /// Replaces the content of a message sent by this webhook.
    pub async fn edit(&self, id: &str, message: &Message) -> Result<()> {
        self.http
            .patch(self.message_url(id)?)
            .json(message)
            .send()
            .await?
            .error_for_status()?;

        Ok(())
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        self.http
            .delete(self.message_url(id)?)
            .send()
            .await?
            .error_for_status()?;

        Ok(())
    }

    fn message_url(&self, id: &str) -> Result<Url> {
        let mut url = self.url.clone();
        url.path_segments_mut()
            .map_err(|()| anyhow::anyhow!("DISCORD_WEBHOOK_URL cannot have a path"))?
            .pop_if_empty()
            .push("messages")
            .push(id);
        Ok(url)
    }
}

/// True when the error is Discord answering 404, meaning the message no longer exists.
pub fn is_not_found(err: &anyhow::Error) -> bool {
    err.downcast_ref::<reqwest::Error>()
        .and_then(reqwest::Error::status)
        == Some(StatusCode::NOT_FOUND)
}
