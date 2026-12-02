# ovh-vps-watcher

Checks OVHcloud VPS stock (VPS-2, VPS-3 and VPS-4) in European datacenters every minute and shows it in a Discord message that is kept up to date.

## Configuration

Set these environment variables:

| Variable | Default | Description |
|---|---|---|
| `DISCORD_WEBHOOK_URL` | - (required) | Discord webhook that receives the alerts |
| `CHECK_INTERVAL_SECONDS` | `60` | Seconds between checks |
| `MODELS` | `2,3,4` | VPS models to watch (`1` to `4` in the 2027 range) |
| `VPS_RANGE` | `2027` | OVH VPS range, used in the plan code `vps-<range>-model<n>`. When OVH releases a new range, the old one stays out of stock everywhere and nothing is ever detected, so update this value |
| `OVH_SUBSIDIARY` | `FR` | OVH subsidiary used for the API call |
| `STATUS_MESSAGE_ID` | - | Id of the status message to edit. Without it, a new status message is sent at each start |

In `src/ovh.rs`, `Datacenter::is_european` decides which datacenters are watched and `Datacenter::location` sets the names shown in Discord. The Discord messages are written in `src/watcher.rs`.

## Discord messages

- **Status message**: one message with two embeds, green for what is in stock and red for what is sold out. It is edited after every check instead of sending new messages.
- **Restock ping**: when a model comes back in stock somewhere, the webhook sends an `@everyone` message and deletes it right away, so the channel only keeps the status message.

At startup, the logs print `status message sent` with a `message_id`. Put that id in `STATUS_MESSAGE_ID` so the same message is reused after a redeploy. If that message is deleted, a new one is sent.

## Deploy (Dokploy)

1. Create an **Application** from this repo, with build type **Dockerfile**. A **Compose** project using `docker-compose.yml` also works.
2. Add `DISCORD_WEBHOOK_URL` in the **Environment** tab.
3. Deploy. It needs no port and no domain.

## Run locally

```sh
DISCORD_WEBHOOK_URL=https://discord.com/api/webhooks/... cargo run --release
```

Log level can be changed with `RUST_LOG` (default `info`).
