# whatsapp-summary

Summarize someone's recent WhatsApp messages from the command line. Reads the local WhatsApp for Mac database (read-only) and pipes the messages to `claude` for a summary.

## Requirements

- macOS with WhatsApp for Mac installed and synced
- [Claude Code](https://claude.com/claude-code) CLI (`claude`) on `PATH`
- Rust toolchain (to build)
- Full Disk Access for your terminal, if reading the WhatsApp container is blocked

## Install

```sh
cargo install --path .
```

## Usage

```sh
whatsapp-summary --number <phone> [--group <name>] [--days <n>]
```

| Flag       | Description                                                                  |
| ---------- | ---------------------------------------------------------------------------- |
| `--number` | Sender's phone number with country code. Non-digits are ignored.             |
| `--group`  | Group name. If set, summarizes that sender's messages in the group.          |
| `--days`   | How many days back to look. Default `7`.                                     |

Without `--group`, it summarizes incoming messages from the 1:1 chat with that number.

```sh
whatsapp-summary --number "+852 9123 4567" --days 3
whatsapp-summary --number 85291234567 --group "Family ❤️"
```

The summary is written in the same language as the messages.

## Notes

- Only text messages are included (no media, stickers, etc).
- In groups, a sender is only matched reliably if the number is in your address book (WhatsApp mostly identifies group senders by an internal ID).

See [`spec/design.md`](spec/design.md) for design details.
