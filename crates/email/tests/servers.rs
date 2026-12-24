//! The names for Hermes against false mail servers on this computer.

use std::io;

use ferrmes_email::NAMES;
use ferrmes_objects::{Args, Error, Val, World};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::JoinHandle,
};

/// A server that says these things: the first one at once, and each other one after a line of the client. It gives the
/// lines that it got. `{tag}` is the first word of the line.
async fn server(says: &'static [&'static str]) -> io::Result<(u16, JoinHandle<Vec<String>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let talk = async move {
        let mut heard = Vec::new();
        let Ok((mut stream, _)) = listener.accept().await else {
            return heard;
        };
        let (from, mut to) = stream.split();
        let mut lines = BufReader::new(from).lines();
        for (index, word) in says.iter().enumerate() {
            let mut tag = String::new();
            if index > 0 {
                let Ok(Some(line)) = lines.next_line().await else {
                    return heard;
                };
                line.split(' ')
                    .next()
                    .unwrap_or_default()
                    .clone_into(&mut tag);
                heard.push(line);
            }
            if to
                .write_all(word.replace("{tag}", &tag).as_bytes())
                .await
                .is_err()
            {
                return heard;
            }
        }
        heard
    };
    Ok((port, tokio::spawn(talk)))
}

async fn make(world: &World, class: &str, port: u16) -> Result<Val, Error> {
    let class = world.name(class)?;
    let args = Args::new(["127.0.0.1".into(), port.into()]).with("timeout", 5);
    world.call(&class, "__call__", args).await
}

#[tokio::test]
async fn a_mail_comes_out_of_a_mailbox() -> Result<(), Box<dyn std::error::Error>> {
    let (port, heard) = server(&[
        "* OK hello\r\n",
        "* CAPABILITY IMAP4rev1 ID\r\n{tag} OK done\r\n",
        "{tag} OK in\r\n",
        "* 1 EXISTS\r\n{tag} OK [READ-WRITE] there\r\n",
        "* 1 FETCH (UID 7 RFC822 {5}\r\nhello)\r\n{tag} OK done\r\n",
        "* BYE out\r\n{tag} OK done\r\n",
    ])
    .await?;
    let world = World::new([NAMES]);
    let imap = make(&world, "imaplib:IMAP4", port).await?;
    let order = async |name: &str, args: &[&str]| {
        let args = Args::new(args.iter().map(|part| Val::from(*part)));
        world
            .call(&imap, name, args)
            .await
            .map(|answer| answer.repr())
    };
    assert_eq!(
        order("login", &["me", r#"a"b"#]).await?,
        "('OK', [b'LOGIN completed'])"
    );
    assert_eq!(order("select", &["INBOX"]).await?, "('OK', [b'1'])");
    assert_eq!(
        order("uid", &["fetch", "7", "(RFC822)"]).await?,
        "('OK', [(b'1 (', b'hello'), b')'])"
    );
    assert_eq!(
        order("logout", &[]).await?,
        "('BYE', [b'LOGOUT completed'])"
    );
    let heard = heard.await?;
    let heard = heard.iter().filter_map(|line| line.split_once(' '));
    let heard: Vec<_> = heard.map(|(_, order)| order).collect();
    assert_eq!(
        heard,
        [
            "CAPABILITY",
            r#"LOGIN "me" "a\"b""#,
            "SELECT INBOX",
            "UID FETCH 7 (RFC822)",
            "LOGOUT"
        ]
    );
    Ok(())
}

/// A bot that takes this for an empty mailbox reads all old mails as new ones later.
#[tokio::test]
async fn a_lost_connection_is_no_empty_mailbox() -> Result<(), Box<dyn std::error::Error>> {
    let (port, _) = server(&[
        "* OK hello\r\n",
        "* CAPABILITY IMAP4rev1\r\n{tag} OK done\r\n",
        "{tag} OK in\r\n",
        "* 1 EXISTS\r\n{tag} OK there\r\n",
        "{tag} NO later\r\n",
    ])
    .await?;
    let world = World::new([NAMES]);
    let imap = make(&world, "imaplib:IMAP4", port).await?;
    let order = async |name: &str, args: &[Val]| {
        let args = Args::new(args.iter().cloned());
        world.call(&imap, name, args).await
    };
    order("login", &["me".into(), "secret".into()]).await?;
    order("select", &["INBOX".into()]).await?;
    let search = ["search".into(), Val::None, "ALL".into()];
    let refused = order("uid", &search).await?;
    assert_eq!(refused.repr(), "('NO', [b'later'])");
    let error = order("uid", &search).await.err();
    let error = error.ok_or("the search works")?;
    assert_eq!(error.class(), "imaplib:IMAP4.abort");
    Ok(())
}

#[tokio::test]
async fn a_server_refuses_a_login() -> Result<(), Box<dyn std::error::Error>> {
    let (port, _) = server(&[
        "220 hello\r\n",
        "250-hello\r\n250 AUTH PLAIN\r\n",
        "535 don't\r\n",
    ])
    .await?;
    let world = World::new([NAMES]);
    let smtp = make(&world, "plugins.platforms.email.adapter:_IPv4SMTP", port).await?;
    assert!(world.is_a(&smtp, "smtplib:SMTP"));
    let args = Args::new(["me".into(), "secret".into()]);
    let error = world.call(&smtp, "login", args).await.err();
    let error = error.ok_or("the login works")?;
    assert_eq!(error.class(), "smtplib:SMTPAuthenticationError");
    assert_eq!(error.text(), r#"(535, b"don't")"#);
    let error = Val::from(error);
    assert!(world.is_a(&error, "builtins:OSError"));
    let Val::Object(error) = error else {
        return Err("an error is an object".into());
    };
    let number = error.get("smtp_code").and_then(|number| number.int());
    assert_eq!(number, Some(535));
    Ok(())
}
