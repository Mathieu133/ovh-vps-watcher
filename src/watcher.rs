use std::{
    collections::HashMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::time::{self, MissedTickBehavior};
use tracing::{error, info, warn};

use crate::{
    discord::{self, DiscordWebhook, Embed, EmbedField, Message},
    ovh::{Datacenter, OvhClient},
};

const ORDER_URL: &str = "https://www.ovhcloud.com/fr/vps/";
const GREEN: u32 = 0x2E_CC_71;
const RED: u32 = 0xE7_4C_3C;

struct StockChange {
    model: u8,
    datacenter: Datacenter,
}

pub struct Watcher {
    ovh: OvhClient,
    discord: DiscordWebhook,
    models: Vec<u8>,
    /// Latest European datacenters fetched for each model.
    datacenters: HashMap<u8, Vec<Datacenter>>,
    status_message_id: Option<String>,
}

impl Watcher {
    pub fn new(
        ovh: OvhClient,
        discord: DiscordWebhook,
        models: Vec<u8>,
        status_message_id: Option<String>,
    ) -> Self {
        Self {
            ovh,
            discord,
            models,
            datacenters: HashMap::new(),
            status_message_id,
        }
    }

    pub async fn run(mut self, check_interval: Duration) {
        let mut ticker = time::interval(check_interval);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            ticker.tick().await;
            self.check().await;
        }
    }

    async fn check(&mut self) {
        let mut restocked = Vec::new();

        for &model in &self.models {
            let fetched = match self.ovh.datacenters(model).await {
                Ok(datacenters) => datacenters,
                Err(err) => {
                    warn!(model, error = %err, "failed to fetch availability");
                    continue;
                }
            };
            let fetched: Vec<Datacenter> =
                fetched.into_iter().filter(Datacenter::is_european).collect();

            let previous = self.datacenters.get(&model);
            for datacenter in fetched.iter().filter(|dc| dc.is_available()) {
                let was_available = previous
                    .and_then(|list| list.iter().find(|old| old.code == datacenter.code))
                    .is_some_and(Datacenter::is_available);
                if !was_available {
                    restocked.push(StockChange {
                        model,
                        datacenter: datacenter.clone(),
                    });
                }
            }

            self.datacenters.insert(model, fetched);
        }

        self.update_status_message().await;
        if !restocked.is_empty() {
            self.announce(&restocked).await;
        }

        let available_count = self
            .datacenters
            .values()
            .flatten()
            .filter(|dc| dc.is_available())
            .count();
        info!(available = available_count, "check completed");
    }

    /// Edits the status message in place, or sends a new one if there is none yet.
    async fn update_status_message(&mut self) {
        let message = status_message(&self.models, &self.datacenters);

        if let Some(id) = &self.status_message_id {
            match self.discord.edit(id, &message).await {
                Ok(()) => return,
                Err(err) if discord::is_not_found(&err) => {
                    warn!(message_id = %id, "status message no longer exists, sending a new one");
                }
                Err(err) => {
                    warn!(error = %err, "failed to edit status message");
                    return;
                }
            }
        }

        match self.discord.send(&message).await {
            Ok(id) => {
                info!(
                    message_id = %id,
                    "status message sent, set STATUS_MESSAGE_ID to this id to keep it across restarts"
                );
                self.status_message_id = Some(id);
            }
            Err(err) => error!(error = %err, "failed to send status message"),
        }
    }

    /// Pings @everyone about new stock, then deletes the ping right away.
    async fn announce(&self, changes: &[StockChange]) {
        let lines: Vec<String> = changes
            .iter()
            .map(|change| {
                format!(
                    "• **VPS-{}** → **{}**",
                    change.model,
                    change.datacenter.location()
                )
            })
            .collect();
        let content = format!(
            "@everyone 🟢 **Nouveau produit disponible !**\n{}\n👉 {ORDER_URL}",
            lines.join("\n")
        );

        match self.discord.send(&Message::pinging_everyone(content)).await {
            Ok(id) => {
                if let Err(err) = self.discord.delete(&id).await {
                    warn!(error = %err, "failed to delete restock ping");
                }
            }
            Err(err) => error!(error = %err, "failed to send restock ping"),
        }
    }
}

fn status_message(models: &[u8], datacenters: &HashMap<u8, Vec<Datacenter>>) -> Message {
    let mut in_stock = Vec::new();
    let mut out_of_stock = Vec::new();

    for model in models {
        let Some(list) = datacenters.get(model) else {
            continue;
        };
        let (available, sold_out): (Vec<&Datacenter>, Vec<&Datacenter>) =
            list.iter().partition(|dc| dc.is_available());

        if !available.is_empty() {
            in_stock.push(model_field(*model, "🟢", &available));
        }
        if !sold_out.is_empty() {
            out_of_stock.push(model_field(*model, "🔴", &sold_out));
        }
    }

    let in_stock_embed = Embed {
        title: "🟢 En stock".to_owned(),
        description: in_stock
            .is_empty()
            .then(|| "Aucun VPS en stock pour le moment.".to_owned()),
        color: GREEN,
        fields: in_stock,
    };
    let out_of_stock_embed = Embed {
        title: "🔴 Rupture de stock".to_owned(),
        description: out_of_stock
            .is_empty()
            .then(|| "Tout est en stock !".to_owned()),
        color: RED,
        fields: out_of_stock,
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let content = format!(
        "📊 **Stock des VPS OVH (Europe)** · dernière vérification <t:{now}:R>\n👉 {ORDER_URL}"
    );

    Message::new(content, vec![in_stock_embed, out_of_stock_embed])
}

fn model_field(model: u8, marker: &str, datacenters: &[&Datacenter]) -> EmbedField {
    let value = datacenters
        .iter()
        .map(|dc| format!("{marker} {}", dc.location()))
        .collect::<Vec<_>>()
        .join("\n");

    EmbedField {
        name: format!("VPS-{model}"),
        value,
        inline: true,
    }
}
