use rusqlite::{Connection, OpenFlags};
use std::io::Write;
use std::process::{Command, Stdio, exit};

const DB_DIR: &str = "Library/Group Containers/group.net.whatsapp.WhatsApp.shared";
// Core Data timestamps count seconds from 2001-01-01.
const APPLE_EPOCH: i64 = 978_307_200;
const USAGE: &str =
    "usage: whatsapp-summary --number <phone> [--group <name>] [--days <n, default 7>]";

#[derive(Debug, PartialEq)]
struct Args {
    number: String,
    group: Option<String>,
    days: u32,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let (mut number, mut group, mut days) = (None, None, 7);
    while let Some(flag) = it.next() {
        let val = it.next().ok_or(format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--number" => {
                number = Some(val.chars().filter(char::is_ascii_digit).collect::<String>())
            }
            "--group" => group = Some(normalize(&val)),
            "--days" => days = val.parse().map_err(|_| format!("invalid --days: {val}"))?,
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }
    let number = number
        .filter(|n| !n.is_empty())
        .ok_or("--number is required")?;
    Ok(Args {
        number,
        group,
        days,
    })
}

// WhatsApp stores "❤" while users often type "❤️" (with variation selector U+FE0F).
fn normalize(s: &str) -> String {
    s.replace('\u{FE0F}', "")
}

/// Text messages sent by `number` in the group (or in the 1:1 chat when no group), oldest first.
/// Expects ContactsV2.sqlite attached as `c` for phone -> lid mapping.
fn fetch(conn: &Connection, args: &Args, now_unix: i64) -> rusqlite::Result<Vec<String>> {
    let since = now_unix - APPLE_EPOCH - args.days as i64 * 86_400;
    let mut stmt = conn.prepare(
        "WITH me(jid, lid) AS (
           SELECT ?2 || '@s.whatsapp.net',
                  (SELECT ZLID FROM c.ZWAADDRESSBOOKCONTACT WHERE ZWHATSAPPID = ?2 || '@s.whatsapp.net'))
         SELECT datetime(m.ZMESSAGEDATE + ?4, 'unixepoch', 'localtime'), m.ZTEXT
         FROM ZWAMESSAGE m
         JOIN ZWACHATSESSION s ON s.Z_PK = m.ZCHATSESSION
         LEFT JOIN ZWAGROUPMEMBER g ON g.Z_PK = m.ZGROUPMEMBER, me
         WHERE m.ZMESSAGEDATE > ?3 AND m.ZTEXT <> ''
           AND CASE WHEN ?1 IS NULL
             THEN s.ZCONTACTJID IN (me.jid, me.lid) AND m.ZISFROMME = 0
             ELSE replace(s.ZPARTNERNAME, char(65039), '') = ?1 AND g.ZMEMBERJID IN (me.jid, me.lid)
           END
         ORDER BY m.ZMESSAGEDATE",
    )?;
    stmt.query_map((&args.group, &args.number, since, APPLE_EPOCH), |r| {
        Ok(format!(
            "[{}] {}",
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?
        ))
    })?
    .collect()
}

fn prompt(args: &Args) -> String {
    let src = match &args.group {
        Some(g) => format!("WhatsApp group \"{g}\""),
        None => "a WhatsApp chat".into(),
    };
    format!(
        "Below (stdin) are messages sent by +{} in {src} over the last {} days. \
         Summarize the key points, opinions and any actionable info. \
         Reply in the same language as the messages.",
        args.number, args.days
    )
}

fn run() -> Result<(), String> {
    let args = parse_args(std::env::args().skip(1)).map_err(|e| format!("{e}\n{USAGE}"))?;
    let dir = format!(
        "{}/{DB_DIR}",
        std::env::var("HOME").map_err(|e| e.to_string())?
    );
    let conn = Connection::open_with_flags(
        format!("{dir}/ChatStorage.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("cannot open WhatsApp DB (is WhatsApp for Mac installed / Full Disk Access granted?): {e}"))?;
    conn.execute("ATTACH ?1 AS c", [format!("{dir}/ContactsV2.sqlite")])
        .map_err(|e| e.to_string())?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let msgs = fetch(&conn, &args, now).map_err(|e| e.to_string())?;
    if msgs.is_empty() {
        return Err("no messages found (check --group name / --number / --days)".into());
    }
    eprintln!("summarizing {} messages...", msgs.len());

    let mut child = Command::new("claude")
        .args(["-p", &prompt(&args)])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to run claude: {e}"))?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(msgs.join("\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let status = child.wait().map_err(|e| e.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or(format!("claude exited with {status}"))
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<Args, String> {
        parse_args(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parse_args_works() {
        assert_eq!(
            args(&[
                "--group",
                "HF ❤️群",
                "--number",
                "+852 6031 7860",
                "--days",
                "3"
            ]),
            Ok(Args {
                number: "85260317860".into(),
                group: Some("HF ❤群".into()),
                days: 3
            })
        );
        assert_eq!(args(&["--number", "1"]).unwrap().days, 7);
        assert!(args(&["--group", "x"]).is_err());
        assert!(args(&["--number"]).is_err());
        assert!(args(&["--number", "1", "--days", "x"]).is_err());
        assert!(args(&["--foo", "1"]).is_err());
    }

    #[test]
    fn normalize_strips_variation_selector() {
        assert_eq!(normalize("❤️a❤"), "❤a❤");
    }

    #[test]
    fn prompt_mentions_source() {
        let mut a = Args {
            number: "1".into(),
            group: Some("G".into()),
            days: 2,
        };
        assert!(prompt(&a).contains("group \"G\""));
        a.group = None;
        assert!(prompt(&a).contains("+1 in a WhatsApp chat"));
    }

    #[test]
    fn fetch_filters_by_sender_group_and_date() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "ATTACH ':memory:' AS c;
             CREATE TABLE c.ZWAADDRESSBOOKCONTACT (ZWHATSAPPID, ZLID);
             CREATE TABLE ZWACHATSESSION (Z_PK, ZPARTNERNAME, ZCONTACTJID);
             CREATE TABLE ZWAGROUPMEMBER (Z_PK, ZMEMBERJID);
             CREATE TABLE ZWAMESSAGE (ZCHATSESSION, ZGROUPMEMBER, ZMESSAGEDATE, ZTEXT, ZISFROMME);
             INSERT INTO c.ZWAADDRESSBOOKCONTACT VALUES ('852@s.whatsapp.net', '99@lid');
             INSERT INTO ZWACHATSESSION VALUES (1, 'G ❤️', 'x@g.us'), (2, 'Other', 'y@g.us'), (3, 'Bob', '852@s.whatsapp.net');
             INSERT INTO ZWAGROUPMEMBER VALUES (10, '99@lid'), (11, '852@s.whatsapp.net'), (12, '77@lid');
             INSERT INTO ZWAMESSAGE VALUES
               (1, 10, 100, 'lid msg', 0),
               (1, 11, 101, 'pn msg', 0),
               (1, 12, 102, 'someone else', 0),
               (1, 10, 103, '', 0),
               (1, 10, 1, 'too old', 0),
               (2, 10, 104, 'other group', 0),
               (3, NULL, 105, 'dm in', 0),
               (3, NULL, 106, 'dm out', 1);",
        )
        .unwrap();
        // now = 50s after day boundary so `since` = 50 in Apple time
        let now = APPLE_EPOCH + 86_400 + 50;
        let mut a = Args {
            number: "852".into(),
            group: Some("G ❤".into()),
            days: 1,
        };
        let texts = |a: &Args| -> Vec<String> {
            fetch(&conn, a, now)
                .unwrap()
                .iter()
                .map(|l| l.split("] ").nth(1).unwrap().to_string())
                .collect()
        };
        assert_eq!(texts(&a), ["lid msg", "pn msg"]);
        a.group = None;
        assert_eq!(texts(&a), ["dm in"]);
    }
}
