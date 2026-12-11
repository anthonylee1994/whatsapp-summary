# whatsapp-summary design

`whatsapp-summary --number <phone> [--group <name>] [--days <n>]`

- Source: WhatsApp for Mac local DBs in `~/Library/Group Containers/group.net.whatsapp.WhatsApp.shared`, opened read-only. No WhatsApp API / login needed; requires the Mac app to be synced (and Full Disk Access for the terminal if blocked).
  - `ChatStorage.sqlite`: chats (`ZWACHATSESSION`), messages (`ZWAMESSAGE`), group senders (`ZWAGROUPMEMBER`).
  - `ContactsV2.sqlite`: maps phone JID -> `@lid`. Group senders are mostly `@lid`, so a number only matches lid messages if it is in the address book; otherwise only `<digits>@s.whatsapp.net` senders match.
- `--group` given: messages in that group sent by the number. Name match ignores U+FE0F (users type `❤️`, DB stores `❤`).
- No `--group`: incoming messages from the number's 1:1 chat.
- Only text messages (`ZTEXT` non-empty) within the last `--days` (default 7) — bounds prompt size.
- Summary: transcript piped to `claude -p <prompt>` on stdin; output streams to stdout. Prompt asks for reply in the messages' language.
