//! Conversations by email, as the whole gateway of Hermes v1.0.8 had them. `test-kit/email_talks_oracle.py` recorded
//! them with stand-ins for the mail servers, and here are the same stand-ins.

use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Arc, Mutex},
};

use mail_parser::MessageParser;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
};

use crate::talks::{self, Servers};

/// The fields of a letter that the saved answers have.
const SHOWN: [&str; 8] = [
    "From",
    "To",
    "Cc",
    "Subject",
    "Message-ID",
    "In-Reply-To",
    "References",
    "Auto-Submitted",
];

#[derive(Default)]
pub struct Mail {
    /// What the agent can read. The number of a letter is its place.
    pub inbox: Vec<String>,
    seen: BTreeSet<usize>,
    /// To whom each letter of the agent goes, and the letter.
    pub sent: Vec<(Vec<String>, String)>,
    refuses: bool,
    /// The IMAP server closes each connection.
    pub is_away: bool,
}

pub type Shared = Arc<Mutex<Mail>>;

impl Mail {
    /// The answer of the IMAP server, without its last line.
    fn imap(&mut self, line: &str) -> String {
        let words: Vec<_> = line.split(' ').collect();
        match (words[0], words.get(1).copied().unwrap_or_default()) {
            ("CAPABILITY", _) => "* CAPABILITY IMAP4rev1\r\n".to_owned(),
            ("SELECT", _) => format!("* {} EXISTS\r\n", self.inbox.len()),
            ("LOGOUT", _) => "* BYE\r\n".to_owned(),
            ("UID", "SEARCH" | "search") => {
                let wants_all = !line.contains("UNSEEN");
                let found =
                    (1..=self.inbox.len()).filter(|id| wants_all || !self.seen.contains(id));
                let found: Vec<_> = found.map(|id| id.to_string()).collect();
                format!("* SEARCH {}\r\n", found.join(" "))
            }
            ("UID", "FETCH" | "fetch") => {
                let id: usize = words[2].parse().unwrap();
                let letter = &self.inbox[id - 1];
                let (name, text) = if line.contains("HEADER") {
                    let (heads, _) = letter.split_once("\r\n\r\n").unwrap();
                    ("BODY[HEADER.FIELDS (FROM)]<0>", format!("{heads}\r\n\r\n"))
                } else {
                    self.seen.insert(id);
                    ("RFC822", letter.clone())
                };
                format!(
                    "* {id} FETCH (UID {id} {name} {{{}}}\r\n{text})\r\n",
                    text.len()
                )
            }
            ("UID", _) => {
                self.seen.insert(words[2].parse().unwrap());
                String::new()
            }
            _ => String::new(),
        }
    }
}

async fn mailbox(stream: TcpStream, mail: Shared) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    if mail.lock().unwrap().is_away {
        return Ok(());
    }
    stream.write_all(b"* OK ready\r\n").await?;
    let mut line = String::new();
    while stream.read_line(&mut line).await? > 0 {
        let (tag, command) = line.trim_end().split_once(' ').unwrap();
        let is_wrong = command.starts_with("LOGIN") && mail.lock().unwrap().refuses;
        let (answer, status) = if is_wrong {
            let status = "NO [AUTHENTICATIONFAILED] Invalid credentials";
            (String::new(), status)
        } else {
            (mail.lock().unwrap().imap(command), "OK done")
        };
        let answer = format!("{answer}{tag} {status}\r\n");
        stream.write_all(answer.as_bytes()).await?;
        line.clear();
    }
    Ok(())
}

async fn post_office(stream: TcpStream, mail: Shared) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    stream.write_all(b"220 ready\r\n").await?;
    let (mut to, mut line) = (Vec::new(), String::new());
    while stream.read_line(&mut line).await? > 0 {
        let word = line.trim_end().split([' ', ':']).next().unwrap();
        let answer = match word.to_ascii_uppercase().as_str() {
            "EHLO" => "250-here\r\n250 AUTH PLAIN",
            "AUTH" => "235 welcome",
            "RCPT" => {
                let address = line.split(['<', '>']).nth(1).unwrap();
                to.push(address.to_owned());
                "250 done"
            }
            "DATA" => {
                stream.write_all(b"354 go on\r\n").await?;
                let mut letter = String::new();
                loop {
                    line.clear();
                    stream.read_line(&mut line).await?;
                    if line == ".\r\n" {
                        break;
                    }
                    letter.push_str(line.strip_prefix('.').unwrap_or(&line));
                }
                let to = std::mem::take(&mut to);
                mail.lock().unwrap().sent.push((to, letter));
                "250 done"
            }
            "QUIT" => "221 bye",
            _ => "250 done",
        };
        stream.write_all(format!("{answer}\r\n").as_bytes()).await?;
        line.clear();
    }
    Ok(())
}

/// Starts a server and gives its port. The end of the test ends it.
async fn serve<W>(mail: &Shared, work: fn(TcpStream, Shared) -> W) -> u16
where
    W: Future<Output = std::io::Result<()>> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mail = Arc::clone(mail);
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(work(stream, Arc::clone(&mail)));
        }
    });
    port
}

/// Starts the mail servers. Returns the variables of an agent that uses them.
async fn variables_of(mail: &Shared) -> Value {
    json!({
        "EMAIL_ADDRESS": "agent@example.test",
        "EMAIL_PASSWORD": "made-up-password",
        "EMAIL_IMAP_HOST": "127.0.0.1",
        "EMAIL_SMTP_HOST": "127.0.0.1",
        "EMAIL_IMAP_PORT": serve(mail, mailbox).await.to_string(),
        "EMAIL_SMTP_PORT": serve(mail, post_office).await.to_string(),
        "EMAIL_IMAP_SECURITY": "plain",
        "EMAIL_SMTP_SECURITY": "plain",
        "EMAIL_POLL_INTERVAL": "1",
        "EMAIL_AUTHSERV_ID": "mx.example.test",
        "EMAIL_ALLOWED_USERS": "ann@example.test",
    })
}

/// Starts the mail servers. Returns the `.env` of an agent that uses them, where `others` replace its variables.
pub async fn start_the_servers(mail: &Shared, others: &Value) -> String {
    let mut variables = variables_of(mail).await;
    talks::replace(&mut variables, others);
    talks::env_file(&variables)
}

/// The mail servers of a talk.
pub struct Post {
    mail: Shared,
    variables: Value,
}

fn letter((to, letter): &(Vec<String>, String)) -> Value {
    let letter = MessageParser::default().parse(letter).unwrap();
    let heads = SHOWN.iter().filter_map(|name| {
        let value = str::from_utf8(letter.headers().get(*name)?.raw_value()).unwrap();
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(((*name).to_owned(), Value::from(value)))
    });
    let parts = letter.parts().filter_map(|part| {
        let kind = part.content_type()?;
        let kind = format!("{}/{}", kind.ctype(), kind.subtype().unwrap_or_default());
        let content = part.decoded();
        let content = match (kind.as_str(), part.attachment_name()) {
            ("multipart/mixed", _) => return None,
            ("text/plain", None) => String::from_utf8(content.into_owned()).unwrap(),
            _ => base16ct::lower::encode_string(&content),
        };
        Some(json!([kind, part.attachment_name(), content]))
    });
    json!({"to": to, "heads": heads.collect::<Value>(), "parts": parts.collect::<Value>()})
}

impl Servers for Post {
    const APP: &'static str = "email";
    const SENT: &'static str = "letters";

    async fn start(case: &Value, _: &Path) -> Self {
        let mail = Shared::default();
        mail.lock().unwrap().refuses = case["refuses"] == true;
        let variables = variables_of(&mail).await;
        Self { mail, variables }
    }

    fn variables(&self) -> Value {
        self.variables.clone()
    }

    fn act(&self, step: &Value) -> impl Future<Output = ()> {
        let mut mail = self.mail.lock().unwrap();
        if let Some(letter) = step.as_str() {
            mail.inbox.push(letter.replace('\n', "\r\n"));
        } else if let Some(does) = step["mail"].as_str() {
            mail.is_away = does == "goes";
        }
        std::future::ready(())
    }

    fn sent(&self) -> Vec<Value> {
        let sent = self.mail.lock().unwrap().sent.clone();
        sent.iter().map(letter).collect()
    }

    fn sent_count(&self) -> usize {
        self.mail.lock().unwrap().sent.len()
    }
}

/// Each person gets the same letters, the model the same texts, and the log the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_by_email_goes_as_with_hermes() {
    talks::go_as_with_hermes::<Post>(include_str!("hermes/email_talks.json"), 38).await;
}
