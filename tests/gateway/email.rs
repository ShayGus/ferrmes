//! Conversations by email, as the whole gateway of Hermes v1.0.8 had them. `test-kit/email_talks_oracle.py` recorded
//! them with stand-ins for the mail servers, and here are the same stand-ins.

use std::{
    collections::BTreeSet,
    fs,
    process::Command,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use futures_util::{StreamExt as _, stream};
use mail_parser::MessageParser;
use regex::{Captures, Regex};
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

use crate::{
    brand_oracle,
    kit::{A_MOMENT, Gateway, Model, Reply, chat_in, command, warnings},
};

/// The parts of the log that the saved answers have.
const PARTS: [&str; 5] = [
    "gateway.run",
    "gateway.platforms.base",
    "gateway.platform_registry",
    "gateway.run_platform_reconcile",
    "hermes_plugins.platforms__email.adapter",
];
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
/// What is missing shows in the comparison.
const PATIENCE: Duration = Duration::from_secs(20);
/// A step that shows nothing is over after this time: the agent looks at its mailbox each second.
const A_LONG_PAUSE: Duration = Duration::from_millis(2500);
const A_PAUSE: Duration = Duration::from_millis(250);
/// The agent connects again half a minute after it lost the mail server.
const A_LONG_TIME: Duration = Duration::from_secs(90);

#[derive(Default)]
pub struct Mail {
    /// What the agent can read. The number of a letter is its place.
    pub inbox: Vec<String>,
    seen: BTreeSet<usize>,
    /// To whom each letter of the agent goes, and the letter.
    pub sent: Vec<(Vec<String>, String)>,
    refuses: bool,
    /// The IMAP server closes each connection.
    is_away: bool,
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

/// Starts the mail servers. Returns the `.env` of an agent that uses them, where `others` replace its variables.
pub async fn start_the_servers(mail: &Shared, others: &Value) -> String {
    let mut variables = json!({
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
    });
    for (name, value) in others.as_object().into_iter().flatten() {
        variables[name] = value.clone();
    }
    let variables = variables.as_object().unwrap().iter();
    let variables = variables.filter_map(|(name, value)| Some((name, value.as_str()?)));
    let lines: Vec<_> = variables
        .map(|(name, value)| format!("{name}={value}\n"))
        .collect();
    lines.concat()
}

fn texts(value: &Value) -> Vec<&str> {
    let texts = value.as_array().into_iter().flatten();
    texts.map(|text| text.as_str().unwrap()).collect()
}

struct Talk<'c> {
    case: &'c Value,
    mail: Shared,
    model: Model,
    command: Command,
    gateway: Gateway,
}

impl<'c> Talk<'c> {
    /// What the model says to each question that Hermes sent to it.
    fn replies(case: &Value, folder: &str) -> Vec<Reply> {
        let steps = case["expected"].as_array().unwrap().iter();
        let asked = steps.flat_map(|step| step["model"].as_array().unwrap());
        let mut with_result = BTreeSet::new();
        let reply = |asked: &Value| {
            let text = asked[1].as_str().unwrap();
            let answers = case["answers"].as_object().into_iter().flatten();
            let mut answers = answers.filter(|(end, _)| text.ends_with(*end));
            let answer = answers
                .next()
                .map_or(&json!("Fine"), |(_, answer)| answer)
                .clone();
            let whole = |text: &Value| text.as_str().unwrap().replace("HOME", folder);
            let mut waits = ["holds", "grows"]
                .iter()
                .flat_map(|kind| texts(&case[*kind]));
            if waits.any(|end| text.ends_with(end)) {
                return Reply::Held(vec![whole(&answer)]);
            }
            let calls = answer["calls"].as_array();
            let Some(calls) = calls.filter(|_| with_result.insert(text.to_owned())) else {
                let answer = answer.get("then").unwrap_or(&answer);
                return Reply::Calls {
                    text: whole(answer),
                    calls: Vec::new(),
                };
            };
            let calls = calls.iter().map(|call| {
                let arguments = call[1].to_string().replace("HOME", folder);
                (call[0].as_str().unwrap().to_owned(), arguments)
            });
            Reply::Calls {
                text: String::new(),
                calls: calls.collect(),
            }
        };
        asked.map(reply).collect()
    }

    async fn start(case: &'c Value) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        fs::create_dir(&home).unwrap();
        let model = Model::start(Self::replies(case, folder.path().to_str().unwrap())).await;
        let config = format!(
            "model: {{default: small, provider: custom, base_url: '{}', api_key: test-key, context_length: 200000}}\n\
             auxiliary: {{title_generation: {{enabled: false}}}}\n{}",
            model.base_url(),
            case["config"].as_str().unwrap_or_default()
        );
        fs::write(home.join("config.yaml"), config).unwrap();
        for (name, content) in case["files"].as_object().into_iter().flatten() {
            let content = base16ct::lower::decode_vec(content.as_str().unwrap()).unwrap();
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let mail = Shared::default();
        mail.lock().unwrap().refuses = case["refuses"] == true;
        let variables = start_the_servers(&mail, &case["env"]).await;
        fs::write(home.join(".env"), variables).unwrap();
        let mut command = command(&home);
        command.env("HERMES_GATEWAY_LOCK_DIR", folder.path().join("locks"));
        let gateway = Gateway::of(folder, home, command.spawn().unwrap());
        let is_on = case["log_of_start"].as_str();
        let is_on = is_on.unwrap_or("✓ email connected");
        gateway.wait_for_the_log(is_on).await;
        Self {
            case,
            mail,
            model,
            command,
            gateway,
        }
    }

    /// The text without what is different in each run.
    fn clean(&self, text: &str) -> String {
        static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
            let ids = "(?P<id>(?:hermes-|doc_|img_|image_|audio_|video_))[0-9a-f]{12}";
            let hash = "(?P<hash>native-inputs/)[0-9a-f]{64}";
            let port = r"(?P<port>(?:127\.0\.0\.1|localhost):)\d+";
            let code = "(?P<code>pairing code: `|approve email )[A-Z2-9]{8}";
            let sender = "(?P<sender>sender h:)[0-9a-f]{10}";
            Regex::new(&format!("{ids}|{hash}|{port}|{code}|{sender}")).unwrap()
        });
        let folder = self.gateway.home().parent().unwrap();
        let text = text.replace(folder.to_str().unwrap(), "HOME");
        let same = |found: &Captures<'_>| {
            let (zeros, port, code) = (|count| "0".repeat(count), "PORT".into(), "CODE".into());
            let kinds = [
                ("id", zeros(12)),
                ("hash", zeros(64)),
                ("sender", zeros(10)),
                ("port", port),
                ("code", code),
            ];
            let mut kinds = kinds.into_iter();
            kinds
                .find_map(|(kind, now)| Some(format!("{}{now}", found.name(kind)?.as_str())))
                .unwrap()
        };
        RANDOM.replace_all(&text, same).into_owned()
    }

    fn letter(&self, (to, letter): &(Vec<String>, String)) -> Value {
        let letter = MessageParser::default().parse(letter).unwrap();
        let heads = SHOWN.iter().filter_map(|name| {
            let value = str::from_utf8(letter.headers().get(*name)?.raw_value()).unwrap();
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            Some(((*name).to_owned(), Value::from(self.clean(&value))))
        });
        let parts = letter.parts().filter_map(|part| {
            let kind = part.content_type()?;
            let kind = format!("{}/{}", kind.ctype(), kind.subtype().unwrap_or_default());
            let content = part.decoded();
            let content = match (kind.as_str(), part.attachment_name()) {
                ("multipart/mixed", _) => return None,
                ("text/plain", None) => self.clean(str::from_utf8(&content).unwrap()),
                _ => base16ct::lower::encode_string(&content),
            };
            Some(json!([kind, part.attachment_name(), content]))
        });
        json!({"to": to, "heads": heads.collect::<Value>(), "parts": parts.collect::<Value>()})
    }

    fn letters(&self) -> Vec<Value> {
        let sent = self.mail.lock().unwrap().sent.clone();
        sent.iter().map(|letter| self.letter(letter)).collect()
    }

    /// How many messages the model got each time, and the last one of the person.
    fn asked(&self) -> Vec<Value> {
        let requests = self.model.requests();
        let asked = requests.iter().map(|request| {
            let chat = chat_in(request);
            let mut persons = chat
                .iter()
                .rev()
                .filter(|message| message["role"] == "user");
            let last = persons.next().unwrap()["content"].as_str().unwrap();
            json!([chat.len(), self.clean(last)])
        });
        asked.collect()
    }

    async fn act(&mut self, step: &Value) {
        let path = self.gateway.home().join("logs/gateway.log");
        let log = || fs::read_to_string(&path).unwrap();
        let before = log().len();
        if let Some(letter) = step.as_str() {
            let letter = letter.replace('\n', "\r\n");
            self.mail.lock().unwrap().inbox.push(letter);
        } else if step.get("model").is_some() {
            self.model.go_on();
        } else if let Some(does) = step["mail"].as_str() {
            self.mail.lock().unwrap().is_away = does == "goes";
        } else if step.get("stop").is_some() {
            self.gateway.send_signal(Signal::TERM);
            self.gateway.wait().await;
        } else if step.get("start").is_some() {
            self.gateway.process = self.command.spawn().unwrap();
        }
        if let Some(text) = step["until"].as_str() {
            let is_there = async {
                while !log()[before..].contains(text) {
                    sleep(A_MOMENT).await;
                }
            };
            timeout(A_LONG_TIME, is_there).await.ok();
        }
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(mut self) -> Option<String> {
        let (mut letters, mut asked) = (0, 0);
        let steps = self.case["steps"].as_array().unwrap();
        let mut found = Vec::new();
        for (step, wanted) in steps.iter().zip(self.case["expected"].as_array().unwrap()) {
            self.act(step).await;
            let count = |name: &str| wanted[name].as_array().unwrap().len();
            let (sent, questions) = (count("letters"), count("model"));
            let done = timeout(PATIENCE, async {
                while self.mail.lock().unwrap().sent.len() < letters + sent
                    || self.model.requests().len() < asked + questions
                {
                    sleep(A_MOMENT).await;
                }
            });
            done.await.ok();
            sleep(if sent == 0 { A_LONG_PAUSE } else { A_PAUSE }).await;
            let (says, gets) = (self.letters(), self.asked());
            found.push(json!({"letters": says[letters..], "model": gets[asked..]}));
            (letters, asked) = (says.len(), gets.len());
        }
        let state = &self.gateway.state()["platforms"]["email"];
        let state = ["state", "error_code", "error_message"].map(|name| {
            let text = state[name].as_str();
            text.map(|text| self.clean(text))
        });
        let requests = self.model.requests();
        let hint = requests.first().and_then(|request| {
            let instructions = request["messages"][0]["content"].as_str().unwrap();
            let mut lines = instructions.lines();
            lines.find(|line| line.starts_with("You are communicating via"))
        });
        let log = warnings(self.gateway.home(), &PARTS);
        let log = log.iter().filter(|line| !line.contains("Shutdown context"));
        let log: Vec<_> = log.map(|line| self.clean(line)).collect();
        let found = json!({"expected": found, "log": log, "state": state, "hint": hint});
        let mut wanted = self.case.clone();
        let name = wanted["name"].take();
        let given = wanted.as_object_mut().unwrap();
        given.retain(|name, _| found.get(name).is_some());
        let differs = assert_json_diff::assert_json_matches_no_panic(
            &found,
            &wanted,
            assert_json_diff::Config::new(assert_json_diff::CompareMode::Strict),
        );
        differs.err().map(|text| format!("{name}:\n{text}"))
    }
}

/// Each person gets the same letters, the model the same texts, and the log the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_by_email_goes_as_with_hermes() {
    let cases = serde_json::from_str(include_str!("hermes/email_talks.json")).unwrap();
    let cases = brand_oracle::apply_json(cases);
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 28);
    let differences: Vec<_> = stream::iter(cases)
        .map(|case| async { Talk::start(case).await.run().await })
        .buffer_unordered(12)
        .filter_map(async |difference| difference)
        .collect()
        .await;
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}
